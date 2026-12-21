// A later start of the same computer: the tree is as it was left, and a move cut short is finished.
window.forgeFlow(async ({ wait, snap, alt, prompt }) => {
  await wait(1500);
  alt("0");
  await wait(700);
  snap("t2-start");
  await prompt("/drill Test Book", 1500);
  snap("t2-quiz");
});
