// A save that does not land: the file on disk is cut short behind the editor's
// back each time the editor writes it. The app must notice (it reads every save
// back) and put the text on disk itself; nothing typed may be lost.
window.forgeFlow(async ({ wait, shot, key, alt, keys, prompt }) => {
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 700) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  await wait(800);
  await prompt("/new Readback Chapter", 2500);
  await esc();
  await keys("GAFirst topic, saved the ordinary way?");
  await esc();
  await ex("w");
  await shot("rb-plain");
  // From here on, whatever the editor writes is cut to one word straight afterwards.
  await ex("autocmd BufWritePost <buffer> call writefile(['cut'], expand('%:p'))", 300);
  await keys("oSecond topic, typed before a save by hand?");
  await esc();
  await ex("w", 1500);
  await shot("rb-by-hand");
  await keys("oThird topic, typed before leaving the pane?");
  await esc();
  // Leaving the pane for the prompt saves what was typed.
  await prompt("/verify", 1800);
  await shot("rb-on-leaving");
  alt("1");
  for (let i = 0; i < 80 && (document.activeElement || {}).id !== "ed-mastery"; i++) await wait(25);
  await esc();
  await keys("oFourth topic, typed before switching chapter?");
  await esc();
  await shot("rb-fourth-typed");
  await prompt("/new Readback Other", 2500);
  await shot("rb-on-switch");
  await prompt("/verify", 1800);
  await shot("rb-verify");
  await shot("rb-end");
});
