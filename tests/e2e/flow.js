// The app with no API key: your own bullets as questions, self-graded.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt, type, click, wheel, mouse, pick, name, drag, tree, homeRows }) => {
  await wait(600);
  snap("start");
  // Home: move to another chapter, open it, come back by key.
  await pick("MSP430", "leaf");
  await wait(300);
  snap("home-moved");
  key("Enter");
  await wait(1500);
  snap("home-opened");
  alt("0");
  await wait(700);
  key("/");
  await wait(200);
  await (async () => { const el = document.getElementById("home-filter"); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set; set.call(el, "transistors"); el.dispatchEvent(new Event("input", { bubbles: true })); })();
  await wait(300);
  key("Enter");
  await wait(300);
  snap("home-filtered");
  key("Enter");
  await wait(1500);
  snap("home-back");
  // Unsaved typing survives a switch away and back (Alt+b toggles the last two).
  alt("1");
  await wait(300);
  key("G"); key("o"); key("Escape"); await keys("0C- An unsaved topic typed before switching?");
  key("Escape");
  await wait(200);
  alt("b");
  await wait(1500);
  snap("switch-away");
  alt("b");
  await wait(1500);
  key("G");
  await wait(300);
  snap("switch-return");
  // Put the chapter back as it was.
  await keys("Gdd:w");
  key("Enter");
  await wait(600);

  await prompt("/help");
  snap("help");

  // One full question: ask, answer in Vim, submit, confidence, grade.
  await prompt("/drill", 1200);
  snap("asked");
  await keys("iA transistor is a voltage controlled switch.");
  key("Escape");
  await wait(300);
  snap("answered");
  alt("Enter");
  await wait(600);
  snap("submitted");
  key("3");
  await wait(600);
  snap("confidence");
  snap("grade-buttons", { buttons: [...document.querySelectorAll(".bar.grades button.grade")].map((b) => b.innerText.replace(/\s+/g, " ").trim()) });
  key("3");
  await wait(600);
  snap("graded");
  // The grade can be taken back and given again, by key or by its button.
  await prompt("/undo", 700);
  snap("undone", { buttons: [...document.querySelectorAll(".bar.grades button.grade")].map((b) => b.innerText.replace(/\s+/g, " ").trim()) });
  key("1");
  await wait(600);
  snap("regraded-again");
  await prompt("/undo", 700);
  document.querySelector(".bar.grades button.grade.pass").click();
  await wait(700);
  snap("regraded-good");
  await prompt("/undo", 500);
  await prompt("/undo", 500);
  snap("undo-twice");
  document.querySelector(".bar.grades button.grade.pass").click();
  await wait(700);

  // Empty Enter repeats the drill; a second question may not be the same card.
  key("Enter");
  await wait(1200);
  snap("asked2");
  await prompt("/drill");
  snap("blocked");
  await prompt("/skip");
  snap("skipped");

  // Excerpt during a question marks it aided. (A drill was under way, so the chapter's own order is asked for by name.)
  await prompt("/next chapter", 1200);
  alt("4");
  await wait(700);
  snap("excerpt");
  alt("q");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("1");
  await wait(500);
  snap("empty-answer-fail");

  // Goals: list, filter, detail, back.
  alt("6");
  await wait(900);
  snap("goals");
  key("j"); key("j");
  await wait(100);
  key("Enter");
  await wait(400);
  snap("goal-detail");
  key("h");
  await wait(200);
  key("m");
  await wait(300);
  snap("goals-mastered");

  alt("7");
  await wait(900);
  snap("today");

  // Tab completes commands, then what a command takes; Shift+Tab goes back.
  await type("/dri");
  key("Tab");
  await wait(300);
  snap("tab-first");
  key("Tab");
  await wait(300);
  snap("tab-second");
  key("Tab", { shiftKey: true });
  await wait(300);
  snap("tab-back");
  await type("/open crypto");
  key("Tab");
  await wait(300);
  snap("tab-chapter");
  await type("/drill firmware::in");
  key("Tab");
  await wait(300);
  snap("tab-tag");
  await type("/histo");
  key("Tab");
  await wait(300);
  snap("tab-single");
  await type("");
  // The mouse works in every pane: a click puts the cursor there, the wheel scrolls.
  alt("1");
  await wait(1200);
  await click("#ed-mastery", 120, 150);
  snap("mouse-editor");
  await wheel("#ed-mastery", 120, 150, 5);
  snap("mouse-wheel");
  await click("#log", 30, 30);
  snap("mouse-log");
  await click(".pane-head", 20, 5);
  snap("mouse-head");
  await keys("gg");
  alt("m");
  await wait(900);
  await click("#ed-answer", 60, 30);
  snap("mouse-answer");

  // Cards: start one from the last topic, add highlighted code, lint, preview.
  await prompt("/card", 1500);
  snap("card");
  await keys("Go```rust");
  key("Enter");
  await keys("let x: u8 = 1;");
  key("Enter");
  await keys("```");
  key("Escape");
  await wait(700);
  snap("card-code");
  // Nothing goes to Anki before it was read and vetted.
  alt("Enter");
  await wait(900);
  snap("card-unvetted");
  alt("v");
  await wait(1000);
  snap("card-vetted");
  alt("Enter");
  await wait(1500);
  snap("card-send");
  // Changing a vetted card means reading it again.
  await keys("GoOne more line.");
  key("Escape");
  await wait(900);
  snap("card-edited");
  // A second card, picked by words from a topic and written by hand.
  await prompt("/card 3 terminals for MOS", 2000);
  snap("card-words");
  await keys("GoGate, source and drain.");
  key("Escape");
  await wait(900);
  // The list: every card, grouped by where it stands.
  alt("5");
  await wait(800);
  snap("card-list");
  key("c");
  await wait(500);
  snap("card-chapter");
  key("c");
  await wait(300);
  // Going through the cards that wait: Enter vets and moves on, x rejects.
  await prompt("/vet", 1000);
  snap("vet-walk");
  key("Enter");
  await wait(1000);
  snap("vet-one");
  key("x");
  await wait(1000);
  snap("vet-done");
  await prompt("/send all", 1500);
  snap("send-all");
  // Enter on a card in the list opens it in the editor.
  alt("5");
  await wait(500);
  key("Enter");
  await wait(900);
  snap("card-opened");

  // A new chapter: write a tagged topic, save, drill by tag.
  alt("q");
  // Mastery mode: a new chapter, typed as bullets, kept as work in progress, then finished.
  await prompt("/mastery E2E Chapter", 2000);
  snap("new-chapter");
  await keys("What does the e2e check prove? #e2e::flow");
  key("Enter");
  await keys("Is a second bullet started for me?");
  key("Escape");
  await wait(1500);
  snap("mastery-typed");
  // A chapter is its text and its topics: with no text nothing is asked and it cannot be finished.
  await prompt("/next");
  snap("no-text-next");
  await prompt("/drill e2e-chapter");
  snap("no-text-drill");
  alt("f");
  await wait(1200);
  snap("done-no-text");
  // The clipboard goes in as the chapter text; text already there is not replaced unasked.
  alt("1");
  await wait(300);
  key("Escape");
  await keys(":let @+ = 'Clipboard chapter text for the e2e check.'");
  key("Enter");
  await wait(400);
  // A Vim delete does not replace what was copied.
  await keys("Gddu");
  await wait(300);
  await prompt("/paste", 1500);
  snap("pasted");
  await prompt("/paste", 800);
  snap("paste-asks");
  // /text puts the cursor in the chapter text, beside the topics.
  await prompt("/text", 1200);
  await keys("GoThe e2e check proves the app works end to end.");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(1200);
  snap("text-added");
  await prompt("/next");
  snap("wip-not-asked");
  alt("1");
  await wait(400);
  alt("w");
  await wait(900);
  snap("wip-saved");
  alt("f");
  await wait(1200);
  snap("topic-saved");
  await prompt("/history");
  snap("history");
  // A finished chapter cannot lose its text: emptying it puts it back.
  await prompt("/text", 1000);
  await keys("ggdG:w");
  key("Enter");
  await wait(1800);
  snap("text-emptied");
  // Vim's own :q closes editing, not the app; an app command works at Vim's : line.
  await keys(":q");
  key("Enter");
  await wait(1200);
  snap("vim-q");
  await keys(":mastery");
  key("Enter");
  await wait(1500);
  key("Escape");
  snap("vim-ex");
  // The prompt remembers: Up brings back the last command, Ctrl+u clears the line.
  alt("3");
  await wait(300);
  key("ArrowUp");
  await wait(200);
  snap("prompt-up");
  key("u", { ctrlKey: true });
  await wait(200);
  snap("prompt-clear");
  await prompt("/export", 1500);
  snap("export");
  // Ctrl+j / Ctrl+k move between the editor and the command line, from Vim normal mode.
  alt("1");
  await wait(300);
  key("Escape");
  key("j", { ctrlKey: true });
  await wait(400);
  snap("ctrl-j");
  key("k", { ctrlKey: true });
  await wait(400);
  snap("ctrl-k");
  // Ctrl+l / Ctrl+h between the topics and the chapter text.
  key("l", { ctrlKey: true });
  await wait(400);
  snap("ctrl-l");
  key("h", { ctrlKey: true });
  await wait(400);
  snap("ctrl-h");
  // A card from the bullet the cursor is on in the Topics pane.
  key("Escape");
  await keys("gg/second bullet");
  key("Enter");
  await wait(400);
  alt("c");
  await wait(2200);
  snap("card-bullet");
  alt("q");
  await wait(400);
  alt("1");
  await wait(400);
  // In insert mode Ctrl+h keeps its Vim meaning (delete a character) and focus stays.
  key("G"); key("o"); key("Escape"); await keys("0C- abcd");
  key("h", { ctrlKey: true });
  await wait(300);
  snap("ctrl-h-insert");
  key("Escape");
  await keys("dd");
  // Alt+m leaves editing: just the answer sheet and the tutor.
  alt("m");
  await wait(1200);
  snap("study-again");
  // Vim settings are edited in the app and apply to every open editor on save.
  await prompt("/vimrc", 1800);
  snap("vimrc");
  await keys("Goset number");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(1500);
  snap("vimrc-applied");
  await keys("Gothis is not vim at all");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(1500);
  snap("vimrc-broken");
  await keys("Gdddd:w");
  key("Enter");
  await wait(1500);
  alt("q");
  await wait(500);
  snap("vimrc-fixed");
  // /focus gives the current pane the whole window, and back.
  alt("1");
  await wait(400);
  await prompt("/focus", 600);
  snap("focus-on");
  // With one pane on screen, the command line is a key away and takes over the window.
  alt("/");
  await wait(400);
  snap("focus-prompt");
  await prompt("/focus", 600);
  snap("focus-off");
  // An earlier version of the topics can be brought back.
  alt("1");
  await wait(200);
  key("G"); key("o"); key("Escape"); await keys("0C- A topic I will regret");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(900);
  // The chapter text changes too: an earlier version brings back both halves.
  await prompt("/text", 1000);
  await keys("GoRegretted text line.");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(900);
  await prompt("/history");
  snap("history-two");
  await prompt("/history 2", 1500);
  snap("history-restored");
  // Coming back later to add to a finished chapter: part of its name is enough.
  await prompt("/mastery e2e chap", 2000);
  await keys("A question added weeks later?");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(1000);
  snap("refined");
  alt("m");
  await wait(1000);
  // Filing the chapter under a subject and a book: tags are the chapter tree.
  await prompt("/tag OS::OSTEP::IO", 1500);
  snap("tagged");
  alt("0");
  await wait(700);
  snap("tree");
  // The cards made from the selected chapter are one key away.
  key("c");
  await wait(700);
  snap("tree-cards");
  // One key closes the list.
  key("q");
  await wait(500);
  snap("cards-closed");
  alt("q");
  await wait(400);
  await prompt("/tags");
  await prompt("/drill e2e", 1200);
  snap("drill-tag");
  await prompt("/skip");

  // Goals by command: pool a tag, drill it, remove it.
  await prompt("/goal E2E goal = e2e");
  snap("goal-declared");
  await prompt("/drill goals g5", 1200);
  snap("goal-drilled");
  await prompt("/skip");
  await prompt("/goal delete g5");
  await prompt("/drill goals g5");
  snap("goal-deleted");

  // The excerpt is edited in its own pane, then read there.
  await prompt("/excerpt edit", 1500);
  snap("excerpt-edit");
  await keys("GoThe e2e excerpt body.");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(500);
  await prompt("/mastery", 1200);
  snap("excerpt-read");
  // Ctrl+l and Ctrl+h switch between the two halves; each time it is one pane above the tutor.
  const seen = () => [document.activeElement && document.activeElement.id, [...document.querySelectorAll(".pane")].filter((p) => p.offsetParent !== null).length];
  alt("l");
  await wait(1200);
  const there = seen();
  alt("h");
  await wait(1200);
  window.forgeReport({ step: "halves-keys", there, back: seen() });
  alt("q");

  // Switching chapter and back keeps what was written.
  await prompt("/open comparch", 1500);
  snap("switched");
  await prompt("/open e2e-chapter", 1500);
  snap("switched-back");

  await prompt("/dump Section one", 900);
  snap("dump");
  await prompt("/skip");

  await prompt("/drill goals");
  snap("drill-goals");
  await prompt("/drill goals g1", 1200);
  snap("drill-goal-g1");
  await prompt("/skip");
  await prompt("/drill goals g3", 1200);
  snap("drill-goal-g3");
  await prompt("/skip");

  await prompt("/review", 1200);
  snap("review");
  await prompt("/skip");

  await prompt("/set");
  await prompt("/set retention 0.9");
  await prompt("/set theme light", 900);
  snap("settings");
  await prompt("/set theme dark", 600);

  alt("p");
  await wait(400);
  snap("palette");
  key("Escape");
  await wait(200);
  alt("2");
  await wait(200);
  alt("z");
  await wait(300);
  snap("zoom");
  alt("z");
  await wait(300);

  // Leader strip, then a key from it.
  alt(";");
  await wait(500);
  snap("whichkey");
  key("t");
  await wait(900);
  snap("whichkey-ran");
  alt(";");
  await wait(100);
  key("Escape");
  await wait(300);
  snap("whichkey-cancel");

  // Resize by keyboard: the left column, then the tutor dock.
  alt("1");
  await wait(300);
  key("L", { altKey: true, shiftKey: true });
  key("L", { altKey: true, shiftKey: true });
  key("K", { altKey: true, shiftKey: true });
  await wait(600);
  snap("resized");
  await prompt("/set motion off");
  snap("motion-off");
  await prompt("/set motion on");
  alt("q");
  await wait(200);
  alt("2");
  await wait(400);
  await prompt("/chapters", 600);
  alt("h");
  await wait(300);
  snap("focus-left");
  alt("q");
  await wait(200);
  alt("3");

  await prompt("/sync", 2500);
  snap("sync");
  await prompt("/remote " + window.FORGE_E2E_REMOTE, 3500);
  snap("remote");
  // Leader key that needs a word waits in the prompt.
  alt(";");
  await wait(100);
  key("N");
  await wait(400);
  snap("leader-prefill");
  await prompt("");

  // The key is stored in the keyring (a test entry), then removed.
  await prompt("/key");
  await prompt("sk-test-not-a-real-key", 1500);
  snap("key-saved");
  await prompt("/key clear", 1200);
  snap("key-cleared");

  await prompt("/nonsense");
  snap("unknown");
});
