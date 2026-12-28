// The app started again on what the first run left.
window.forgeFlow(async ({ wait, shot, prompt }) => {
  const said = (words) => [...document.querySelectorAll("#log .entry")].some((e) => e.textContent.includes(words));
  await wait(800);
  await shot("r-start");
  await prompt("/open second", 1800);
  await shot("r-open");
  await prompt("/mastery", 1200);
  await shot("r-topics");
  await prompt("/today", 800);
  await shot("r-today");
  await prompt("/verify", 800);
  for (let i = 0; i < 150 && !said("Everything is intact"); i++) await wait(100);
  await shot("r-verify");
  await shot("r-end");
});
