// The app's own key layer. Only Alt+<key> and Ctrl+Shift+P are taken; every
// other key reaches whatever has focus (Neovim, the prompt, a list).
(function () {
  if (window.forgeKeysInstalled) return;
  window.forgeKeysInstalled = true;

  const ALT = new Set(["0", "b", "m", "w", "f", "1", "2", "3", "4", "5", "6", "7", "h", "j", "k", "l", "o", "q", "z", "p",
    "/", "Enter", "n", "d", "x", "r", "c", "t", ".", "e", "g", ";", "H", "J", "K", "L", "v", "a", "?", "9", "8"]);
  let chord = false; // Alt+g was pressed; the next key is a grade
  let leader = false; // Alt+; was pressed; the next key picks from the which-key strip

  // macOS turns Option+<key> into another character (Option+1 -> "¡", Option+m -> "µ"),
  // so the app's Alt layer reads the physical key from e.code, not e.key.
  const appKeyOf = (e) => {
    const c = e.code;
    if (c === "Enter" || c === "NumpadEnter") return "Enter";
    if (c.length === 4 && c.startsWith("Key")) {
      const ch = c.slice(3).toLowerCase();
      return e.shiftKey ? ch.toUpperCase() : ch;
    }
    if (c.startsWith("Digit") && !e.shiftKey) return c.slice(5);
    if (c === "Slash" && e.shiftKey) return "?";
    if (!e.shiftKey) {
      if (c === "Slash") return "/";
      if (c === "Period") return ".";
      if (c === "Semicolon") return ";";
    }
    return e.key;
  };

  // On Home, Alt+j and Alt+k move the selected row among its neighbours.
  const homeOrder = (e) => e.altKey && (appKeyOf(e) === "j" || appKeyOf(e) === "k") && e.target.closest && e.target.closest("#side-home");

  window.forgeIsAppKey = (e) =>
    !homeOrder(e) && (chord || leader ||
    (e.altKey && !e.ctrlKey && !e.metaKey && ALT.has(appKeyOf(e))) ||
    (e.ctrlKey && e.shiftKey && e.code === "KeyP"));

  window.addEventListener("keydown", (e) => {
    if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
    const k = appKeyOf(e);
    // Ctrl+h/j/k/l move between panes. Inside an editor Vim decides (normal mode moves, insert keeps Vim's meaning).
    if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && k.length === 1 && "hjkl".includes(k) &&
        !(e.target.closest && e.target.closest(".nv"))) {
      e.preventDefault();
      e.stopPropagation();
      window.forgeKey && window.forgeKey(k);
      return;
    }
    if (!window.forgeIsAppKey(e)) return;
    e.preventDefault();
    e.stopPropagation();
    if (leader) {
      leader = false;
      window.forgeKey && window.forgeKey("leader:" + k);
    } else if (chord) {
      chord = false;
      window.forgeKey && window.forgeKey("g:" + k);
    } else if (e.ctrlKey) {
      window.forgeKey && window.forgeKey("p");
    } else {
      if (k === "g") chord = true;
      if (k === ";") leader = true;
      window.forgeKey && window.forgeKey(k);
    }
  }, true);

  // Focus an element that may only be mounted a frame or two from now.
  let focusAsk = 0, focusSeen = 0, focusWant = null;
  // The last few things that happened to the keyboard focus, for the checks to read when it goes wrong.
  const trace = (window.forgeFocusTrace = []);
  const note = (...what) => { trace.push([Math.round(performance.now()), ...what]); if (trace.length > 40) trace.shift(); };
  const takes = (el) => el && el.offsetParent !== null && getComputedStyle(el).visibility !== "hidden";
  window.forgeFocus = (id, n) => {
    // The app numbers its requests. One that arrives after a later one is dropped, and a newer request
    // replaces one still waiting for its pane to appear: an older one can never take the keyboard back.
    if (n !== undefined) {
      if (n < focusSeen) { note("dropped", id, n, focusSeen); return; }
      focusSeen = n;
    }
    const mine = ++focusAsk;
    focusWant = id;
    note("ask", id, n);
    // By the clock, not by frames: a long list of chapters can take seconds to draw on a busy computer.
    const until = performance.now() + 15000;
    const attempt = () => {
      if (mine !== focusAsk) return;
      const el = document.getElementById(id);
      // A pane that is about to be shown (focus mode, a side pane opening) cannot take focus until it is.
      if (takes(el)) {
        el.focus();
        // An editor pane can be on screen a moment before it can take the keyboard: keep trying until it has it.
        if (document.activeElement !== el) {
          if (performance.now() < until) requestAnimationFrame(attempt);
          return;
        }
        if (el.tagName === "TEXTAREA") el.setSelectionRange(el.value.length, el.value.length);
      } else if (performance.now() < until) requestAnimationFrame(attempt);
    };
    attempt();
  };
  // The keyboard is never nowhere. When the pane that had it is drawn again in another
  // place (the chapters going from the side to the whole page) or goes away, the pane
  // last asked for takes it as soon as it is there, and failing that the prompt.
  const rescue = () => {
    const at = document.activeElement;
    if (at && at !== document.body && at.isConnected && at.getClientRects().length) return;
    const want = focusWant && document.getElementById(focusWant);
    const to = takes(want) ? want : document.getElementById("prompt");
    if (takes(to)) to.focus();
    note("nowhere", at ? at.tagName : "none", focusWant, !!want, !!takes(want), to ? to.id : "none", (document.activeElement || {}).id || (document.activeElement || {}).tagName);
  };
  // At once when the page is redrawn under the keyboard, so no key falls in between;
  // and on a slow tick besides, for whatever a redraw does not explain.
  let rescuing = false;
  new MutationObserver(() => {
    if (rescuing || (document.activeElement && document.activeElement !== document.body)) return;
    rescuing = true;
    requestAnimationFrame(() => { rescuing = false; rescue(); });
  }).observe(document.documentElement, { childList: true, subtree: true });
  setInterval(rescue, 300);

  // A click anywhere in a pane puts the keyboard there: on its header, its
  // empty space or its text. Selecting text to copy is left alone.
  window.addEventListener("click", (e) => {
    const t = e.target;
    if (!t.closest) return;
    const pane = t.closest(".pane");
    if (!pane || t.closest(".nv, input, textarea, button, select, a, [tabindex]")) return;
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed) return;
    const into = [...pane.querySelectorAll(".nv, textarea, input, [tabindex]")]
      .find((el) => el.offsetParent !== null && getComputedStyle(el).visibility !== "hidden");
    if (into) into.focus();
  });

  // The log follows new text unless the reader has scrolled up.
  window.forgeFollow = (reset) => {
    const log = document.getElementById("log");
    if (!log) return;
    if (reset) log.dataset.away = "";
    if (!log.dataset.wired) {
      log.dataset.wired = "1";
      log.addEventListener("scroll", () => {
        log.dataset.away = log.scrollHeight - log.scrollTop - log.clientHeight > 60 ? "1" : "";
      });
    }
    if (!log.dataset.away) log.scrollTop = log.scrollHeight;
  };

  // Drag a divider: the size follows the pointer and is stored on release.
  let drag = null;
  window.addEventListener("pointerdown", (e) => {
    const d = e.target.closest && e.target.closest(".divider");
    if (!d) return;
    e.preventDefault();
    drag = { which: +d.dataset.size, value: null };
    document.body.classList.add("dragging");
  }, true);
  window.addEventListener("pointermove", (e) => {
    if (!drag) return;
    const app = document.querySelector(".app");
    const cols = document.querySelector(".cols").getBoundingClientRect();
    const three = !!document.querySelector(".cols.three");
    let v, name;
    if (drag.which === 0) { v = (e.clientX - cols.left) / cols.width * 100; name = "--w-left"; }
    else if (drag.which === 1) { v = (cols.right - e.clientX) / cols.width * 100; name = "--w-side"; }
    else { v = (cols.bottom - e.clientY) / cols.height * 100; name = "--h-tutor"; }
    app.style.setProperty(name, v.toFixed(2) + "%");
    drag.value = drag.which === 0 && three ? v / 0.67 : v;
  }, true);
  window.addEventListener("pointerup", () => {
    if (!drag) return;
    document.body.classList.remove("dragging");
    if (drag.value !== null && window.forgeKey) window.forgeKey("size:" + drag.which + ":" + drag.value.toFixed(2));
    drag = null;
  }, true);

  // Drag a row on Home: onto a book or section to move it there, between two rows to order it.
  let rowDrag = null;
  const rowAt = (el) => { const r = el && el.closest && el.closest(".home-list [data-item]"); return r && r.dataset.item ? r : null; };
  const clearDrop = () => document.querySelectorAll(".drop-into, .drop-before, .drop-after, .drag-from").forEach((el) => el.classList.remove("drop-into", "drop-before", "drop-after", "drag-from"));
  const endRowDrag = () => { clearDrop(); document.body.classList.remove("row-dragging"); rowDrag = null; };
  window.addEventListener("mousedown", (e) => {
    const r = e.button === 0 && rowAt(e.target);
    if (r) rowDrag = { from: r.dataset.item, x: e.clientX, y: e.clientY, on: false, to: null, side: null };
  }, true);
  window.addEventListener("mousemove", (e) => {
    if (!rowDrag) return;
    if (!rowDrag.on && Math.hypot(e.clientX - rowDrag.x, e.clientY - rowDrag.y) < 6) return;
    rowDrag.on = true;
    document.body.classList.add("row-dragging");
    clearDrop();
    const from = [...document.querySelectorAll(".home-list [data-item]")].find((el) => el.dataset.item === rowDrag.from);
    if (from) from.classList.add("drag-from");
    const t = rowAt(document.elementFromPoint(e.clientX, e.clientY));
    rowDrag.to = null;
    if (!t || t.dataset.item === rowDrag.from) return;
    const box = t.getBoundingClientRect(), f = (e.clientY - box.top) / box.height;
    const side = t.dataset.kind === "shelf" ? (f < 0.25 ? "before" : f > 0.75 ? "after" : "into") : (f < 0.5 ? "before" : "after");
    t.classList.add("drop-" + side);
    rowDrag.to = t.dataset.item;
    rowDrag.side = side;
  }, true);
  window.addEventListener("mouseup", () => {
    if (!rowDrag) return;
    const d = rowDrag;
    endRowDrag();
    if (!d.on) return;
    // The click that ends a drag is not a click on the row.
    const swallow = (c) => { c.stopPropagation(); c.preventDefault(); };
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 80);
    if (d.to && window.forgeKey) window.forgeKey("drop:" + JSON.stringify([d.from, d.to, d.side]));
  }, true);
  window.addEventListener("keydown", (e) => { if (e.key === "Escape" && rowDrag) endRowDrag(); }, true);

  // Keep a selected list row in view.
  window.forgeReveal = () => {
    requestAnimationFrame(() => {
      const el = document.querySelector(".side-body .row.sel");
      if (el) el.scrollIntoView({ block: "nearest" });
    });
  };
})();
