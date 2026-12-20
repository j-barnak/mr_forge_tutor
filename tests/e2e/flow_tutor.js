// The app with the tutor and Anki connected (both are local stand-ins).
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt }) => {
  await wait(600);
  alt("q");
  await wait(300);
  snap("start");

  // Recall, then elaboration: the two-step that matters most.
  await prompt("/drill", 1800);
  snap("asked");
  await keys("iThe gate voltage decides whether current flows.");
  key("Escape");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("4");
  await wait(1800);
  snap("feedback");
  key("Enter");
  await wait(600);
  snap("graded");
  await prompt("Because without a gate you could not build logic from it.", 1800);
  snap("elaborated");

  // Hint, wrong answer, tutor suggests fail, learner overrides to partial.
  await prompt("/next", 1800);
  await prompt("/hint", 1500);
  snap("hint");
  alt("2");
  await wait(200);
  await keys("iWRONG answer on purpose.");
  key("Escape");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("Enter");
  await wait(1800);
  snap("feedback-fail");
  key("2");
  await wait(600);
  snap("override");

  await prompt("what does that question mean?", 1500);
  snap("chat");

  await prompt("/dump", 900);
  await keys("iGates, sources, drains.");
  key("Escape");
  await wait(300);
  alt("Enter");
  await wait(500);
  snap("dump-predict");
  key("3");
  await wait(2000);
  snap("dump-checked");

  await prompt("/drill goals I can explain how a transistor switches", 2500);
  snap("goal-proposed");
  key("Enter");
  await wait(700);
  snap("goal-saved");

  // Card: start from the topic, draft the Back, send, resend.
  await prompt("/card", 1500);
  await prompt("/card back", 2000);
  snap("card-back");
  alt("5");
  await wait(300);
  alt("Enter");
  await wait(2000);
  snap("card-sent");
  alt("Enter");
  await wait(2000);
  snap("card-resent");
  await prompt("/anki", 1500);
  snap("anki");

  alt("7");
  await wait(900);
  snap("today");

  // Coded drill: the concept plus a small program written and run by the learner.
  alt("q");
  await wait(300);
  await prompt("/drill-code", 1800);
  snap("code-asked");
  await keys("iThe gate decides. fn main() { println!(\"on\"); } It compiled and printed on. Felt a bit shaky.");
  key("Escape");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("3");
  await wait(1800);
  snap("code-feedback");
  key("Enter");
  await wait(600);
  await prompt("/skip", 500);
  await prompt("/drill-code", 1800);
  snap("code-again");
  await prompt("/skip", 500);
});
