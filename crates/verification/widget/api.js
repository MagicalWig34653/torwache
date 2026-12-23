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
  // A request that hangs is given up after a minute. The whole attempt may take four: without a
  // JIT the hardest challenge computes for minutes on a slow device, and it stays valid for five.
  const requestLimit = 60000;
  const attemptLimit = 240000;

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
  // The worker gets this function as text, so everything it needs lives inside it.
  function workerMain() {
    const K = new Int32Array([
      0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
      0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
      0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
      0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
      0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
      0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
      0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
      0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ]);
    const W = new Int32Array(64);

    // SHA-256 compression of the 64 bytes at `offset` into `state` (FIPS 180-4).
    function compress(state, view, offset) {
      for (let i = 0; i < 16; i++) W[i] = view.getInt32(offset + i * 4);
      for (let i = 16; i < 64; i++) {
        const x = W[i - 15], y = W[i - 2];
        W[i] = W[i - 16] + W[i - 7] +
          ((x >>> 7 | x << 25) ^ (x >>> 18 | x << 14) ^ (x >>> 3)) +
          ((y >>> 17 | y << 15) ^ (y >>> 19 | y << 13) ^ (y >>> 10));
      }
      let a = state[0], b = state[1], c = state[2], d = state[3];
      let e = state[4], f = state[5], g = state[6], h = state[7];
      for (let i = 0; i < 64; i++) {
        const t1 = (h + ((e >>> 6 | e << 26) ^ (e >>> 11 | e << 21) ^ (e >>> 25 | e << 7)) +
          ((e & f) ^ (~e & g)) + K[i] + W[i]) | 0;
        const t2 = (((a >>> 2 | a << 30) ^ (a >>> 13 | a << 19) ^ (a >>> 22 | a << 10)) +
          ((a & b) ^ (a & c) ^ (b & c))) | 0;
        h = g; g = f; f = e; e = (d + t1) | 0;
        d = c; c = b; b = a; a = (t1 + t2) | 0;
      }
      state[0] += a; state[1] += b; state[2] += c; state[3] += d;
      state[4] += e; state[5] += f; state[6] += g; state[7] += h;
    }

    // Search in script: the full blocks before the nonce are hashed once.
    function scriptSearch(prefix, bits) {
      const head = new TextEncoder().encode(prefix);
      const whole = head.length & ~63;
      const rest = head.length - whole;
      const start = new Int32Array([
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
      ]);
      const headView = new DataView(head.buffer);
      for (let offset = 0; offset < whole; offset += 64) compress(start, headView, offset);
      const tail = new Uint8Array(128);
      tail.set(head.subarray(whole));
      const view = new DataView(tail.buffer);
      const state = new Int32Array(8);
      return (from, to) => {
        for (let n = from; n < to; n++) {
          const digits = String(n);
          let length = rest;
          for (let i = 0; i < digits.length; i++) tail[length++] = digits.charCodeAt(i);
          const end = length + 9 > 64 ? 128 : 64;
          tail.fill(0, length, end);
          tail[length] = 0x80;
          view.setUint32(end - 4, (whole + length) * 8);
          state.set(start);
          compress(state, view, 0);
          if (end === 128) compress(state, view, 64);
          if (Math.clz32(state[0]) >= bits) return n;
        }
        return -1;
      };
    }

    async function webCryptoSearch(prefix, bits, from, to) {
      const encoder = new TextEncoder();
      // Batch calls across the Web Crypto boundary.
      for (let n = from; n < to; n += 64) {
        const hashes = await Promise.all(Array.from({ length: 64 }, (_, i) =>
          crypto.subtle.digest("SHA-256", encoder.encode(prefix + (n + i)))));
        const i = hashes.findIndex(hash => Math.clz32(new DataView(hash).getUint32(0)) >= bits);
        if (i !== -1) return n + i;
      }
      return -1;
    }

    // Script is many times faster than one Web Crypto call per nonce, but not without a JIT
    // (lockdown modes). Those switch WebAssembly off too, or show it in a short race.
    async function search(prefix, bits) {
      const script = scriptSearch(prefix, bits);
      if (typeof WebAssembly === "object") {
        let started = performance.now();
        let found = script(0, 4096);
        const scriptTime = (performance.now() - started) / 4096;
        if (found !== -1) return found;
        started = performance.now();
        // 64 bits never match: this only measures.
        await webCryptoSearch(prefix, 64, 0, 256);
        if (scriptTime <= (performance.now() - started) / 256) return script(4096, Infinity);
      }
      return webCryptoSearch(prefix, bits, 0, Infinity);
    }

    self.onmessage = async ({ data: { challenge, bits } }) => {
      try {
        self.postMessage(await search(challenge + ":", bits));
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
    const request = new AbortController();
    const stop = () => request.abort();
    signal.addEventListener("abort", stop);
    const timeout = setTimeout(stop, requestLimit);
    try {
      signal.throwIfAborted();
      const response = await fetch(new URL(path, api), {
        method: "POST", credentials: "omit", signal: request.signal,
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
      if (!response.ok) throw Error("Verification unavailable");
      return await response.json();
    } finally {
      clearTimeout(timeout);
      signal.removeEventListener("abort", stop);
    }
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
      const timeout = setTimeout(() => controller.abort(), attemptLimit);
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
