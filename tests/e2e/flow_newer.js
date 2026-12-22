// History from a later version of the app is on disk, beside one record that is
// really damaged. This copy says which is which, leaves books and sections alone,
// and everything else works.
window.forgeFlow(async ({ wait, shot, key, alt, keys, prompt, name, homeRows }) => {
  const home = async () => { alt("0"); for (let i = 0; i < 60 && (document.activeElement || {}).id !== "side-home"; i++) await wait(25); await wait(300); };
  await wait(2500);
  await shot("n-start");
  await prompt("/verify", 2500);
  await shot("n-verify");

  // Books, sections and moves are held, by key and by command.
  await home();
  await shot("n-home");
  key("B");
  const asked = await name("Held Book");
  await shot("n-book-key", { asked });
  await prompt("/book Held Book Two", 900);
  await shot("n-book-command");
  await prompt("/section Held Book::Part", 900);
  await shot("n-section-command");
  await prompt("/move Somewhere", 900);
  await shot("n-move-command");
  await home();
  key("j");
  await wait(150);
  key("J");
  await wait(600);
  await shot("n-nudge-key");
  key("u");
  await wait(600);
  await shot("n-undo-key");

  // Studying, writing and saving go on as usual.
  await prompt("/new Newer Chapter", 2500);
  await keys("iWhat still works?");
  key("Escape");
  await keys(":w");
  key("Enter");
  await wait(900);
  await shot("n-new-chapter");
  await prompt("/study", 900);
  await prompt("/drill all", 1500);
  await shot("n-drill");
  await prompt("/skip", 600);
  await prompt("/remote " + window.FORGE_E2E_REMOTE, 6000);
  await prompt("/sync", 5000);
  await shot("n-end");
});
