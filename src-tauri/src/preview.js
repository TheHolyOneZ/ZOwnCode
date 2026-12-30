(() => {
  if (window.__zown || window.parent === window) return;
  window.__zown = true;
  const still = document.currentScript?.dataset.still !== undefined;
  const tell = (message) => window.parent.postMessage({ zown: message }, "*");
  tell({ kind: "start" });
  const words = (value) => {
    try {
      if (value instanceof Error) return `${value.name}: ${value.message}`;
      if (value instanceof Element) return value.outerHTML.slice(0, 300);
      return typeof value === "object" && value !== null ? JSON.stringify(value) : String(value);
    } catch {
      return String(value);
    }
  };
  const log = (level, text) => tell({ kind: "log", level, text: String(text).slice(0, 4000) });
  for (const level of ["debug", "log", "info", "warn", "error"]) {
    const own = console[level];
    console[level] = (...args) => {
      log(level === "debug" || level === "info" ? "log" : level, args.map(words).join(" "));
      own.apply(console, args);
    };
  }
  const short = (url) => String(url).replace(location.origin, "");
  window.addEventListener(
    "error",
    (e) => {
      const el = e.target;
      if (el instanceof Element) log("error", `Couldn't load ${short(el.src || el.href || el.tagName)}`);
      else log("error", `${e.message}${e.filename ? ` (${short(e.filename)}:${e.lineno})` : ""}`);
    },
    true,
  );
  window.addEventListener("unhandledrejection", (e) => log("error", words(e.reason)));

  const here = () =>
    tell({ kind: "at", path: location.pathname + location.search + location.hash, title: document.title });
  for (const name of ["pushState", "replaceState"]) {
    const own = history[name];
    history[name] = function (...args) {
      own.apply(this, args);
      here();
    };
  }
  window.addEventListener("popstate", here);
  window.addEventListener("hashchange", here);

  const key = `zown-scroll ${location.pathname}`;
  document.addEventListener("DOMContentLoaded", () => {
    here();
    const [x, y] = (sessionStorage.getItem(key) || "").split(",").map(Number);
    sessionStorage.removeItem(key);
    if (y || x) window.addEventListener("load", () => window.scrollTo(x || 0, y || 0), { once: true });
  });
  const again = () => {
    sessionStorage.setItem(key, `${window.scrollX},${window.scrollY}`);
    location.reload();
  };
  window.addEventListener("message", (e) => {
    if (e.source !== window.parent) return;
    if (e.data === "zown-reload") again();
    if (e.data === "zown-back") history.back();
    if (e.data === "zown-forward") history.forward();
    if (e.data === "zown-pick") pick.start();
    if (e.data === "zown-pick-off") pick.stop();
  });

  const pick = (() => {
    let layer = null;
    let on = false;
    let under = null;
    let chosen = [];
    let asked = 0;
    const box = (kind) => {
      const el = document.createElement("div");
      el.className = kind;
      el.append(document.createElement("span"));
      layer.shadowRoot.append(el);
      return el;
    };
    const build = () => {
      layer = document.createElement("zown-pick");
      layer.style.cssText =
        "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;display:block";
      const look = document.createElement("style");
      look.textContent =
        "div{position:fixed;box-sizing:border-box;border:2px solid #ff7a1a;border-radius:3px;background:rgb(255 122 26/.13);display:none}" +
        "div.picked{background:none;box-shadow:0 0 0 2px rgb(0 0 0/.35)}" +
        "span{position:absolute;left:-2px;bottom:100%;margin-bottom:3px;padding:2px 6px;border-radius:3px;background:#ff7a1a;color:#1a0d02;font:600 11px/1.35 system-ui,sans-serif;white-space:nowrap}" +
        "div.low span{bottom:auto;top:2px;left:2px;margin:0}";
      layer.attachShadow({ mode: "open" }).append(look);
      document.documentElement.append(layer);
    };
    const place = (el, target, label) => {
      const r = target?.isConnected ? target.getBoundingClientRect() : null;
      el.style.display = r && (r.width || r.height) ? "block" : "none";
      if (!r) return;
      el.style.left = `${r.left}px`;
      el.style.top = `${r.top}px`;
      el.style.width = `${r.width}px`;
      el.style.height = `${r.height}px`;
      el.classList.toggle("low", r.top < 22);
      el.firstChild.textContent = label;
    };
    const nameOf = (el) => {
      const id = el.id ? `#${el.id}` : "";
      const first = !id && typeof el.className === "string" ? el.className.trim().split(/\s+/)[0] : "";
      return `${el.tagName.toLowerCase()}${id}${first ? `.${first}` : ""}`;
    };
    let hover = null;
    const draw = () => {
      asked = 0;
      if (!layer) return;
      const size = under ? under.getBoundingClientRect() : null;
      place(
        hover,
        on && !chosen.some((c) => c.el === under) ? under : null,
        under ? `${nameOf(under)}  ${Math.round(size.width)} × ${Math.round(size.height)}` : "",
      );
      chosen.forEach((c, i) => place(c.box, c.el, chosen.length > 1 ? String(i + 1) : nameOf(c.el)));
    };
    const later = () => {
      if (!asked) asked = requestAnimationFrame(draw);
    };
    const clean = (text, most) => String(text).replace(/\s+/g, " ").trim().slice(0, most);
    const pathTo = (el) => {
      const parts = [];
      for (let at = el; at && at.nodeType === 1 && parts.length < 7; at = at.parentElement) {
        if (at.id && /^[A-Za-z][\w-]*$/.test(at.id)) {
          parts.unshift(`#${at.id}`);
          break;
        }
        const tag = at.tagName.toLowerCase();
        const same = at.parentElement
          ? [...at.parentElement.children].filter((c) => c.tagName === at.tagName)
          : [];
        parts.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(at) + 1})` : tag);
        if (tag === "body") break;
      }
      return parts.join(" > ");
    };
    const fromUrl = (text) => {
      for (const [found] of String(text).matchAll(/https?:\/\/[^\s)]+/g)) {
        try {
          const url = new URL(found.replace(/(:\d+){1,2}$/, ""));
          if (url.origin !== location.origin) continue;
          if (/node_modules|\/@|\/_next\/|\/__zown|\/deps\/|jsx-(dev-)?runtime/.test(url.pathname)) continue;
          return decodeURIComponent(url.pathname).replace(/^\//, "");
        } catch {}
      }
      return "";
    };
    const sourceOf = (el) => {
      const names = [];
      let file = "";
      let line = 0;
      let around = false;
      const note = (f, l, outer = false) => {
        if (!file && f) {
          file = String(f);
          line = Number(l) || 0;
          around = outer;
        }
      };
      for (let at = el, n = 0; at && n < 12 && !file; at = at.parentElement, n++) {
        const svelte = at.__svelte_meta?.loc;
        if (svelte) note(svelte.file, svelte.line, n > 0);
        const inspected = at.getAttribute?.("data-v-inspector")?.split(":");
        if (inspected) note(inspected[0], inspected[1], n > 0);
        note(at.getAttribute?.("data-astro-source-file"), at.getAttribute?.("data-astro-source-loc"), n > 0);
        const vue = at.__vueParentComponent;
        if (vue) {
          for (let c = vue; c && names.length < 4; c = c.parent) {
            note(c.type?.__file);
            const name = c.type?.name || c.type?.__name;
            if (name) names.push(name);
          }
        }
        const key = Object.keys(at).find((k) => k.startsWith("__reactFiber$"));
        if (key) {
          for (let f = at[key], m = 0; f && m < 60 && names.length < 4; f = f.return, m++) {
            note(f._debugSource?.fileName, f._debugSource?.lineNumber, m > 0);
            if (!file && f._debugStack) note(fromUrl(f._debugStack.stack ?? f._debugStack), 0, m > 0);
            const type = f.type?.type ?? f.type?.render ?? f.type;
            const name = typeof type === "function" ? type.displayName || type.name : "";
            if (name && name !== names.at(-1)) names.push(name);
          }
          break;
        }
      }
      return { file: file.slice(0, 400), line, around, component: names.reverse().join(" > ").slice(0, 200) };
    };
    const LOOK = [
      "display",
      "font-family",
      "font-size",
      "font-weight",
      "line-height",
      "color",
      "background-color",
      "background-image",
      "padding",
      "margin",
      "border",
      "border-radius",
      "box-shadow",
      "gap",
      "text-align",
      "opacity",
    ];
    const DULL = /^(none|normal|auto|0px|0px none .*|rgba\(0, 0, 0, 0\)|1|start|)$/;
    const about = (el) => {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      return {
        tag: el.tagName.toLowerCase(),
        name: nameOf(el),
        text: clean(el.innerText || el.getAttribute("alt") || el.getAttribute("aria-label") || el.value || "", 160),
        html: clean(el.outerHTML, 1500),
        selector: pathTo(el),
        style: LOOK.map((k) => [k, clean(style.getPropertyValue(k), 120)])
          .filter(([, v]) => !DULL.test(v))
          .map(([k, v]) => `${k}: ${v}`)
          .join("; "),
        box: [r.left, r.top, r.width, r.height].map(Math.round),
        view: [innerWidth, innerHeight],
        ...sourceOf(el),
      };
    };
    const at = (e) => {
      const el = document.elementFromPoint(e.clientX, e.clientY);
      return el && el !== document.documentElement ? el : null;
    };
    const stay = (e) => {
      if (e.cancelable) e.preventDefault();
      e.stopImmediatePropagation();
    };
    const move = (e) => {
      stay(e);
      under = at(e);
      later();
    };
    const press = (e) => {
      stay(e);
      const el = under ?? at(e);
      if (!el) return;
      const again = chosen.findIndex((c) => c.el === el);
      if (!e.shiftKey) {
        for (const c of chosen) c.box.remove();
        chosen = [];
      }
      if (e.shiftKey && again >= 0) {
        chosen[again].box.remove();
        chosen.splice(again, 1);
      } else if (chosen.length < 8) chosen.push({ el, box: box("picked") });
      draw();
      tell({ kind: "picked", items: chosen.map((c) => about(c.el)), more: e.shiftKey });
    };
    const keys = (e) => {
      if (e.key === "Escape") {
        stay(e);
        stop();
        tell({ kind: "picked", items: [], more: false });
      }
      if ((e.key === "ArrowUp" || e.key === "ArrowDown") && under) {
        stay(e);
        const next = e.key === "ArrowUp" ? under.parentElement : under.firstElementChild;
        if (next && next !== document.documentElement) under = next;
        later();
      }
    };
    const BLOCKED = [
      "pointerdown",
      "pointerup",
      "mousedown",
      "mouseup",
      "mouseover",
      "mouseenter",
      "touchstart",
      "touchend",
      "dblclick",
      "contextmenu",
      "submit",
    ];
    const listen = (yes) => {
      const way = yes ? "addEventListener" : "removeEventListener";
      window[way]("mousemove", move, true);
      window[way]("click", press, true);
      window[way]("keydown", keys, true);
      for (const name of BLOCKED) window[way](name, stay, { capture: true, passive: false });
      document.documentElement.style.cursor = yes ? "crosshair" : "";
    };
    const stop = () => {
      if (on) listen(false);
      on = false;
      under = null;
      chosen = [];
      window.removeEventListener("scroll", later, true);
      window.removeEventListener("resize", later);
      layer?.remove();
      layer = null;
      hover = null;
    };
    const start = () => {
      if (!layer?.isConnected) {
        build();
        hover = box("over");
        window.addEventListener("scroll", later, true);
        window.addEventListener("resize", later);
      }
      if (on) return;
      on = true;
      listen(true);
    };
    return { start, stop };
  })();

  document.addEventListener("click", (e) => {
    const link = e.target instanceof Element ? e.target.closest("a[href]") : null;
    if (!link || e.defaultPrevented || !e.isTrusted || !/^https?:$/.test(link.protocol)) return;
    if (link.origin === location.origin) {
      if (link.target && link.target !== "_self") link.target = "_self";
      return;
    }
    e.preventDefault();
    tell({ kind: "open", url: link.href });
  });

  if (still) return;
  const live = new EventSource("/__zown/live");
  live.addEventListener("page", again);
  live.addEventListener("style", () => {
    const links = [...document.querySelectorAll('link[rel~="stylesheet"][href]')].filter((l) =>
      l.href.startsWith(location.origin),
    );
    if (links.length === 0) return again();
    for (const old of links) {
      const next = old.cloneNode();
      const url = new URL(old.href);
      url.searchParams.set("zown", Date.now());
      next.href = url;
      next.addEventListener("load", () => old.remove(), { once: true });
      old.after(next);
    }
  });
})();
