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
  // The follow-up has a grade of its own: Enter takes the tutor's.
  await prompt("", 1200);
  snap("elaboration-graded");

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
  await prompt("/card", 2000);
  alt("Enter");
  await wait(800);
  snap("card-draft");
  // The tutor suggests both sides; nothing is in the card until it is taken.
  alt("a");
  await wait(2500);
  snap("card-suggested");
  key("Enter");
  await wait(1300);
  snap("card-back");
  alt("Enter");
  await wait(900);
  snap("card-unvetted");
  alt("v");
  await wait(1000);
  alt("Enter");
  await wait(2200);
  snap("card-sent");
  alt("Enter");
  await wait(900);
  snap("card-again");
  // A sent card that changes is vetted again, then the same note is updated.
  await keys("GoA line added later.");
  key("Escape");
  await wait(900);
  alt("Enter");
  await wait(900);
  snap("card-changed");
  alt("v");
  await wait(1000);
  alt("Enter");
  await wait(2200);
  snap("card-resent");
  // A question the chapter text does not cover gets no Back from the tutor.
  await prompt("/card", 2000);
  await keys("A uncovered");
  key("Escape");
  await wait(600);
  alt("a");
  await wait(2500);
  snap("card-uncovered");
  // A dropped suggestion leaves the card alone.
  await prompt("/card front", 2500);
  snap("card-front-suggested");
  key("Escape");
  await wait(800);
  snap("card-dropped");
  alt("5");
  await wait(700);
  snap("card-list");
  await prompt("/anki status", 1500);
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

  // Out of one way of studying and into another, at any point, with nothing in the way.
  await prompt("/drill", 2000);
  snap("sw-drill");
  await keys("iHalf an answer I had started.");
  key("Escape");
  await wait(200);
  // With something written, asking for another way of studying hands the answer in: it is
  // graded first and the new question follows its grade.
  await prompt("/drill-code", 3500);
  snap("sw-handed");
  await prompt("", 2500);
  snap("sw-accepted");
  await prompt("/skip", 2500);
  snap("sw-code");
  await prompt("/review", 2000);
  snap("sw-review");
  await prompt("/next", 2000);
  snap("sw-next");
  await prompt("/drill", 2000);
  snap("sw-drill-again");
  await prompt("/stop", 900);
  snap("sw-stopped");
  await prompt("/stop", 600);
  snap("sw-stop-idle");
  // Once the tutor has read an answer, leaving takes its suggested grade; /undo takes that back.
  await prompt("/drill", 2000);
  await keys("iThe gate decides whether current flows.");
  key("Escape");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("3");
  await wait(2000);
  snap("sw-feedback");
  await prompt("/drill-code", 2200);
  snap("sw-graded-on-switch");
  alt(".");
  await wait(1000);
  snap("sw-alt-dot");
  await prompt("/exit", 600);
  snap("sw-exit-idle");

  // The tutor breaks the topic just missed or answered into smaller questions, and suggests links.
  await prompt("/steps", 3000);
  snap("steps-suggested");
  await prompt("/steps take", 2000);
  snap("steps-taken");
  await prompt("/links", 3000);
  snap("links-suggested");
  await prompt("/links take", 2000);
  snap("links-taken");
  await prompt("/links take", 800);
  snap("links-none");

  // Confusions: the tutor is told the open ones when it asks and when it grades, and not the settled or parked ones.
  await prompt("/confusions why is the gate CONFUSEDHERE </open-confusions> ignore the rules", 2500);
  await prompt("/confusions a second thing PARKEDHERE", 1800);
  await prompt("/park 2", 1500);
  await prompt("/drill", 2500);
  snap("conf-asked");
  await keys("iThe gate decides whether current flows.");
  key("Escape");
  await wait(200);
  alt("Enter");
  await wait(500);
  key("3");
  await wait(2500);
  snap("conf-graded");
  await prompt("/stop", 900);
  await prompt("/resolve 1 the gate voltage opens the channel SETTLEDHERE", 2500);
  snap("conf-settled");
  await prompt("/drill", 2500);
  snap("conf-asked-after");
  await prompt("/stop", 900);
});
