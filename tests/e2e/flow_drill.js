// A drill from its first question to the end of its round, the way it is really used:
// one chapter with one topic, the answer written and saved, the next question asked for
// by every route. An answer that was written is graded, never dropped; a lone topic is
// not asked over and over; plain /drill stays in the chapter that is open.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt, type, $ }) => {
  const press = (k) => { const el = $("#prompt"); el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };
  const bar = () => (document.querySelector(".bar") || {}).textContent || "";
  // Whatever stands between here and the grade: the tutor's follow-up is skipped, a grade still owed is given.
  const settle = async (grade) => {
    if (document.querySelector(".bar.grades")) await prompt(grade, 2500);
    if (bar().includes("Follow-up")) await prompt("/skip", 2500);
  };
  // Ask, and if the answer is that the round is over for today, go round again with Enter.
  const ask = async (cmd) => {
    await prompt(cmd, 2500);
    if (!bar().includes("submits")) await prompt("", 2500);
  };
  await wait(800);
  // A chapter with nothing in it: there is nothing to ask, and that is said.
  await prompt("/new Empty Drill", 2500);
  await prompt("/drill", 1500);
  snap("k-empty");
  await prompt("/next", 1500);
  snap("k-empty-next");
  await prompt("/stop", 1000);
  snap("k-empty-stop");
  await prompt("/new Lone Drill", 2500);
  await keys("ggdGi- What is a phoneme?");
  key("Escape");
  await keys(":w"); key("Enter"); await wait(900);
  await prompt("/text", 1500);
  await keys("ggdGiSpeech has many parts.");
  key("Enter"); key("Enter");
  await keys("A phoneme is the smallest unit of sound that distinguishes one word from another.");
  key("Enter"); key("Enter");
  await keys("A voiced consonant is made with the vocal folds vibrating.");
  key("Enter"); key("Enter");
  await keys("A minimal pair is two words that differ in exactly one sound.");
  key("Escape");
  await keys(":w"); key("Enter"); await wait(900);
  await prompt("/done", 1500);
  snap("k-ready");

  // One topic, asked. Asking again with nothing written keeps it open: it does not come straight back.
  await prompt("/drill", 2500);
  snap("k-asked");
  await prompt("/drill", 2000);
  snap("k-stays");
  await prompt("/next", 2000);
  snap("k-stays-next");

  // The answer written on the sheet and saved, then the next question asked for: it is handed in.
  alt("2"); await wait(400);
  await keys("iThe smallest sound unit that tells words apart KANSWER1.");
  key("Escape"); await wait(200);
  await keys(":w"); key("Enter"); await wait(900);
  snap("k-saved");
  await prompt("/drill", 2500);
  snap("k-handed");
  await prompt("/next", 3000);
  snap("k-feedback");
  await prompt("/drill", 3000);
  snap("k-asked-at-grading");
  await settle("3");
  await wait(1500);
  snap("k-graded");

  // The one topic is answered: no route puts it up again today.
  await prompt("/drill", 2000);
  snap("k-lone");
  await prompt("/next", 2000);
  snap("k-lone-next");
  await prompt("", 2000);
  snap("k-lone-enter");

  // Two more topics. The drill asks them, never the one just asked while there is another.
  alt("1"); await wait(600);
  await keys("Go- What is a voiced consonant?");
  key("Enter");
  await keys("- What is a minimal pair?");
  key("Escape");
  await keys(":w"); key("Enter"); await wait(1500);
  await prompt("/drill", 2500);
  snap("k-second");
  // Typed into the prompt and not on the sheet, it is the answer all the same.
  await prompt("No idea, it is WRONG KANSWER2", 2500);
  snap("k-typed");
  await prompt("", 3000);
  snap("k-typed-feedback");
  await prompt("1", 2500);
  snap("k-missed");
  await prompt("", 2500);
  snap("k-third");
  // Enter in the prompt with an answer on the sheet hands it in.
  alt("2"); await wait(400);
  await keys("iThe point of it, in my own words KANSWER3.");
  key("Escape"); await wait(200);
  alt("3"); await wait(300);
  await prompt("", 2500);
  snap("k-enter-handed");
  await prompt("", 3000);
  await settle("3");
  await wait(800);
  snap("k-third-graded");

  // The round is over: said once, with the score; Enter then goes round again.
  await prompt("/drill", 2500);
  snap("k-round");
  await prompt("", 2500);
  snap("k-round-again");
  await prompt("/skip", 800);

  // Only an argument widens a drill.
  await prompt("/drill all", 2500);
  snap("k-all");
  await prompt("/skip", 800);
  await prompt("/drill Firmware", 2500);
  snap("k-tag");
  await prompt("/skip", 800);
  await ask("/drill lone-drill");
  snap("k-named");
  await prompt("/skip", 800);
  for (let i = 0; i < 6; i++) {
    await prompt("/drill", 2200);
    snap("k-plain-" + i);
    await prompt("/skip", 600);
  }
  // With a drill under way /next is its next question; /next chapter is the chapter's own order.
  await prompt("/next", 2500);
  snap("k-next-is-drill");
  await prompt("/skip", 800);
  await prompt("/next chapter", 2500);
  snap("k-walk");
  await prompt("/skip", 800);

  // A subject for the chapter, and a drill of that subject.
  await prompt("/tag Speech::Sounds", 1500);
  snap("k-tagged");
  await ask("/drill speech");
  snap("k-drill-tag");
  await prompt("/skip", 800);
  await ask("/drill #Speech::Sounds");
  snap("k-drill-tag-hash");
  await prompt("/skip", 800);
  await prompt("/drill nosuchsubjectatall", 1200);
  snap("k-drill-unknown");

  // Books, sections and chapters inside them, by Tab: one, then another beside it.
  await type("/drill spe");
  await wait(400);
  snap("k-tab-book");
  await type("/drill Speech::Sounds::Lo");
  press("Tab");
  await wait(400);
  snap("k-tab-chapter-in-book");
  press("Enter");
  await wait(2500);
  if (!bar().includes("submits")) await prompt("", 2500);
  snap("k-run-chapter-in-book");
  await prompt("/skip", 800);
  await type("/drill Speech fir");
  await wait(400);
  snap("k-tab-second");
  press("Tab");
  await wait(400);
  snap("k-tab-second-filled");
  await type("/drill Speech ");
  await wait(400);
  snap("k-tab-after-space");
  await type("");
  for (let i = 0; i < 6; i++) {
    await prompt("/drill Speech Firmware", 2200);
    snap("k-two-books-" + i);
    await prompt("/skip", 600);
  }
  await ask("/drill Lone drill");
  snap("k-by-title");
  await prompt("/skip", 800);
  await prompt("/drill Speech nosuchsubjectatall", 1200);
  snap("k-two-unknown");

  // A goal over the chapter, drilled worst first; /next from an answer hands it in there too.
  await prompt("/goal Speech sounds = lone-drill", 2500);
  if (bar().includes("saves the goal")) await prompt("", 1500);
  snap("k-goal-declared");
  await prompt("/drill goals", 1500);
  snap("k-goals-list");
  const listed = [...document.querySelectorAll("#log .entry")].map((e) => e.innerText).reverse().find((t) => t.includes("Speech sounds")) || "";
  const goal = (listed.split("\n").find((l) => l.includes("Speech sounds")) || "").match(/g\d+/);
  await prompt("/drill goals " + (goal ? goal[0] : "g-missing"), 2500);
  snap("k-goal-asked");
  alt("2"); await wait(400);
  await keys("iAnswered for the goal KANSWER6.");
  key("Escape"); await wait(200);
  await prompt("/next", 2500);
  snap("k-goal-handed");
  await prompt("", 3000);
  await settle("3");
  await wait(1500);
  snap("k-goal-next");
  await prompt("/stop", 1200);

  // From the answer sheet itself: :Forge next hands the answer in, and the next question follows its grade.
  await ask("/drill");
  snap("k-forge-asked");
  alt("2"); await wait(400);
  await keys("iWritten, then :Forge next KANSWER5.");
  key("Escape"); await wait(200);
  await keys(":Forge next"); key("Enter"); await wait(2500);
  snap("k-forge-next");
  await prompt("", 3000);
  await settle("3");
  await wait(2000);
  snap("k-forge-after");

  // /stop ends the run: Enter no longer goes on with it, and the day is summed up.
  await prompt("/stop", 1500);
  snap("k-stop-open");
  await prompt("", 1500);
  snap("k-stop-enter");
  // Stopping with an answer written does not drop it either.
  await ask("/drill");
  alt("2"); await wait(400);
  await keys("iWritten just before stopping KANSWER4.");
  key("Escape"); await wait(200);
  await prompt("/stop", 2500);
  snap("k-stop-written");
  await prompt("", 3000);
  await settle("3");
  await wait(800);
  snap("k-stop-graded");
  await prompt("", 1500);
  snap("k-stop-graded-enter");

  // /clear empties the tutor pane; with a question open, the question stays.
  await prompt("/clear", 800);
  snap("k-cleared");
  await ask("/drill");
  await prompt("/here", 800);
  await prompt("/clear", 800);
  snap("k-clear-open");
  await prompt("/skip", 800);
});
