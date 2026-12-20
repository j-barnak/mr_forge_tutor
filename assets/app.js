// The app's own key layer. Only Alt+<key> and Ctrl+Shift+P are taken; every
// other key reaches whatever has focus (Neovim, the prompt, a list).
(function () {
  if (window.forgeKeysInstalled) return;
  window.forgeKeysInstalled = true;

  const ALT = new Set(["0", "b", "m", "w", "f", "1", "2", "3", "4", "5", "6", "7", "h", "j", "k", "l", "o", "q", "z", "p",
    "/", "Enter", "n", "d", "x", "r", "c", "t", ".", "e", "g", ";", "H", "J", "K", "L", "v", "a"]);
  let chord = false; // Alt+g was pressed; the next key is a grade
  let leader = false; // Alt+; was pressed; the next key picks from the which-key strip

  window.forgeIsAppKey = (e) =>
    chord || leader ||
    (e.altKey && !e.ctrlKey && !e.metaKey && ALT.has(e.key)) ||
    (e.ctrlKey && e.shiftKey && (e.key === "P" || e.key === "p"));

  window.addEventListener("keydown", (e) => {
    if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return;
    // Ctrl+h/j/k/l move between panes. Inside an editor Vim decides (normal mode moves, insert keeps Vim's meaning).
    if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && "hjkl".includes(e.key) && e.key.length === 1 &&
        !(e.target.closest && e.target.closest(".nv"))) {
      e.preventDefault();
      e.stopPropagation();
      window.forgeKey && window.forgeKey(e.key);
      return;
    }
    if (!window.forgeIsAppKey(e)) return;
    e.preventDefault();
    e.stopPropagation();
    if (leader) {
      leader = false;
      window.forgeKey && window.forgeKey("leader:" + e.key);
    } else if (chord) {
      chord = false;
      window.forgeKey && window.forgeKey("g:" + e.key);
    } else if (e.ctrlKey) {
      window.forgeKey && window.forgeKey("p");
    } else {
      if (e.key === "g") chord = true;
      if (e.key === ";") leader = true;
      window.forgeKey && window.forgeKey(e.key);
    }
  }, true);

  // Focus an element that may only be mounted a frame or two from now.
  window.forgeFocus = (id) => {
    let tries = 0;
    const attempt = () => {
      const el = document.getElementById(id);
      // A pane that is about to be shown (focus mode, a side pane opening) cannot take focus until it is.
      if (el && el.offsetParent !== null && getComputedStyle(el).visibility !== "hidden") {
        el.focus();
        if (el.tagName === "TEXTAREA") el.setSelectionRange(el.value.length, el.value.length);
      } else if (tries++ < 40) requestAnimationFrame(attempt);
    };
    attempt();
  };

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

  // Keep a selected list row in view.
  window.forgeReveal = () => {
    requestAnimationFrame(() => {
      const el = document.querySelector(".side-body .row.sel");
      if (el) el.scrollIntoView({ block: "nearest" });
    });
  };
})();
