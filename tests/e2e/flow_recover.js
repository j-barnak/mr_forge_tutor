// After a crash, with damaged files and unsaved text waiting.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt }) => {
  await wait(4500);
  snap("a3-start");
  alt("1");
  await wait(300);
  await keys(":w");
  key("Enter");
  await wait(900);
  await prompt("/drill", 1500);
  snap("a3-drill");
  await prompt("/skip");
  await prompt("/sync", 4000);
  snap("a3-synced");
});
