(() => {
  "use strict";

  const script = document.currentScript;
  const source = new URL(script.src);
  const api = new URL(script.dataset.apiBase || "/v1/", source);
  if (!api.pathname.endsWith("/")) api.pathname += "/";
  const widgets = new Map();
  let created = 0;
  const refreshAfter = 240000;
  const delays = [2000, 5000, 15000];

  const messages = {
    de: {
      running: "Sicherheitsprüfung läuft …",
      done: "Sicherheitsprüfung abgeschlossen.",
      retry: "Die Sicherheitsprüfung klappt gerade nicht. Ihre Eingaben bleiben erhalten, wir versuchen es gleich noch einmal.",
      unavailable: "Die Sicherheitsprüfung ist nicht möglich. Bitte rufen Sie uns an oder schreiben Sie uns eine E-Mail.",
      blocked: "Noch nicht gesendet. Die Sicherheitsprüfung läuft …",
      resubmit: "Sicherheitsprüfung abgeschlossen. Bitte senden Sie das Formular noch einmal.",
    },
    en: {
      running: "Security check in progress …",
      done: "Security check complete.",
      retry: "The security check failed. Your entries are safe. We’ll try again shortly.",
      unavailable: "The security check is unavailable. Please call or email us.",
      blocked: "Not sent yet. Security check in progress …",
      resubmit: "Security check complete. Please submit the form again.",
    },
  };

  // A blob lets a script from another origin start a worker without a second asset.
  function workerMain() {
    self.onmessage = async ({ data: { challenge, bits } }) => {
      const encoder = new TextEncoder();
      const digest = n => crypto.subtle.digest("SHA-256", encoder.encode(challenge + ":" + n));
      try {
        // Batch calls across the Web Crypto boundary. At most 22 + 6 bits are required.
        for (let n = 0; ; n += 64) {
          const hashes = await Promise.all(Array.from({ length: 64 }, (_, i) => digest(n + i)));
          const i = hashes.findIndex(hash => Math.clz32(new DataView(hash).getUint32(0)) >= bits);
          if (i !== -1) return self.postMessage(n + i);
        }
      } catch {
        self.postMessage(null);
      }
    };
  }

  function compute(task, signal) {
    return new Promise((resolve, reject) => {
      const url = URL.createObjectURL(new Blob(["(", workerMain.toString(), ")()"], { type: "text/javascript" }));
      let worker;
      try {
        worker = new Worker(url);
      } finally {
        URL.revokeObjectURL(url);
      }
      signal.addEventListener("abort", () => {
        worker.terminate();
        reject(signal.reason);
      }, { once: true });
      worker.onmessage = ({ data }) => {
        worker.terminate();
        if (Number.isSafeInteger(data)) resolve(data);
        else reject();
      };
      worker.onerror = () => {
        worker.terminate();
        reject();
      };
      worker.postMessage(task);
    });
  }

  async function post(path, data, signal) {
    const response = await fetch(new URL(path, api), {
      method: "POST", credentials: "omit", signal,
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(data),
    });
    if (!response.ok) throw Error("Verification unavailable");
    return response.json();
  }

  async function solve(sitekey, action, signal) {
    // A start flag hides `webdriver`, but headless Chromium still names itself; no browser that
    // people use does. A hint only: whoever writes their own program sends what they like.
    const automation = !!navigator.webdriver || navigator.userAgent.includes("HeadlessChrome");
    const task = await post("challenge", { sitekey, action, automation }, signal);
    const [nonce] = await Promise.all([
      compute(task, signal),
      // Allow for timer rounding at the boundary of the server's minimum age.
      new Promise(resolve => setTimeout(resolve, task.min_age_ms + 50)),
    ]);
    const doneMessage = task.done_message !== false;
    const issued = Date.now();
    const { token } = await post("solve", { challenge: task.challenge, nonce }, signal);
    if (!token || Date.now() - issued >= refreshAfter) throw Error("Missing or stale token");
    return { token, issued, doneMessage };
  }

  function render(target, options = {}) {
    const element = typeof target === "string" ? document.querySelector(target) : target;
    if (!element) throw Error("Missing widget container");
    for (const [id, widget] of widgets) if (widget.element === element) return id;

    const option = key => options[key] ?? element.getAttribute("data-" + key);
    const sitekey = option("sitekey");
    const action = option("action") || "default";
    const manual = option("execution") === "execute";
    const form = element.closest("form");
    const id = "turnstile-" + created++;
    const field = document.createElement("input");
    field.type = "hidden";
    field.name = "cf-turnstile-response";
    // What the form says wins over the setting, which arrives with each task.
    const own = option("status");
    let presentation = own;
    const status = document.createElement("span");
    status.className = "torwache-status";
    status.dataset.state = "idle";
    status.lang = /^en(-|$)/i.test(element.closest("[lang]")?.lang) ? "en" : "de";
    const text = messages[status.lang];
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    element.append(field, status);

    let restoredStyles;
    function announce(state) {
      // Keep actionable messages visible and the live region in the accessibility tree.
      const hidden = (state === "done" && presentation === "hide-complete") ||
        (presentation === "screen-reader" && (state === "running" || state === "done"));
      status.dataset.state = state;
      const style = status.style;
      if (hidden && !restoredStyles) {
        restoredStyles = [];
        const clip = {
          position: "absolute", width: "1px", height: "1px",
          "overflow-x": "hidden", "overflow-y": "hidden", "clip-path": "inset(50%)",
        };
        for (const [key, value] of Object.entries(clip)) {
          restoredStyles.push([key, style.getPropertyValue(key), style.getPropertyPriority(key)]);
          style.setProperty(key, value);
        }
      } else if (!hidden && restoredStyles) {
        for (const property of restoredStyles) style.setProperty(...property);
        restoredStyles = null;
      }
      status.textContent = state === "idle" ? "" : text[state];
    }

    function notify(key, value) {
      const callback = option(key);
      const fn = typeof callback === "string" ? window[callback] : callback;
      if (typeof fn === "function") fn(value);
    }

    // Check once on opening. Only a form in use needs ongoing refreshes.
    let started = !manual;
    let engaged = !form || form.contains(document.activeElement);
    let blocked = false;
    let active;
    let timer;
    let expires = 0;
    let failures = 0;
    let retryAt = 0;

    async function attempt() {
      if (document.hidden || !element.isConnected || active || field.value) return;
      if (form && !form.getClientRects().length && getComputedStyle(form).display !== "contents") return;
      clearTimeout(timer);
      const controller = new AbortController();
      active = controller;
      const timeout = setTimeout(() => controller.abort(), 60000);
      const pending = setTimeout(() => {
        if (!status.textContent) announce("running");
      }, 1000);
      let result;
      try {
        // A synchronous reset or removal can cancel this attempt before it hits the network.
        await Promise.resolve();
        if (controller.signal.aborted) return;
        result = await solve(sitekey, action, controller.signal);
      } catch {
        // A reset invalidates this entire attempt, including a late failure.
        if (active !== controller) return;
        const delay = delays[failures++];
        announce(delay ? "retry" : "unavailable");
        if (delay) {
          retryAt = Date.now() + delay;
          timer = setTimeout(attempt, delay);
        }
        notify("error-callback", "unavailable");
        return;
      } finally {
        clearTimeout(pending);
        clearTimeout(timeout);
        if (active === controller) active = null;
      }
      if (controller.signal.aborted) return;
      failures = 0;
      presentation = own ?? (result.doneMessage ? null : "hide-complete");
      field.value = result.token;
      expires = result.issued + refreshAfter;
      timer = setTimeout(resume, Math.max(0, expires - Date.now()));
      if (status.textContent) announce(blocked ? "resubmit" : "done");
      blocked = false;
      notify("callback", field.value);
    }

    function resume() {
      if (!started || document.hidden) return;
      if (field.value && Date.now() >= expires) {
        field.value = "";
        announce("idle");
        started = engaged;
        notify("expired-callback");
      }
      if (failures > delays.length || (failures && Date.now() < retryAt)) return;
      if (started) attempt();
    }

    function execute() {
      engaged = true;
      started = true;
      failures = 0;
      resume();
    }

    function reset() {
      active?.abort();
      active = null;
      clearTimeout(timer);
      field.value = "";
      announce("idle");
      failures = 0;
      blocked = false;
      started = !manual;
      if (started) attempt();
    }

    // A page from the back/forward cache still holds a token that may already be used up.
    function restore(event) {
      if (!event.persisted) return resume();
      const hadToken = !!field.value;
      reset();
      if (hadToken) notify("expired-callback");
    }

    function interact() {
      engaged = true;
      if ((!started && !manual) || failures > delays.length) execute();
      else resume();
    }

    function guard(event) {
      interact();
      if (field.value || manual) return;
      event.preventDefault();
      blocked = true;
      if (!failures) announce("blocked");
    }

    const observer = form && new ResizeObserver(resume);
    function remove() {
      observer?.disconnect();
      active?.abort();
      active = null;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", resume);
      window.removeEventListener("pageshow", restore);
      if (form) {
        for (const event of ["focusin", "input", "pointerdown"]) form.removeEventListener(event, interact);
        form.removeEventListener("submit", guard, true);
      }
      field.remove();
      status.remove();
      widgets.delete(id);
    }

    widgets.set(id, {
      element, execute, reset, remove,
      response: () => field.value,
      expired: () => expires > 0 && Date.now() >= expires,
    });
    document.addEventListener("visibilitychange", resume);
    window.addEventListener("pageshow", restore);
    if (form) {
      for (const event of ["focusin", "input", "pointerdown"]) form.addEventListener(event, interact);
      form.addEventListener("submit", guard, true);
      // A dialog or hidden form may open long after the script has loaded.
      observer.observe(form);
    }
    resume();
    return id;
  }

  function find(target) {
    if (target == null) return widgets.values().next().value;
    if (widgets.has(target)) return widgets.get(target);
    const element = typeof target === "string" ? document.querySelector(target) : target;
    return Array.from(widgets.values()).find(widget => widget.element === element);
  }

  window.turnstile = {
    render,
    execute: target => find(target)?.execute(),
    reset: target => find(target)?.reset(),
    remove: target => find(target)?.remove(),
    getResponse: target => find(target)?.response(),
    isExpired: target => find(target)?.expired(),
  };

  function init() {
    if (source.searchParams.get("render") !== "explicit") {
      document.querySelectorAll(".cf-turnstile").forEach(element => render(element));
    }
    const onload = source.searchParams.get("onload");
    if (onload && typeof window[onload] === "function") window[onload]();
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
  else init();
})();
