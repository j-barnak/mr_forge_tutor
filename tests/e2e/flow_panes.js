// Every ordered pair of pane actions, from the same starting point.
// After each: the panes on screen are the ones that state calls for, one pane
// has the keyboard and is visible, and typing reaches it.
// run.sh splits the pairs over several windows (FORGE_SHARD = [which, of how many]).
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt }) => {
  const [shard, shards] = window.FORGE_SHARD || [0, 1];
  const only = window.FORGE_ONLY || null;
  const ctrl = (k) => key(k, { ctrlKey: true });
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const TITLE = `Pane Work ${shard}`;
  const A = {
    study: async () => { await prompt("/study", 500); },
    edit: async () => { await prompt(`/mastery ${TITLE}`, 700); },
    text: async () => { await prompt("/text", 700); },
    read_text: async () => { await prompt("/excerpt", 600); },
    vim_settings: async () => { await prompt("/vimrc", 900); },
    goals: async () => { await prompt("/goals", 500); },
    today: async () => { await prompt("/today", 500); },
    anki: async () => { await prompt("/anki", 700); },
    home_cmd: async () => { await prompt("/home", 500); },
    chapters_cmd: async () => { await prompt("/chapters", 500); },
    todo_cmd: async () => { await prompt("/todo", 800); },
    confusions_cmd: async () => { await prompt("/confusions", 900); },
    confusions_add: async () => { await prompt("/confusions what is this pane pair for", 1100); },
    alt_8: async () => { alt("8"); await wait(900); },
    alt_9: async () => { alt("9"); await wait(800); },
    next_cmd: async () => { await prompt("/next", 900); },
    drill_cmd: async () => { await prompt("/drill", 900); },
    stop_cmd: async () => { await prompt("/stop", 700); },
    here_cmd: async () => { await prompt("/here", 500); },
    alt_dot: async () => { alt("."); await wait(700); },
    alt_what: async () => { alt("?"); await wait(500); },
    zoom_cmd: async () => { await prompt("/focus", 500); },
    alt_1: async () => { alt("1"); await wait(500); },
    alt_2: async () => { alt("2"); await wait(500); },
    alt_3: async () => { alt("3"); await wait(400); },
    alt_4: async () => { alt("4"); await wait(600); },
    alt_5: async () => { alt("5"); await wait(700); },
    alt_6: async () => { alt("6"); await wait(500); },
    alt_7: async () => { alt("7"); await wait(500); },
    alt_0: async () => { alt("0"); await wait(500); },
    alt_m: async () => { alt("m"); await wait(700); },
    alt_h: async () => { alt("h"); await wait(500); },
    alt_l: async () => { alt("l"); await wait(500); },
    alt_j: async () => { alt("j"); await wait(400); },
    alt_k: async () => { alt("k"); await wait(400); },
    alt_o: async () => { alt("o"); await wait(400); },
    alt_q: async () => { alt("q"); await wait(400); },
    alt_z: async () => { alt("z"); await wait(400); },
    alt_b: async () => { alt("b"); await wait(900); },
    palette: async () => { alt("p"); await wait(400); },
    escape: async () => { key("Escape"); await wait(300); },
    ctrl_h: async () => { ctrl("h"); await wait(400); },
    ctrl_j: async () => { ctrl("j"); await wait(400); },
    ctrl_k: async () => { ctrl("k"); await wait(400); },
    ctrl_l: async () => { ctrl("l"); await wait(400); },
    colon_q: async () => { if ((document.activeElement || {}).classList && document.activeElement.classList.contains("nv")) { await esc(); await keys(":q"); key("Enter"); await wait(600); } },
  };
  const names = Object.keys(A);
  // The same place to start from each time: studying, nothing at the side, nothing zoomed, the prompt.
  const reset = async () => {
    for (let i = 0; i < 3 && $(".palette"); i++) { key("Escape"); await wait(200); }
    if ($(".app.zoom")) { alt("z"); await wait(250); }
    await prompt("/stop", 300);
    await prompt(`/open pane-work-${shard}`, 500);
    await prompt("/study", 400);
    alt("q"); await wait(250);
    alt("3"); await wait(250);
  };
  const EDITORS = { "ed-mastery": "topics", "ed-answer": "answer", "ed-excerpt": "text", "ed-todo": "todo", "ed-confusions": "confusions" };

  await wait(600);
  await prompt(`/mastery Pane Other ${shard}`, 2200);
  await keys("What is the other pane chapter for?");
  await esc();
  await keys(":let @+ = 'Pane words.'"); key("Enter"); await wait(200);
  await prompt("/paste", 900);
  await prompt("/done", 800);
  await prompt(`/mastery ${TITLE}`, 2200);
  await keys("What is the pane chapter for?");
  await esc();
  await prompt("/paste", 900);
  await prompt("/done", 800);
  await shot("p-start");

  let n = 0, i = -1;
  for (const a of names) for (const b of names) {
    i++;
    if (i % shards !== shard) continue;
    if (only && !only.some((w) => `${a}>${b}`.includes(w))) continue;
    n++;
    await reset();
    const tag = { n: i, a, b };
    await A[a]();
    await shot(`p${i}-a`, { pair: tag });
    await A[b]();
    await shot(`p${i}-b`, { pair: tag });
    // Typing reaches the pane that has the keyboard.
    const id = (document.activeElement || {}).id;
    if (EDITORS[id] && !$(".palette")) {
      const mk = `pm${i}q`;
      await esc();
      await keys("o" + mk);
      await esc();
      await wait(200);
      await shot(`p${i}-typed`, { pair: tag, typed: { editor: EDITORS[id], marker: mk } });
    }
  }
  await reset();
  await shot("p-end", { pairs: n });
});
