// The app started again on what the first run left.
window.forgeFlow(async ({ wait, shot, prompt }) => {
  await wait(800);
  await shot("r-start");
  await prompt("/open second", 1800);
  await shot("r-open");
  await prompt("/mastery", 1200);
  await shot("r-topics");
  await prompt("/today", 800);
  await shot("r-today");
  await prompt("/verify", 1800);
  await shot("r-verify");
  await shot("r-end");
});
