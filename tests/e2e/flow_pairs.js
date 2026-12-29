// Every way of asking for a question, followed by every way of asking for the next one,
// with an answer written in between: 10 x 10 ordered pairs. Whatever the pair, the answer
// is handed in and graded, never dropped; /clear in the middle of every other pair empties
// the tutor pane and loses neither the question nor the answer.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt }) => {
  const WAYS = ["/drill", "/drill all", "/drill CS61C", "/drill goals g1", "/drill goals g2", "/review", "/next", "/next chapter", "", "/drill-code"];
  const text = () => document.body.innerText;
  const open = () => !!(document.querySelector(".qcard") && document.querySelector(".qcard").innerText.trim());
  const entries = () => document.querySelectorAll("#log .entry").length;
  // From a handed-in answer to its grade: skip the "how sure", then give the grade.
  const grade = async (g) => {
    for (let n = 0; n < 5; n++) {
      if (document.querySelector(".bar.grades")) { await prompt(g, 1300); return true; }
      if (text().includes("How sure are you")) await prompt("", 1300); else await wait(500);
    }
    return false;
  };
  await wait(800);
  alt("q");
  await wait(300);
  let n = 0;
  for (let i = 0; i < WAYS.length; i++) {
    for (let j = 0; j < WAYS.length; j++) {
      n += 1;
      const id = `${i}-${j}`;
      // Start clean: nothing open, an empty pane.
      await prompt("/stop", 700);
      await prompt("/clear", 500);
      // Enter and /next carry on what was last asked for: give them something to carry on.
      if (WAYS[i] === "" || WAYS[i] === "/next") await prompt(n % 2 ? "/drill all" : "/drill", 1500);
      if (WAYS[i] === "" || WAYS[i] === "/next") { if (open()) await prompt("/skip", 700); }
      await prompt(WAYS[i], 1600);
      // A round that is over for today goes round again on Enter.
      if (!open() && text().includes("Enter goes round")) await prompt("", 1600);
      const asked = open();
      snap(`kp-${id}-a`);
      if (!asked) continue;
      alt("2"); await wait(300);
      await keys(`iPAIR-${id}-END my answer to this one.`);
      key("Escape"); await wait(200);
      if (n % 3 === 0) { await keys(":w"); key("Enter"); await wait(500); }
      let before = -1;
      if (n % 2 === 0) {
        // Clearing the pane in the middle of a question.
        await prompt("/clear", 700);
        before = entries();
        snap(`kp-${id}-c`);
      }
      await prompt(WAYS[j], 1700);
      snap(`kp-${id}-b`);
      await grade(String(1 + ((i + j) % 4)));
      await wait(900);
      snap(`kp-${id}-g`);
    }
  }
  await prompt("/stop", 800);
  await prompt("/clear", 600);
  snap("kp-end");
  // Clearing an empty pane, twice, and with nothing ever asked.
  await prompt("/clear", 600);
  snap("kp-clear-empty");
  // The pane was cleared; the last grade can still be taken back and given again.
  await prompt("/undo", 900);
  snap("kp-undo-after-clear");
  await prompt("3", 1200);
  await prompt("/stop", 800);
  snap("kp-regraded");
});
