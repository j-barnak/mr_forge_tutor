// The Home page, the chapters side pane, one click to a chapter's topics, and the prompt's Tab and Enter.
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt, type, mouse, pick, name, tree, homeRows }) => {
  const press = (k, mods = {}) => { const el = $("#prompt"); el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods })); };
  const clickRow = async (text, kind) => {
    const row = homeRows().find((r) => r.name.includes(text) && !r.cls.includes("continue") && (!kind || r.cls.includes(kind)));
    if (!row) return false;
    const b = row.el.getBoundingClientRect();
    for (const k of ["mousedown", "mouseup", "click"]) mouse(row.el, k, b.left + 60, b.top + b.height / 2);
    await wait(1500);
    return true;
  };
  const sel = () => (homeRows().find((r) => r.sel) || {}).name || "";
  await wait(600);
  await shot("h-start");

  // The prompt keeps what is half typed when the view changes, and its earlier lines.
  await prompt("/today", 500);
  await prompt("/home", 600);
  await type("/half typed");
  alt("0");
  await wait(500);
  await shot("h-kept-home");
  await prompt("", 100);
  await type("");
  press("ArrowUp");
  await wait(200);
  await shot("h-earlier-line");
  await type("");

  // /study from Home goes to studying.
  await prompt("/study", 800);
  await shot("h-study");

  // An unfinished command that can only be one thing.
  await type("/cha");
  press("Enter");
  await wait(800);
  await shot("h-cha-enter");
  alt("q");
  await wait(300);
  await type("/cha");
  press("Tab");
  await wait(250);
  await shot("h-cha-tab");
  press("Enter");
  await wait(800);
  await shot("h-cha-tab-enter");
  alt("q");
  await wait(300);

  // Tab fills in what every match shares, then goes through them; the arrows too; Esc puts back.
  await type("/dr");
  press("Tab");
  await wait(250);
  await shot("h-dr-tab");
  press("Tab");
  await wait(250);
  await shot("h-dr-tab2");
  press("ArrowDown");
  await wait(250);
  await shot("h-dr-down");
  press("ArrowUp");
  await wait(250);
  await shot("h-dr-up");
  press("Tab", { shiftKey: true });
  await wait(250);
  await shot("h-dr-back");
  press("Escape");
  await wait(250);
  await shot("h-dr-esc");
  await type("");

  // One that could be several is not guessed; one that needs a word waits for it.
  await type("/d");
  press("Enter");
  await wait(500);
  await shot("h-d-enter");
  await type("/new");
  press("Enter");
  await wait(500);
  await shot("h-new-wait", { chapters: homeRows().length });
  await type("/boo");
  press("Enter");
  await wait(500);
  await shot("h-book-wait");
  await type("");

  // Chapter names: the closest first, any word, any order.
  await type("/open over");
  await wait(300);
  await shot("h-open-offers");
  await type("/open overview msp");
  await wait(300);
  await shot("h-open-words");
  press("Tab");
  await wait(250);
  await shot("h-open-words-tab");
  press("Enter");
  await wait(1800);
  await shot("h-open-words-enter");

  // /home is the whole page; /chapters is a pane beside the work.
  await prompt("/study", 600);
  await prompt("/chapters", 700);
  await shot("h-chapters-side");
  await prompt("/home", 700);
  await shot("h-home-page");
  await prompt("/chapters", 700);
  await shot("h-chapters-on-home");

  // One click on a chapter opens its topics, ready to type; a book is only picked.
  const bookName = (homeRows().find((r) => r.cls.includes("book")) || {}).name || "";
  await clickRow(bookName, "book");
  await shot("h-click-book", { picked: sel(), bookName });
  await clickRow("Transistors", "leaf");
  await shot("h-click-chapter");
  key("G"); key("o"); key("Escape");
  await keys("0C- Typed straight after one click?");
  key("Escape");
  await wait(900);
  await shot("h-click-typed");
  // From the side pane as well, with a question open.
  await prompt("/study", 500);
  await prompt("/drill", 1200);
  await prompt("/chapters", 700);
  await clickRow("MSP430", "leaf");
  await shot("h-click-mid-question");
  key("G"); key("o"); key("Escape");
  await keys("0C- Typed after a click from the side pane?");
  key("Escape");
  await wait(900);
  // The Continue row.
  alt("0");
  await wait(600);
  const cont = homeRows().find((r) => r.cls.includes("continue"));
  if (cont) { const b = cont.el.getBoundingClientRect(); for (const k of ["mousedown", "mouseup", "click"]) mouse(cont.el, k, b.left + 60, b.top + b.height / 2); }
  await wait(1500);
  await shot("h-click-continue");

  // /reset from an editor left in an odd state: everything back, nothing typed thrown away.
  alt("1");
  await wait(300);
  key("G"); key("o"); key("Escape");
  await keys("0C- Typed just before a reset?");
  key("Escape");
  await keys("q:");
  await wait(300);
  await prompt("/goals", 400);
  await prompt("/reset", 1800);
  await shot("h-reset");
  await prompt("/verify", 1500);
  await shot("h-verify");
  await shot("h-end");
});
