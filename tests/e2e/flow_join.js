// A second computer: a fresh install that joins existing progress from inside the app.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt }) => {
  snap("fresh");
  await prompt("/remote " + window.FORGE_E2E_REMOTE, 5000);
  snap("joined");
  await prompt("/drill", 1500);
  snap("drill");
  await prompt("/skip");
  await prompt("/today", 900);
  snap("today");
  // Change a line of a chapter here and send it to the other computer.
  await prompt("/open e2e-chapter", 1800);
  alt("1");
  await wait(300);
  key("Escape");
  await keys("G0C- Edited on the second computer?");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(800);
  await prompt("/sync", 4000);
  snap("c-synced");
});
