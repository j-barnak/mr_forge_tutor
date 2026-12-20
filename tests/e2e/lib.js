// Helpers shared by the end-to-end flows, run inside the app's webview by
// tests/e2e/run.sh. Each step reports a snapshot of what the learner would see.
window.forgeFlow = async (body) => {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const $ = (s) => document.querySelector(s);
  const grid = (id) => [...document.querySelectorAll(`#${id} .nv-row`)].map((r) => r.textContent.trimEnd()).join("\n");
  const snap = (step) => window.forgeReport({
    step,
    focus: document.activeElement && document.activeElement.id,
    status: $(".status") ? $(".status").innerText : "",
    heads: [...document.querySelectorAll(".pane-head")].map((h) => h.innerText.replace(/\s+/g, " ")),
    log: [...document.querySelectorAll("#log .entry")].map((e) => e.className.replace("entry ", "") + ": " + e.innerText),
    bar: $(".bar") ? $(".bar").innerText : "",
    side: $(".side-body") ? $(".side-body").innerText : "",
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
    fatal: $("#fatal") ? $("#fatal").innerText : "",
    cards: grid("ed-cards"),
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
  });
  const key = (k, mods = {}) => {
    const el = document.activeElement || document.body;
    el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods }));
  };
  const alt = (k) => key(k, { altKey: true });
  const keys = async (text) => { for (const ch of text) { key(ch); await wait(4); } };
  const prompt = async (text, pause = 500) => {
    const el = $("#prompt");
    el.focus();
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, text);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    await wait(80);
    key("Enter");
    await wait(pause);
  };

  await wait(800);
  await body({ wait, $, snap, key, alt, keys, prompt });
  window.forgeReport({ step: "done" });
};
