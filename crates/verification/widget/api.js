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

  // `form` names the form in the statistics of the operator. `retry` marks an attempt that the widget
  // makes by itself after a failure, so that one visit is not counted as several.
  async function solve(sitekey, action, form, retry, signal) {
    // A start flag hides `webdriver`, but headless Chromium still names itself; no browser that
    // people use does. A hint only: whoever writes their own program sends what they like.
    const automation = !!navigator.webdriver || navigator.userAgent.includes("HeadlessChrome");
    const again = retry ? { retry: true } : {};
    const data = { sitekey, action, automation, ...(form && { form }), ...again };
    const task = await post("challenge", data, signal);
    const [nonce] = await Promise.all([
      compute(task, signal),
      // Allow for timer rounding at the boundary of the server's minimum age.
      new Promise(resolve => setTimeout(resolve, task.min_age_ms + 50)),
    ]);
    const doneMessage = task.done_message !== false;
    const issued = Date.now();
    const { token } = await post("solve", { challenge: task.challenge, nonce, ...again }, signal);
    if (!token || Date.now() - issued >= refreshAfter) throw Error("Missing or stale token");
    return { token, issued, doneMessage };
  }

  // The seal in the submit button: engraved lines that grow while the check runs, close with a
  // tick when it passed and tear when it is not possible. Size and colour are plain CSS on
  // `.torwache-seal`; the second line colour is `--torwache-seal-accent`.
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  // As specific as a bare `canvas` rule: it beats a page-wide canvas style and loses to any class.
  // The size containment keeps the bitmap from growing the element when a page sets `auto`.
  const sealStyle = "canvas:where(.torwache-seal){display:inline-block;flex:none;width:42px;height:42px;" +
    "contain:size;contain-intrinsic-size:42px;" +
    "margin:-9px 10px -9px -6px;padding:0;border:0;background:none;vertical-align:middle;pointer-events:none}";
  let sheet;
  const styledRoots = new WeakSet();

  // The document or the shadow root that holds the seal needs the default style once.
  function styleSeal(canvas) {
    const root = canvas.getRootNode();
    if (styledRoots.has(root) || !("adoptedStyleSheets" in root)) return;
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheet.replaceSync(sealStyle);
    }
    root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
    styledRoots.add(root);
  }

  const clamp = (u, a = 0, b = 1) => Math.max(0, Math.min(1, (u - a) / (b - a)));
  const ease = (u, a, b) => { const v = clamp(u, a, b); return v * v * (3 - 2 * v); };
  const mix = (a, b, u) => a + (b - a) * u;

  // WCAG relative luminance of an [r, g, b] colour.
  const luminance = rgb => [0.2126, 0.7152, 0.0722].reduce((sum, weight, i) => {
    const c = rgb[i] / 255;
    return sum + weight * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  }, 0);

  // The text colour of the button, so the seal follows the website. Read back as pixels, so that
  // every CSS colour format works.
  function sealColors(canvas) {
    const probe = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (!probe) return null;
    const pixel = color => {
      probe.clearRect(0, 0, 1, 1);
      probe.fillStyle = color;
      probe.fillRect(0, 0, 1, 1);
      return probe.getImageData(0, 0, 1, 1).data;
    };
    const style = getComputedStyle(canvas);
    const text = pixel(style.color);
    const light = 0.299 * text[0] + 0.587 * text[1] + 0.114 * text[2] > 150;
    // Light text gets the pale green of the engraving as second colour, dark text stays one colour.
    probe.fillStyle = style.color;
    // An unreadable value keeps the text colour.
    probe.fillStyle = style.getPropertyValue("--torwache-seal-accent").trim() || (light ? "#bfe8cf" : style.color);
    const accent = probe.fillStyle;
    // Red for a torn seal only where it stays readable on the button.
    let refused = style.color;
    const ground = canvas.parentElement && pixel(getComputedStyle(canvas.parentElement).backgroundColor);
    if (!light && ground) {
      const onWhite = ground[3] < 128 ? [255, 255, 255] : ground;
      const a = luminance(onWhite), b = luminance([168, 50, 42]);
      if ((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) >= 3) refused = "#a8322a";
    }
    return { ink: style.color, accent, refused };
  }

  // p: drawn 0..1, gap: torn open 0..1, refused: tear colour and cross, mark: tick or cross 0..1,
  // wander and at: a gap that travels while a check takes long.
  function drawSeal(canvas, colors, seed, { p = 0, gap = 0, refused = false, mark = 0, wander = 0, at = 0, zoom = 1 }) {
    const width = canvas.clientWidth, height = canvas.clientHeight;
    if (!width || !height || !colors) return;
    const ratio = window.devicePixelRatio || 1;
    const x = canvas.getContext("2d", { willReadFrequently: true });
    if (!x) return;
    // A new bitmap only for a new size; otherwise the old one is wiped.
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    x.setTransform(ratio, 0, 0, ratio, 0, 0);
    x.clearRect(0, 0, width, height);
    x.globalAlpha = 1;
    x.lineCap = "butt";
    x.lineJoin = "miter";
    const ink = refused ? colors.refused : colors.ink;
    const accent = refused ? colors.refused : colors.accent;

    const radius = Math.min(width, height) * 0.49, size = zoom * radius;
    let s = seed * 9973 + 17;
    const random = () => (s = (s * 16807 + 11) % 2147483647) / 2147483647;
    random();
    random();
    const n1 = 6 + (random() * 6 | 0), n2 = n1 * 2 + (random() * 5 | 0);
    const a1 = 0.11 + random() * 0.1, a2 = 0.05 + random() * 0.06, twist = random() * 6;
    const lines = 13, steps = 200;
    x.lineWidth = 0.8;
    if (p < 0.2) {
      x.globalAlpha = (1 - p * 5) * 0.6;
      x.strokeStyle = ink;
      for (let k = 0; k < 3; k++) {
        x.beginPath();
        x.arc(width / 2, height / 2, radius * (0.35 + k * 0.24), 0, 7);
        x.stroke();
      }
      if (p <= 0) return;
    }
    x.globalAlpha = 0.88;
    for (let k = 0; k < lines; k++) {
      const q = k / (lines - 1), end = steps * clamp(p * 1.6 - q * 0.6) | 0;
      x.strokeStyle = k % 3 ? ink : accent;
      x.beginPath();
      let pen = false;
      for (let i = 0; i <= end; i++) {
        const torn = gap > 0 && Math.abs((i + k * 7 + 25) % 50 - 31.5) < 7 * gap;
        if (torn || (wander && ((i / steps - at - k * 0.02) % 1 + 1) % 1 < 0.07 * wander)) {
          pen = false;
          continue;
        }
        const a = (i / steps + k * 0.03) * 2 * Math.PI;
        const z = (0.24 + 0.72 * q) *
          (1 + a1 * Math.sin(n1 * a + q * twist * 2) * (1 - q * 0.35) + a2 * Math.sin(n2 * a - q * 7)) * 0.82;
        const px = width / 2 + Math.cos(a) * z * size, py = height / 2 + Math.sin(a) * z * size;
        if (pen) x.lineTo(px, py);
        else x.moveTo(px, py);
        pen = true;
      }
      x.stroke();
    }
    x.globalAlpha = 1;
    if (!mark) return;
    x.globalCompositeOperation = "destination-out";
    x.beginPath();
    x.arc(width / 2, height / 2, radius * 0.36 * ease(mark, 0, 0.5), 0, 7);
    x.fill();
    x.globalCompositeOperation = "source-over";
    x.strokeStyle = ink;
    x.lineWidth = 2.6;
    x.lineCap = x.lineJoin = "round";
    const stroke = (u, ...points) => {
      if (!u) return;
      x.setLineDash([radius * 0.52 * u, 99]);
      x.beginPath();
      points.forEach(([px, py], i) => x[i ? "lineTo" : "moveTo"](width / 2 + radius * px, height / 2 + radius * py));
      x.stroke();
      x.setLineDash([]);
    };
    if (refused) {
      stroke(clamp(mark, 0.3, 0.65), [-0.15, -0.15], [0.15, 0.15]);
      stroke(clamp(mark, 0.65, 1), [0.15, -0.15], [-0.15, 0.15]);
    } else stroke(clamp(mark, 0.3, 1), [-0.16, 0], [-0.03, 0.13], [0.18, -0.13]);
  }

  function createSeal(form, seed) {
    const canvas = document.createElement("canvas");
    canvas.className = "torwache-seal";
    canvas.setAttribute("aria-hidden", "true");
    canvas.width = canvas.height = 42;
    // Older browsers without constructed stylesheets get the size only.
    if (!document.adoptedStyleSheets) canvas.style.width = canvas.style.height = "42px";
    let shape = { p: 0 };
    let frame = 0;

    // Colours are read once and again when something about the button changed.
    let colors = null;
    const paint = () => drawSeal(canvas, colors ||= sealColors(canvas), seed, shape);
    let queued = false;
    function repaint() {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => {
        queued = false;
        colors = null;
        paint();
      });
    }
    function animate(duration, step) {
      const from = performance.now();
      let drawn = 0;
      const next = () => {
        // Without motion only the final picture is drawn.
        const t = calm.matches ? duration : performance.now() - from;
        // A long check only moves the gap: 30 pictures a second are enough for that.
        if (t < 2000 || t >= duration || t - drawn >= 33) {
          drawn = t;
          shape = step(Math.min(t, duration));
          paint();
        }
        if (t < duration) frame = requestAnimationFrame(next);
      };
      next();
    }
    function set(state) {
      if (canvas.dataset.state === state) return;
      canvas.dataset.state = state;
      cancelAnimationFrame(frame);
      colors = null;
      const from = shape;
      if (state === "running") {
        // Without motion half a seal stands still.
        if (calm.matches) {
          shape = { p: 0.62 };
          paint();
        } else {
          animate(Infinity, t => ({
            p: 0.01 + 0.87 * (1 - Math.exp(-t / 360)), wander: ease(t, 1200, 1700), at: t / 2400,
          }));
        }
      } else if (state === "done") {
        animate(380, t => {
          const u = t / 380;
          return {
            p: mix(from.p, 1, ease(u, 0, 0.6)), wander: (from.wander || 0) * (1 - ease(u, 0, 0.4)), at: from.at,
            mark: clamp(u, 0.45, 1), zoom: 1 + 0.05 * Math.sin(Math.PI * ease(u, 0.45, 1)),
          };
        });
      } else if (state === "unavailable") {
        animate(460, t => {
          const u = t / 460;
          return {
            p: mix(from.p, 1, ease(u, 0, 0.35)), refused: true, mark: clamp(u, 0.5, 1),
            gap: clamp(u, 0.35, 0.5) * (1 + 0.4 * Math.sin(Math.PI * clamp(u, 0.45, 0.9))),
          };
        });
      } else {
        shape = { p: 0 };
        paint();
      }
    }

    // First submit button of the form. Pages replace button labels and add buttons late.
    function place() {
      const button = Array.from(form.elements).find(e => e.localName === "button" && e.type === "submit");
      if (button && canvas.parentNode === button) return;
      // A second widget of the same form does not add a second seal.
      if (button && !button.querySelector(":scope > .torwache-seal")) button.prepend(canvas);
      else canvas.remove();
      if (canvas.isConnected) styleSeal(canvas);
      repaint();
    }
    const changes = new MutationObserver(() => {
      place();
      repaint();
    });
    changes.observe(form, { childList: true, subtree: true, attributeFilter: ["class", "style", "disabled", "type"] });
    // Theme switches of a page usually sit on the root or the body.
    const theme = new MutationObserver(repaint);
    for (const root of [document.documentElement, document.body]) {
      if (root) theme.observe(root, { attributeFilter: ["class", "style", "data-theme"] });
    }
    const size = new ResizeObserver(repaint);
    size.observe(canvas);
    // Colours of a button often change on hover, focus and between light and dark.
    const events = ["pointerover", "pointerout", "focusin", "focusout", "transitionend"];
    for (const event of events) form.addEventListener(event, repaint);
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    scheme.addEventListener("change", repaint);

    place();
    set("idle");
    return {
      set,
      remove() {
        cancelAnimationFrame(frame);
        changes.disconnect();
        theme.disconnect();
        size.disconnect();
        for (const event of events) form.removeEventListener(event, repaint);
        scheme.removeEventListener("change", repaint);
        canvas.remove();
      },
    };
  }

  function render(target, options = {}) {
    const element = typeof target === "string" ? document.querySelector(target) : target;
    if (!element) throw Error("Missing widget container");
    for (const [id, widget] of widgets) if (widget.element === element) return id;

    const option = key => options[key] ?? element.getAttribute("data-" + key);
    const sitekey = option("sitekey");
    const action = option("action") || "default";
    const manual = option("execution") === "execute";
    const formId = option("form");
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
    // Each form gets its own pattern.
    const seed = Array.from(sitekey + " " + action).reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 997, 7);
    const seal = form && option("seal") !== "off" ? createSeal(form, seed) : null;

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
    // A failed attempt since the last success or reset: further ones are repetitions.
    let repeated = false;
    let retryAt = 0;

    async function attempt() {
      if (document.hidden || !element.isConnected || active || field.value) return;
      if (form && !form.getClientRects().length && getComputedStyle(form).display !== "contents") return;
      clearTimeout(timer);
      const controller = new AbortController();
      active = controller;
      seal?.set("running");
      const timeout = setTimeout(() => controller.abort(), attemptLimit);
      const pending = setTimeout(() => {
        if (!status.textContent) announce("running");
      }, 1000);
      let result;
      try {
        // A synchronous reset or removal can cancel this attempt before it hits the network.
        await Promise.resolve();
        if (controller.signal.aborted) return;
        result = await solve(sitekey, action, formId, repeated, controller.signal);
      } catch {
        // A reset invalidates this entire attempt, including a late failure.
        if (active !== controller) return;
        repeated = true;
        const delay = delays[failures++];
        announce(delay ? "retry" : "unavailable");
        seal?.set(delay ? "idle" : "unavailable");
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
      repeated = false;
      presentation = own ?? (result.doneMessage ? null : "hide-complete");
      field.value = result.token;
      expires = result.issued + refreshAfter;
      timer = setTimeout(resume, Math.max(0, expires - Date.now()));
      if (status.textContent) announce(blocked ? "resubmit" : "done");
      seal?.set("done");
      blocked = false;
      notify("callback", field.value);
    }

    function resume() {
      if (!started || document.hidden) return;
      if (field.value && Date.now() >= expires) {
        field.value = "";
        announce("idle");
        seal?.set("idle");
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
      seal?.set("idle");
      failures = 0;
      repeated = false;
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
      seal?.remove();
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
