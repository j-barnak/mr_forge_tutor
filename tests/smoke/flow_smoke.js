// From nothing: a chapter is written, finished, studied and graded.
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt, type, mouse, homeRows }) => {
  const press = (k, mods = {}) => { const el = $("#prompt"); el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...mods })); };
  const buttons = () => [...document.querySelectorAll(".bar.grades button.grade")].map((b) => b.innerText.replace(/\s+/g, " ").trim());
  await wait(800);
  await shot("s-start", { ua: navigator.userAgent, platform: navigator.platform });

  // A chapter: its topics, then its text, then finished.
  await prompt("/new Smoke Chapter", 2500);
  await shot("s-new");
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 600) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  await esc();
  await keys("GAWhat does a smoke test check?");
  await esc();
  await keys("oWhy is it run first?");
  await esc();
  await ex("w");
  // A copy in the editor (yy) goes to the system clipboard.
  await keys("yy");
  await wait(500);
  await shot("s-topics");
  await prompt("/text", 1500);
  await shot("s-text-open");
  await esc();
  await keys("GoA smoke test checks that the thing starts and its main path works. It is run first because nothing else is worth testing if it fails.");
  await esc();
  await ex("w", 700);
  await shot("s-text");
  await prompt("/done", 1500);
  await shot("s-done");

  // Studied: asked, answered in the editor, handed in, graded by its button, taken back, graded again.
  await prompt("/drill", 1500);
  await shot("s-asked");
  await esc();
  await keys("ccIt checks that the thing starts.");
  await esc();
  await wait(300);
  alt("Enter");
  await wait(700);
  key("3");
  await wait(700);
  await shot("s-grading", { buttons: buttons() });
  const good = document.querySelector(".bar.grades button.grade.pass");
  if (good) good.click();
  await wait(800);
  await shot("s-graded");
  await prompt("/undo", 700);
  await shot("s-undone", { buttons: buttons() });
  key("4");
  await wait(800);
  await shot("s-regraded");

  // A second chapter, so Home has something to choose from; one click opens a chapter on its topics.
  await prompt("/new Second Chapter", 2500);
  await esc();
  await keys("GAWhat is the second chapter for?");
  await esc();
  await ex("w");
  await prompt("/home", 900);
  await shot("s-home");
  const row = homeRows().find((r) => r.name.includes("Smoke Chapter") && !r.cls.includes("continue"));
  if (row) { const b = row.el.getBoundingClientRect(); for (const k of ["mousedown", "mouseup", "click"]) mouse(row.el, k, b.left + 60, b.top + b.height / 2); }
  await wait(1800);
  await shot("s-clicked");
  await esc();
  await keys("GoTyped after one click?");
  await esc();
  await wait(900);
  await shot("s-click-typed");

  // The prompt: an unfinished command runs when it can only be one thing; Tab finishes it.
  await prompt("/study", 600);
  await type("/cha");
  press("Enter");
  await wait(800);
  await shot("s-cha-enter");
  alt("q");
  await wait(300);
  await type("/veri");
  press("Tab");
  await wait(300);
  await shot("s-tab");
  press("Enter");
  for (let i = 0; i < 150 && ![...document.querySelectorAll("#log .entry")].some((e) => e.textContent.includes("Everything is intact")); i++) await wait(100);
  await wait(300);
  await shot("s-verify");

  // Keys that macOS turns into other characters still mean the key that was pressed.
  const el = document.activeElement || document.body;
  el.dispatchEvent(new KeyboardEvent("keydown", { key: "º", code: "Digit0", altKey: true, bubbles: true, cancelable: true }));
  await wait(700);
  await shot("s-option-0");
  (document.activeElement || document.body).dispatchEvent(new KeyboardEvent("keydown", { key: "£", code: "Digit3", altKey: true, bubbles: true, cancelable: true }));
  await wait(500);
  await shot("s-option-3");
  await shot("s-end");
});
