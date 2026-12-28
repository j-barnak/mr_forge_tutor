// Work in progress by default, saving that syncs by itself, every way of closing a pane,
// "what can I do here", the fuller /verify, and the schedule fit.
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt, pick, name, homeRows }) => {
  const ctrl = (k) => key(k, { ctrlKey: true });
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 700) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  const until = async (test, ms = 8000) => { for (let i = 0; i < ms / 100 && !test(); i++) await wait(100); };
  const feed = () => [...document.querySelectorAll("#log .entry")].map((e) => e.textContent);
  await wait(600);
  await prompt(`/remote ${window.FORGE_E2E_REMOTE}`, 3000);

  // Every way of making a chapter starts it as work in progress.
  await prompt("/new Wip By New", 1800);
  await shot("w-new");
  await prompt("/mastery Wip By Mastery", 2000);
  await shot("w-mastery");
  await prompt("/text Wip By Text", 2000);
  await shot("w-text");
  await prompt("/home", 900);
  key("a");
  await name("Wip By Key", 1800);
  await shot("w-key");
  await prompt("/home", 900);
  await shot("w-home");

  // Writing, saving, :wq and going elsewhere leave it in progress. The save syncs on its own.
  await prompt("/open wip-by-new", 1800);
  await prompt("/study", 900);
  await prompt("/mastery", 1500);
  await esc();
  // The last line is an empty bullet waiting to be written.
  await keys("GA What is a marker topic? #name::marker");
  key("Enter");
  await keys("Second topic that builds on it? #after::marker #subject");
  await esc();
  await ex("w", 800);
  await shot("w-saved");
  await wait(7000);
  await shot("w-saved-synced");
  await ex("wq", 1200);
  await shot("w-wq-editing");
  await prompt("/open wip-by-mastery", 1500);
  await prompt("/open wip-by-new", 1500);
  await shot("w-still-wip");
  // Finishing needs its text; with the text, /done finishes it and nothing else does.
  await prompt("/done", 1200);
  await shot("w-done-refused");
  await prompt("/study", 900);
  await prompt("/text", 1800);
  await esc();
  await keys("GoA marker is a known line of text put in to be found again later.");
  await esc();
  await ex("w", 1200);
  await prompt("/done", 1500);
  await shot("w-done");
  await prompt("/home", 900);
  await shot("w-home-after-done");
  await prompt("/tags", 900);
  await shot("w-tags");

  // Closing by habit, in studying: every way leaves a whole app.
  await prompt("/open wip-by-new", 1500);
  await prompt("/study", 1000);
  alt("2");
  await wait(400);
  await esc();
  await keys("iAn answer I was writing.");
  await esc();
  await ex("q");
  await shot("w-q-main");
  alt("z");
  await wait(400);
  alt("2");
  await wait(300);
  await esc();
  await ex("q");
  await shot("w-q-zoom");
  const ways = ["wq", "q!", "wq!", "qa", "qall", "wqa", "xa", "x", "close", "only", "hide", "cq", "exit", "bd", "qa!", "tabclose", "ZZ", "ZQ", "^Wc", "^Wq", "^Wo"];
  const leave = async (w) => {
    await esc();
    if (w === "ZZ" || w === "ZQ") { await keys(w); await wait(900); }
    else if (w.startsWith("^W")) { ctrl("w"); await wait(80); await keys(w[2]); await wait(900); }
    else await ex(w, 900);
  };
  for (const w of ways) {
    alt("2");
    await wait(350);
    await leave(w);
    await shot(`w-study-${w}`);
  }
  // The same while editing a chapter: topics above, tutor below.
  for (const w of ways) {
    await prompt("/study", 800);
    await prompt("/mastery", 1300);
    await shot(`w-editing-${w}`);
    await esc();
    await leave(w);
    await shot(`w-edit-${w}`);
  }
  // And in the side panes that hold an editor.
  await prompt("/vimrc", 1800);
  await esc();
  await ex("q", 900);
  await shot("w-q-vimrc");
  await prompt("/anki", 1500);
  alt("5");
  await wait(900);
  await esc();
  await ex("wq", 900);
  await shot("w-wq-cards");
  await prompt("/study", 900);
  await shot("w-after-quits");

  // What can I do here?
  await prompt("/here", 800);
  await shot("w-here");
  alt("2");
  await wait(300);
  alt("?");
  await wait(900);
  await shot("w-here-key");
  await prompt("/home", 900);
  await prompt("/here", 800);
  await shot("w-here-home");

  // The to-do list: a pane of its own, an item from anywhere, Enter ticks, :q closes.
  await prompt("/study", 900);
  await prompt("/todo read chapter five", 2500);
  await shot("w-todo-added");
  await prompt("/todo write   the topics", 1500);
  await shot("w-todo-two");
  alt("9");
  await wait(900);
  await esc();
  await keys("gg");
  key("Enter");
  await wait(300);
  await keys("Go");
  await keys("typed in the pane");
  key("Enter");
  await keys("and the next one");
  await esc();
  await ex("w", 1500);
  await shot("w-todo-ticked");
  await ex("q", 900);
  await shot("w-todo-closed");
  alt("9");
  await wait(1200);
  await shot("w-todo-again");
  await esc();
  await ex("wq", 900);
  await shot("w-todo-wq");

  // Labels: a tag on a whole chapter that does not move it, and drilling by it.
  await prompt("/open wip-by-new", 1500);
  await prompt("/study", 800);
  await prompt("/tag +Exam, +Week::Three", 1500);
  await shot("w-label-added");
  await prompt("/tag +exam", 900);
  await shot("w-label-again");
  await prompt("/tags", 800);
  await shot("w-label-shown");
  await prompt("/drill exam", 1800);
  await shot("w-label-drill");
  await prompt("/stop", 900);
  await prompt("/home", 900);
  await pick("Wip By Mastery");
  key("t");
  await name("Exam, Later", 1500);
  await shot("w-label-home");
  await prompt("/open wip-by-new", 1500);
  await prompt("/study", 800);
  await prompt("/tag -Exam", 1200);
  await shot("w-label-off");
  await prompt("/tag -Nothing", 900);
  await shot("w-label-off-none");
  await prompt("/drill exam", 1500);
  await shot("w-label-drill-none");
  await prompt("/stop", 600);

  // A question with code in it is one question, and is shown as code.
  await prompt("/mastery", 1500);
  await esc();
  await ex("call append(line('$'), ['- What does this code print?', '```c', '- not a topic', '# include <stdio.h>', '', '## Goals', 'int main(void) { return 7; }', '```', 'And why?'])", 400);
  await ex("w", 1500);
  await prompt("/study", 900);
  await prompt("/tags", 900);
  await shot("w-code-tags");
  let codeQ = null;
  for (let i = 0; i < 12 && !codeQ; i++) {
    await prompt("/drill week::three", 1500);
    const asked = [...document.querySelectorAll("#log .entry.question")].pop();
    if (asked && asked.textContent.includes("What does this code print")) codeQ = { text: asked.innerText, pres: asked.querySelectorAll("pre").length, code: [...asked.querySelectorAll("pre")].map((p) => p.textContent).join("") };
  }
  await shot("w-code-question", { codeQ, asked: [...document.querySelectorAll("#log .entry.question")].map((e) => e.textContent.slice(0, 60)) });
  await prompt("/stop", 800);

  // Confusions: a pane for each chapter, written in depth, open until settled or parked.
  await prompt("/open wip-by-new", 1500);
  await prompt("/study", 800);
  await prompt("/resolve 1 nothing yet", 800);
  await shot("w-conf-none");
  await prompt("/confusions why does the   walk happen twice", 2500);
  await shot("w-conf-added");
  await prompt("/stuck second one here", 1800);
  await shot("w-conf-two");
  alt("8");
  await wait(900);
  await esc();
  await keys("ggo  I expected a single walk.");
  await esc();
  await keys("Go```");
  key("Enter");
  await keys("- code, not a confusion");
  key("Enter");
  await keys("```");
  await esc();
  await ex("w", 1500);
  await shot("w-conf-deep");
  // Enter moves the confusion the cursor is in one step on, wherever in it the cursor is.
  await keys("gg");
  await keys("j");
  key("Enter");
  await wait(300);
  await ex("w", 1500);
  await shot("w-conf-entered");
  await keys("G");
  key("Enter");
  await wait(300);
  key("Enter");
  await wait(300);
  key("Enter");
  await wait(300);
  await ex("w", 1500);
  await shot("w-conf-cycled");
  await prompt("/home", 1200);
  await shot("w-conf-home");
  // The pane follows the chapter: what is written lands in the chapter that is open.
  await prompt("/open wip-by-new", 1500);
  alt("8");
  await wait(1000);
  await prompt("/open wip-by-mastery", 2200);
  alt("8");
  await wait(1200);
  await shot("w-conf-follow");
  await esc();
  await keys("ggO- the other chapter has one too");
  await esc();
  await ex("w", 1500);
  await shot("w-conf-other");
  await prompt("/open wip-by-new", 2200);
  alt("8");
  await wait(1200);
  await shot("w-conf-back");
  // Settling takes the learner's own words, and makes it a topic to be asked again.
  await prompt("/resolve 2", 900);
  await shot("w-conf-needs-words");
  await prompt("/resolve 2 the second walk fills the cache", 2500);
  await shot("w-conf-resolved");
  await prompt("/resolve 2 again", 800);
  await shot("w-conf-already");
  await prompt("/reopen 1", 1500);
  await shot("w-conf-reopened");
  await prompt("/done", 1500);
  await shot("w-conf-done");
  await prompt("/here", 700);
  await shot("w-conf-here");
  await prompt("/park 1", 1500);
  await shot("w-conf-parked");
  await prompt("/park 9", 800);
  await shot("w-conf-which");
  alt("8");
  await wait(900);
  await esc();
  await ex("q", 900);
  await shot("w-conf-closed");
  alt("8");
  await wait(1000);
  await esc();
  await ex("wq", 900);
  await shot("w-conf-wq");
  await wait(7000);
  await shot("w-conf-synced");

  // A book is in progress while it is empty or a chapter in it is; finished when all of them are.
  await prompt("/book Wip Shelf", 1500);
  await prompt("/home", 1200);
  await shot("w-book-empty");
  await prompt("/open wip-by-new", 1500);
  await prompt("/move Wip Shelf", 1500);
  await prompt("/home", 1200);
  await shot("w-book-done");
  await prompt("/open wip-by-mastery", 1500);
  await prompt("/move Wip Shelf", 1500);
  await prompt("/home", 1200);
  await shot("w-book-wip");

  await prompt("/fit", 1500);
  await shot("w-fit");
  await prompt("/fit check", 1200);
  await shot("w-fit-check");
  await prompt("/verify", 800);
  await until(() => feed().some((e) => e.includes("Chapter by chapter")), 20000);
  await wait(300);
  await shot("w-verify");
});
