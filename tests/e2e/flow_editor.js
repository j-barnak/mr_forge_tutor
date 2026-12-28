// Every state an editor can be left in, against every thing the app can be asked to do next.
// Each case types a marker, puts the editor in a state, runs one operation, then types again:
// what was typed must be in the right chapter and nowhere else, and the pane must be whole.
// run.sh splits the cases over several windows (FORGE_SHARD = [which, of how many]).
window.forgeFlow(async ({ wait, $, snap, shot, key, alt, keys, prompt, pick, name }) => {
  const [shard, shards] = window.FORGE_SHARD || [0, 1];
  const only = window.FORGE_ONLY || null;
  const ctrl = (k) => key(k, { ctrlKey: true });
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 300) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  const WORK = `Zeta Work ${shard}`, OTHER = `Zeta Other ${shard}`, BOOK = `Zeta Book ${shard}`;
  let misses = [];
  // The element that should have the keyboard by now. A miss is recorded, then put right so the case can go on.
  const into = async (id, what) => {
    for (let i = 0; i < 80 && (document.activeElement || {}).id !== id; i++) await wait(25);
    if ((document.activeElement || {}).id !== id) {
      misses.push(`${what}: keyboard was in "${(document.activeElement || {}).id}", not "${id}"`);
      const el = $("#" + id);
      if (el) el.focus();
      await wait(150);
    }
  };

  // States, entered from normal mode in the editor that has the keyboard.
  const STATES = {
    normal: async () => {},
    insert: null,
    insert_ctrl_o: async () => { await keys("A"); ctrl("o"); },
    insert_complete: async () => { await keys("A"); ctrl("n"); },
    insert_register: async () => { await keys("A"); ctrl("r"); },
    replace: async () => { await keys("R"); },
    visual: async () => { await keys("V"); },
    visual_block: async () => { ctrl("v"); },
    pending_operator: async () => { await keys("d"); },
    pending_register: async () => { await keys('"a'); },
    pending_g: async () => { await keys("g"); },
    count: async () => { await keys("3"); },
    cmdline: async () => { await keys(":abc"); },
    search: async () => { await keys("/abc"); },
    cmdwin: async () => { await keys("q:"); },
    searchwin: async () => { await keys("q/"); },
    cmdline_ctrl_f: async () => { await keys(":"); ctrl("f"); },
    help: async () => { await ex("exe 'help'"); },
    keyword_help: async () => { await keys("K"); },
    split: async () => { await ex("split"); },
    vsplit: async () => { await ex("vsplit"); },
    new_window: async () => { await ex("exe 'new'"); },
    tab: async () => { await ex("tabnew"); },
    terminal: async () => { await ex("terminal"); },
    terminal_typing: async () => { await ex("terminal"); await keys("i"); },
    empty_buffer: async () => { await ex("enew"); },
    other_file: async () => { await ex("e stray-file.md"); },
    other_file_typed: async () => { await ex("e stray-file.md"); await keys("A stray words"); },
    buffer_deleted: async () => { await ex("bd"); },
    buffer_wiped: async () => { await ex("bw!"); },
    saved_as: async () => { await ex("saveas! stray-copy.md"); },
    renamed: async () => { await ex("file stray-name.md"); },
    read_only: async () => { await ex("set readonly"); },
    not_modifiable: async () => { await ex("set nomodifiable"); },
    no_file_type: async () => { await ex("set buftype=nofile"); },
    recording: async () => { await keys("qa"); },
    press_enter: async () => { await ex('echo "one\\ntwo\\nthree\\nfour"'); },
    quit_all: async () => { await ex("qa!", 900); },
  };

  // Operations. Those typed into the editor leave what was half done first, as a person would.
  const OPS = {
    new_by_command: async (i) => { await prompt(`/new Zn ${shard} ${i}`, 1500); },
    new_from_home: async (i) => { alt("0"); await wait(600); key("n"); await name(`Zh ${shard} ${i}`, 1500); },
    open_by_command: async () => { await prompt(`/open zeta-other-${shard}`, 1000); },
    open_from_home: async () => { alt("0"); await wait(600); await pick(OTHER); key("Enter"); await wait(1000); },
    edit_from_home: async () => { alt("0"); await wait(600); await pick(OTHER); key("e"); await wait(1000); },
    home_and_back: async () => { alt("0"); await wait(600); key("Escape"); await wait(400); },
    text_half: async () => { await prompt("/text", 800); },
    excerpt: async () => { await prompt("/excerpt", 800); },
    leave_editing: async () => { await prompt("/mastery", 800); },
    study: async () => { await prompt("/study", 700); },
    drill: async () => { await prompt("/drill all", 1200); await prompt("/skip", 600); },
    done: async () => { await prompt("/done", 900); },
    wip: async () => { await prompt("/wip", 800); },
    finish_key: async () => { alt("f"); await wait(900); },
    rename: async (i) => { await prompt(`/rename Zeta Work ${shard} v${i}`, 1000); },
    move: async () => { await prompt(`/move ${BOOK}`, 1000); },
    tag: async (i) => { await prompt(`/tag Zeta::Tag${i % 3}`, 900); },
    delete_restore: async () => { await prompt("/delete", 1200); await prompt("/removed 1", 1200); await prompt(`/open zeta-work-${shard}`, 900); },
    // From the list, on the row the open chapter is shown on first.
    delete_from_home: async () => { alt("0"); await wait(600); for (let k = 0; k < 40; k++) { key("k"); await wait(10); } key("d"); await wait(500); key("y"); await wait(1000); await prompt("/removed 1", 1200); await prompt(`/open zeta-work-${shard}`, 900); },
    rename_from_home: async (i) => { alt("0"); await wait(600); for (let k = 0; k < 40; k++) { key("k"); await wait(10); } key("r"); await name(`Zeta Work ${shard} h${i}`, 1000); },
    move_from_home: async () => { alt("0"); await wait(600); for (let k = 0; k < 40; k++) { key("k"); await wait(10); } key("m"); await wait(300); await pick(BOOK); key("Enter"); await wait(900); },
    book: async (i) => { await prompt(`/book Zb ${shard} ${i}`, 800); },
    section: async (i) => { await prompt(`/section ${BOOK}::Zs ${i}`, 800); },
    paste: async () => { await prompt("/paste add", 1000); },
    // The newest kept version is brought back: /wip keeps one first, so it is the text as it stands.
    history: async () => { await prompt("/wip", 800); await prompt("/history", 700); await prompt("/history 1", 1000); },
    sync: async () => { await prompt("/sync", 1500); },
    verify: async () => { await prompt("/verify", 1500); },
    continue_: async () => { await prompt("/continue", 1000); await prompt("/skip", 500); },
    goals: async () => { await prompt("/goals", 700); },
    today: async () => { await prompt("/today", 700); },
    anki: async () => { await prompt("/anki", 800); },
    vim_settings: async () => { await prompt("/vimrc", 1000); },
    card: async () => { await prompt("/card", 1000); },
    zoom: async () => { await prompt("/focus", 600); },
    palette: async () => { alt("p"); await wait(500); key("Escape"); await wait(300); },
    colon_q: async () => { await esc(); await ex("q", 700); },
    colon_wq: async () => { await esc(); await ex("wq", 700); },
    zz: async () => { await esc(); await keys("ZZ"); await wait(700); },
    // Every other way a pane might be closed by habit: none may leave the app in a state that needs a restart.
    colon_q_bang: async () => { await esc(); await ex("q!", 700); },
    colon_qa: async () => { await esc(); await ex("qa", 700); },
    colon_wqa: async () => { await esc(); await ex("wqa", 700); },
    colon_xa: async () => { await esc(); await ex("xa", 700); },
    colon_x: async () => { await esc(); await ex("x", 700); },
    colon_close: async () => { await esc(); await ex("close", 700); },
    colon_only: async () => { await esc(); await ex("only", 700); },
    colon_hide: async () => { await esc(); await ex("hide", 700); },
    colon_cq: async () => { await esc(); await ex("cq", 1200); },
    zq: async () => { await esc(); await keys("ZQ"); await wait(700); },
    ctrl_w_c: async () => { await esc(); ctrl("w"); await wait(60); await keys("c"); await wait(700); },
    ctrl_w_q: async () => { await esc(); ctrl("w"); await wait(60); await keys("q"); await wait(700); },
    ctrl_w_o: async () => { await esc(); ctrl("w"); await wait(60); await keys("o"); await wait(700); },
    colon_w: async () => { await esc(); await ex("w", 600); },
    pane_down: async () => { await esc(); ctrl("j"); await wait(400); },
    pane_up: async () => { await esc(); ctrl("k"); await wait(400); },
    pane_left: async () => { await esc(); ctrl("h"); await wait(400); },
    pane_right: async () => { await esc(); ctrl("l"); await wait(400); },
  };
  // In the chapter text and on the answer sheet a shorter list is enough: the editor is the same one.
  const TEXT_OPS = ["open_by_command", "new_by_command", "open_from_home", "leave_editing", "study", "done", "paste", "history", "colon_q", "colon_wq", "colon_q_bang", "colon_qa", "colon_cq", "zq", "ctrl_w_c", "pane_down"];
  const ANSWER_OPS = ["drill", "submit", "open_by_command", "text_half", "home_and_back", "colon_q", "colon_wq", "colon_q_bang", "colon_qa", "colon_cq", "zz", "ctrl_w_q"];
  OPS.submit = async () => { await esc(); alt("Enter"); await wait(700); key("3"); await wait(500); key("3"); await wait(700); };

  const cases = [];
  for (const s of Object.keys(STATES)) for (const o of Object.keys(OPS)) if (o !== "submit") cases.push(["topics", s, o]);
  for (const s of Object.keys(STATES)) for (const o of TEXT_OPS) cases.push(["text", s, o]);
  for (const s of Object.keys(STATES)) for (const o of ANSWER_OPS) cases.push(["answer", s, o]);

  // What the cases need: a chapter to work in, another to go to, a book to move into, something on the clipboard.
  await wait(600);
  await prompt(`/book ${BOOK}`, 800);
  await prompt(`/mastery ${OTHER}`, 2200);
  await into("ed-mastery", "start");
  await keys("What is the other chapter for?");
  await esc();
  await ex("let @+ = 'Words on the clipboard.'");
  await prompt("/paste", 1000);
  await prompt("/done", 900);
  await prompt(`/mastery ${WORK}`, 2200);
  await into("ed-mastery", "start");
  await keys("What is the work chapter for?");
  await esc();
  await prompt("/paste", 1000);
  await shot("e-start");

  let n = 0;
  for (let i = 0; i < cases.length; i++) {
    const [area, state, op] = cases[i];
    if (i % shards !== shard) continue;
    if (only && !only.some((w) => `${area}/${state}/${op}`.includes(w))) continue;
    n++;
    misses = [];
    const mk = `mk${i}q`;
    // Into the editor of this case, on a fresh line, typing.
    await prompt(`/mastery ${WORK}`, 700);
    let editor = "ed-mastery";
    if (area === "topics") {
      await into(editor, "topics");
      await esc();
      await keys("o" + mk);
    } else if (area === "text") {
      await prompt("/text", 700);
      editor = "ed-excerpt";
      await into(editor, "text");
      await esc();
      await keys("o" + mk);
    } else {
      await prompt("/study", 500);
      await prompt("/skip", 400);
      await prompt("/drill all", 1200);
      editor = "ed-answer";
      await into(editor, "answer");
      await esc();
      await keys("o" + mk);
    }
    if (state !== "insert") {
      await esc();
      await STATES[state]();
    }
    await wait(350);
    const tag = { n: i, area, state, op, marker: mk };
    await shot(`e${i}-state`, { case: tag, misses: misses.slice() });
    misses = [];
    await OPS[op](i);
    await shot(`e${i}-after`, { case: tag });
    // Typing afterwards: the chapter text, then the topics, of whichever chapter is open now.
    await prompt("/text", 800);
    await into("ed-excerpt", "text after");
    await esc();
    await keys(`opt${i}q`);
    await esc();
    await wait(150);
    await prompt("/mastery", 800);
    await into("ed-mastery", "topics after");
    await esc();
    await keys(`opk${i}q`);
    await esc();
    await wait(300);
    await shot(`e${i}-post`, { case: tag, misses: misses.slice() });
  }
  // Everything typed is on disk before the window goes.
  await prompt("/wip", 900);
  await prompt("/verify", 2500);
  await shot("e-end", { cases: n });
});
