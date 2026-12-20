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
    const task = await post("challenge", { sitekey, action, automation: !!navigator.webdriver }, signal);
    const [nonce] = await Promise.all([
      compute(task, signal),
      // Allow for timer rounding at the boundary of the server's minimum age.
      new Promise(resolve => setTimeout(resolve, task.min_age_ms + 50)),
    ]);
    const issued = Date.now();
    const { token } = await post("solve", { challenge: task.challenge, nonce }, signal);
    if (!token || Date.now() - issued >= refreshAfter) throw Error("Missing or stale token");
    return { token, issued };
  }

  function render(target, options = {}, implicit = false) {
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
    const status = document.createElement("span");
    status.lang = "de";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    element.append(field, status);

    function notify(key, value) {
      const callback = option(key);
      const fn = typeof callback === "string" ? window[callback] : callback;
      if (typeof fn === "function") fn(value);
    }

    let started = false;
    let active;
    let timer;
    let expires = 0;
    let failures = 0;
    let retryAt = 0;

    async function attempt() {
      if (document.hidden || form?.hidden || !element.isConnected || active || field.value) return;
      clearTimeout(timer);
      const controller = new AbortController();
      active = controller;
      const timeout = setTimeout(() => controller.abort(), 60000);
      const pending = setTimeout(() => {
        if (!status.textContent) status.textContent = "Sicherheitsprüfung läuft …";
      }, 1000);
      let result;
      try {
        result = await solve(sitekey, action, controller.signal);
      } catch {
        // A reset invalidates this entire attempt, including a late failure.
        if (active !== controller) return;
        const delay = delays[failures++];
        status.textContent = delay
          ? "Die Sicherheitsprüfung klappt gerade nicht. Ihre Eingaben bleiben erhalten, wir versuchen es gleich noch einmal."
          : "Die Sicherheitsprüfung ist nicht möglich. Bitte rufen Sie uns an oder schreiben Sie uns eine E-Mail.";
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
      field.value = result.token;
      expires = result.issued + refreshAfter;
      timer = setTimeout(resume, Math.max(0, expires - Date.now()));
      if (status.textContent) status.textContent = "Sicherheitsprüfung abgeschlossen.";
      notify("callback", field.value);
    }

    function resume() {
      if (!started || document.hidden) return;
      if (field.value && Date.now() >= expires) {
        field.value = "";
        status.textContent = "";
        notify("expired-callback");
      }
      if (failures > delays.length || (failures && Date.now() < retryAt)) return;
      if (started) attempt();
    }

    function execute() {
      started = true;
      failures = 0;
      resume();
    }

    function reset() {
      active?.abort();
      active = null;
      clearTimeout(timer);
      field.value = "";
      status.textContent = "";
      failures = 0;
      started = started && !manual;
      if (started) attempt();
    }

    function interact() {
      if ((!started && !manual) || failures > delays.length) execute();
      else resume();
    }

    function guard(event) {
      interact();
      if (!field.value && !manual) event.preventDefault();
    }

    function remove() {
      active?.abort();
      active = null;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", resume);
      window.removeEventListener("pageshow", resume);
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
    window.addEventListener("pageshow", resume);
    if (form) {
      for (const event of ["focusin", "input", "pointerdown"]) form.addEventListener(event, interact);
      form.addEventListener("submit", guard, true);
    }
    if (!manual && (!implicit || !form || form.contains(document.activeElement))) execute();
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
      document.querySelectorAll(".cf-turnstile").forEach(element => render(element, {}, true));
    }
    const onload = source.searchParams.get("onload");
    if (onload && typeof window[onload] === "function") window[onload]();
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init, { once: true });
  else init();
})();
