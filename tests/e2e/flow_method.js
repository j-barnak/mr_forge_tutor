// The study method in the app: topics that name what they come after are
// locked until that is recalled, look-alikes are not begun on one day, and a
// topic that asks too much is pointed out.
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt }) => {
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 600) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  const chapter = async (title, topics, text) => {
    await prompt("/new " + title, 2500);
    await esc();
    await keys("GA" + topics[0]);
    for (const t of topics.slice(1)) { await esc(); await keys("o" + t); }
    await esc();
    await ex("w");
    await prompt("/text", 1500);
    await esc();
    await keys("Go" + text);
    await esc();
    await ex("w", 700);
    await prompt("/done", 1500);
  };
  // One question: asked, answered, graded Good by its key. Returns what was asked.
  const drill = async (scope, step) => {
    await prompt("/drill " + scope, 1500);
    const asked = $(".qcard") ? $(".qcard").innerText.replace(/\s+/g, " ").trim() : "";
    if (asked) {
      await esc();
      await keys("ccMy answer.");
      await esc();
      alt("Enter");
      await wait(900);
      key("3"); // how sure
      await wait(600);
      key("3"); // Good
      await wait(800);
    }
    await shot(step, { asked });
    return asked;
  };
  await wait(800);

  // A chapter whose one topic comes after a topic of a chapter not yet studied.
  await chapter("Method Top", ["Why does a TLB make translation fast? #after::page-table"], "A TLB caches translations.");
  await shot("me-top-done");
  await chapter("Method Base", [
    "What does a page table map? #name::page-table",
    "Paging or segmentation: which uses fixed sizes? #like::split",
    "Paging or segmentation: which can fragment externally? #like::split",
    "What is a frame? And what is a page?",
    "What does the offset select? #after::nowhere-named",
  ], "A page table maps virtual pages to physical frames.");
  await shot("me-base-done");

  // The top chapter alone has nothing that may be asked yet, and says why.
  await prompt("/drill method-top", 1500);
  await shot("me-top-locked");
  // Across everything: ten questions. The locked topic must wait for its base.
  for (let i = 0; i < 10; i++) await drill("all", "me-all-" + i);
  // By now the base was recalled, so the top chapter can be asked on its own.
  await drill("method-top", "me-top-open");
  await prompt("/today", 900);
  await shot("me-today");
  await prompt("/verify", 1800);
  await shot("me-verify");
  await shot("me-end");
});
