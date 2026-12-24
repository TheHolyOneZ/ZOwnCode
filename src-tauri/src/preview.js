(() => {
  if (window.__zown || window.parent === window) return;
  window.__zown = true;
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
  });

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
