// Helpers shared by the end-to-end flows, run inside the app's webview by
// tests/e2e/run.sh. Each step reports a snapshot of what the learner would see.
// Where several app windows share one desktop (Windows), only one of them is the active
// window, and a page in a window that is not active moves the keyboard between its
// elements without telling anyone: no focus events. A learner's window is always the
// active one, so here the page is told what it would have been told there.
(() => {
  const real = HTMLElement.prototype.focus;
  HTMLElement.prototype.focus = function (...args) {
    const before = document.activeElement;
    real.apply(this, args);
    if (document.hasFocus() || document.activeElement !== this || before === this) return;
    if (before && before !== document.body) {
      before.dispatchEvent(new FocusEvent("blur", { relatedTarget: this }));
      before.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: this }));
    }
    this.dispatchEvent(new FocusEvent("focus", { relatedTarget: before }));
    this.dispatchEvent(new FocusEvent("focusin", { bubbles: true, relatedTarget: before }));
  };
})();
window.forgeFlow = async (body) => {
  // On a slow computer every pause is stretched (E2E_SLOW=2 doubles them).
  const wait = (ms) => new Promise((r) => setTimeout(r, ms * (window.FORGE_SLOW || 1)));
  const $ = (s) => document.querySelector(s);
  const grid = (id) => [...document.querySelectorAll(`#${id} .nv-row`)].map((r) => r.textContent.trimEnd()).join("\n");
  const snap = (step, extra) => window.forgeReport({
    step,
    focus: document.activeElement && document.activeElement.id,
    status: $(".status") ? $(".status").innerText : "",
    heads: [...document.querySelectorAll(".pane-head")].map((h) => h.innerText.replace(/\s+/g, " ")),
    log: [...document.querySelectorAll("#log .entry")].map((e) => e.className.replace("entry ", "") + ": " + e.innerText),
    bar: $(".bar") ? $(".bar").innerText : "",
    side: $(".side-body") ? $(".side-body").innerText : "",
    wip: [...document.querySelectorAll(".home-list .row.leaf.wip-sec")].map((r) => (r.querySelector(".emblem") ? "WIP " : "") + r.querySelector(".t").textContent),
    emblems: [...document.querySelectorAll(".home-list .row:not(.wip-sec)")].filter((r) => r.querySelector(".emblem")).map((r) => r.querySelector(".t").textContent),
    tree: [...document.querySelectorAll(".home-list .row:not(.wip-sec)")].map((r) => "  ".repeat(Math.max(0, (parseInt(r.style.paddingLeft) - 8) / 14)) + (r.classList.contains("sel") ? "> " : "") + (r.classList.contains("continue") ? "Continue: " : "") + r.querySelector(".t").textContent + (r.querySelector(".w.wip") ? " [" + r.querySelector(".w.wip").textContent + "]" : "")),
    menu: [...document.querySelectorAll(".menu .item")].map((i) => i.innerText.replace(/\s+/g, " ").trim()),
    homeAsk: $(".home-ask") ? $(".home-ask").innerText.replace(/\s+/g, " ").trim() : "",
    homeConfirm: $(".home-confirm") ? $(".home-confirm").innerText.replace(/\s+/g, " ").trim() : "",
    preview: $(".preview") ? $(".preview").innerHTML : "",
    diags: $(".diags") ? $(".diags").innerText : "",
    answer: grid("ed-answer"),
    question: $(".qcard") ? ($(".qcard").dataset.key + " " + $(".qcard").innerText).trim() : "",
    which: $(".whichkey") ? $(".whichkey").innerText : "",
    sizes: $(".app") ? $(".app").getAttribute("style") : "",
    fonts: [document.fonts.check("13px \"Forge Sans\""), document.fonts.check("13px \"Forge Mono\"")],
    excerptEditor: grid("ed-excerpt"),
    mastery: grid("ed-mastery"),
    vimrc: grid("ed-vimrc"),
    todo: grid("ed-todo"),
    confusions: grid("ed-confusions"),
    confusedRows: [...document.querySelectorAll(".home-list .row")].filter((r) => r.querySelector(".confused")).map((r) => r.querySelector(".t").textContent + ": " + r.querySelector(".confused").textContent),
    fatal: $("#fatal") ? $("#fatal").innerText : "",
    cards: grid("ed-cards"),
    slash: [...document.querySelectorAll(".slash > div")].map((d) => (d.classList.contains("on") ? "> " : "") + d.innerText.replace(/\s+/g, " ").trim()),
    cursorTop: $("#ed-mastery .nv-cursor") ? $("#ed-mastery .nv-cursor").style.top : "",
    cardRows: [...document.querySelectorAll("#cards-list .row, #cards-list .branch")].map((r) => (r.classList.contains("sel") ? "> " : "") + (r.classList.contains("branch") ? r.innerText.toLowerCase() : r.innerText).replace(/\s+/g, " ").trim()),
    cardsMode: $(".cards") ? $(".cards").className : "",
    suggestion: $("#card-suggestion") ? $("#card-suggestion").innerText : "",
    left: $(".col.left") ? $(".col.left").innerText : "",
    input: $("#prompt") && $("#prompt").type !== "password" ? $("#prompt").value : "",
    layout: $(".app") ? $(".app").className : "",
    palette: !!$(".palette"),
    zoom: !!$(".app.zoom"),
    theme: $(".app").dataset.theme,
    panes: [...document.querySelectorAll(".pane")].filter((p) => p.offsetParent !== null).length,
    feed: [...document.querySelectorAll("#log .entry")].map((e) => e.className.replace("entry ", "") + ": " + e.textContent),
    focusVisible: !!(document.activeElement && document.activeElement.offsetParent !== null),
    shown: [...document.querySelectorAll(".pane")].filter((p) => p.offsetParent !== null).map((p) => ((p.querySelector(".pane-head .name") || {}).textContent || "").split(" · ")[0].trim()),
    focusedPanes: [...document.querySelectorAll(".pane.focused")].filter((p) => p.offsetParent !== null).map((p) => ((p.querySelector(".pane-head .name") || {}).textContent || "").split(" · ")[0].trim()),
    items: [...document.querySelectorAll(".home-list .row")].map((r) => r.dataset.item || "").filter((x) => x),
    homeFilter: $("#home-filter") ? $("#home-filter").value : "",
    focusTag: document.activeElement ? document.activeElement.tagName : "",
    ...(extra || {}),
  });
  // A snapshot that is on record, with what the app and its editors held, before the flow moves on.
  const shot = async (step, extra) => {
    snap(step, extra);
    for (let i = 0; i < 400 && !window.forgeAcks.has(step); i++) await wait(15);
  };
  const key = (k, mods = {}) => {
    const el = document.activeElement || document.body;
    el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods }));
  };
  const alt = (k) => key(k, { altKey: true });
  // Put text in the prompt as typing would, without sending it.
  const type = async (text) => {
    const el = $("#prompt");
    el.focus();
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, text);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(250);
  };
  const mouse = (el, kind, x, y, more = {}) => el.dispatchEvent(new (kind === "wheel" ? WheelEvent : MouseEvent)(kind, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0, ...more }));
  const click = async (selector, dx, dy) => {
    const el = $(selector), r = el.getBoundingClientRect();
    for (const kind of ["mousedown", "mouseup", "click"]) mouse(el, kind, r.left + dx, r.top + dy);
    await wait(500);
  };
  const wheel = async (selector, dx, dy, notches) => {
    const el = $(selector), r = el.getBoundingClientRect();
    for (let i = 0; i < notches; i++) mouse(el, "wheel", r.left + dx, r.top + dy, { deltaY: 120 });
    await wait(500);
  };
  const keys = async (text) => { for (const ch of text) { key(ch); await wait(4); } };
  const prompt = async (text, pause = 500) => {
    let el = $("#prompt");
    // Not on screen (a pane is zoomed): Alt+3 goes to it, as a person would.
    if (!el || el.offsetParent === null) {
      alt("3");
      for (let i = 0; i < 60 && (!(el = $("#prompt")) || el.offsetParent === null); i++) await wait(25);
    }
    el.focus();
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, text);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(80);
    key("Enter");
    await wait(pause);
  };

  // Home: the rows as shown, and moving the selection to the one whose name contains `name`.
  const homeRows = () => [...document.querySelectorAll(".home-list .row")].map((r) => ({
    el: r, name: r.querySelector(".t").textContent, sel: r.classList.contains("sel"), item: r.dataset.item || "",
    depth: (parseInt(r.style.paddingLeft) - 8) / 14, cls: r.className,
  }));
  const pick = async (name, kind) => {
    const rows = homeRows();
    const to = rows.findIndex((r) => r.name.includes(name) && !r.cls.includes("continue") && !r.cls.includes("wip-sec") && (!kind || r.cls.includes(kind)));
    const from = rows.findIndex((r) => r.sel);
    if (to < 0) return false;
    for (let i = 0; i < Math.abs(to - from); i++) { key(to > from ? "j" : "k"); await wait(60); }
    await wait(200);
    return true;
  };
  // Type a name into Home's naming line and keep it.
  const name = async (text, pause = 900) => {
    await wait(300);
    const el = $("#home-ask");
    if (!el) return false;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(el, text);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(120);
    el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await wait(pause);
    return true;
  };
  // Drag one Home row onto another with the mouse: `where` is the fraction of the target's height to drop at.
  const drag = async (fromName, toName, where = 0.5) => {
    const rows = homeRows().filter((r) => r.item);
    const a = rows.find((r) => r.name.includes(fromName)), b = rows.find((r) => r.name.includes(toName));
    if (!a || !b) return false;
    const ra = a.el.getBoundingClientRect(), rb = b.el.getBoundingClientRect();
    const x = ra.left + 60, y0 = ra.top + ra.height / 2, y1 = rb.top + rb.height * where;
    mouse(a.el, "mousedown", x, y0);
    for (let i = 1; i <= 6; i++) { mouse(document.elementFromPoint(x, y0 + (y1 - y0) * i / 6) || document.body, "mousemove", x, y0 + (y1 - y0) * i / 6); await wait(30); }
    const marks = [...document.querySelectorAll(".drop-into, .drop-before, .drop-after")].map((el) => el.className);
    mouse(document.elementFromPoint(x, y1) || document.body, "mouseup", x, y1);
    await wait(1200);
    return marks;
  };
  const tree = () => homeRows().filter((r) => !r.cls.includes("wip-sec")).map((r) => "  ".repeat(Math.max(0, r.depth)) + (r.cls.includes("continue") ? "> " : "") + r.name);

  await wait(800);
  await body({ wait, $, snap, shot, key, alt, keys, prompt, type, click, wheel, mouse, pick, name, drag, tree, homeRows });
  window.forgeReport({ step: "done" });
};
