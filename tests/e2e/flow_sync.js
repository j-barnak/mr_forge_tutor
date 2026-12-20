// The first computer starts again: the other one changed the same line meanwhile.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt }) => {
  await wait(5000);
  snap("a2-start");
  key("Escape");
  await prompt("/open e2e-chapter", 1800);
  snap("a2-open");
  await prompt("/history");
  snap("a2-history");
  await prompt("/sync", 4000);
  snap("a2-synced");
  // Typing when the app is killed outright: no Escape, no :w.
  alt("1");
  await wait(300);
  key("Escape");
  key("G");
  key("o");
  await keys("Typed just before the crash?");
  await wait(2500);
  window.forgeReport({ step: "kill-now" });
  await wait(60000);
});
