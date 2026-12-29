// A seeded random walk over everything: panes, editors left in odd states, typing,
// chapters, sections and books made, moved, renamed, deleted and brought back, study.
// After every step a snapshot goes on record; check_deep.py holds each one to the
// same rules. The seed and the steps are in the report, so a failure replays exactly:
//   FLOW_HEAD='window.FORGE_SEED=7; window.FORGE_STEPS=300;' PROBE=tests/e2e/flow_fuzz.js tests/e2e/run.sh
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt, mouse, pick, name, drag, homeRows }) => {
  const seed = window.FORGE_SEED || 1, steps = window.FORGE_STEPS || 300;
  let s = seed >>> 0;
  const rnd = () => { s = (s + 0x6D2B79F5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(rnd() * n);
  const one = (list) => list[int(list.length)];
  const ctrl = (k) => key(k, { ctrlKey: true });
  const esc = async () => { key("Escape"); await wait(60); key("Escape"); await wait(120); };
  const ex = async (cmd, pause = 300) => { await keys(":" + cmd); key("Enter"); await wait(pause); };
  const EDITORS = { "ed-mastery": "topics", "ed-answer": "answer", "ed-excerpt": "text", "ed-todo": "todo", "ed-confusions": "confusions" };
  const inEditor = () => EDITORS[(document.activeElement || {}).id];
  const closePalette = async () => { for (let i = 0; i < 3 && $(".palette"); i++) { key("Escape"); await wait(200); } };
  const say = async (text, pause = 700) => { await closePalette(); await prompt(text, pause); };
  // To the list of chapters. False if the keyboard did not arrive there: then no keys are sent, and the miss is on record.
  const home = async () => {
    await closePalette();
    // The list beside the work (Alt+0, /chapters) or the full Home page (/home): the same rules hold on both.
    const way = int(3);
    if (way === 0) alt("0"); else await prompt(way === 1 ? "/home" : "/chapters", 300);
    for (let i = 0; i < 60 && (document.activeElement || {}).id !== "side-home"; i++) await wait(25);
    await wait(200);
    return (document.activeElement || {}).id === "side-home";
  };
  // What is on record when the list did not take the keyboard: enough to see why.
  const MISS = () => ({
    homeMiss: (document.activeElement || {}).id || (document.activeElement || {}).tagName,
    lists: [...document.querySelectorAll("#side-home")].map((e) => [e.offsetParent !== null, getComputedStyle(e).visibility, e.tabIndex, e.closest(".pane") ? e.closest(".pane").className : "no pane"]),
    windowHasFocus: document.hasFocus(),
    trace: (window.forgeFocusTrace || []).slice(-14).map((t) => t.join(" ")),
    now: Math.round(performance.now()),
  });
  let made = 0;
  const fresh = (kind) => `F${seed} ${kind} ${++made}`;
  // Names the walk has made, to aim later steps at. Whether each still exists is the app's business.
  const chapters = [], shelves = [];
  const rowsOf = (kind) => homeRows().filter((r) => r.item && r.item.startsWith(kind) && !r.cls.includes("continue"));
  const select = async (row) => {
    const rows = homeRows();
    const to = rows.findIndex((r) => r.el === row.el), from = rows.findIndex((r) => r.sel);
    for (let i = 0; i < Math.abs(to - from); i++) { key(to > from ? "j" : "k"); await wait(40); }
    await wait(150);
  };
  const finishAsk = async (text) => { if (!(await name(text, 900))) { key("Escape"); await wait(200); } };

  const STATES = [
    async () => { await keys("A"); }, async () => { await keys("A"); ctrl("o"); }, async () => { await keys("R"); },
    async () => { await keys("V"); }, async () => { await keys("d"); }, async () => { await keys('"a'); },
    async () => { await keys(":abc"); }, async () => { await keys("/abc"); }, async () => { await keys("q:"); },
    async () => { await keys("q/"); }, async () => { await keys(":"); ctrl("f"); }, async () => { await ex("exe 'help'"); },
    async () => { await ex("split"); }, async () => { await ex("exe 'new'"); }, async () => { await ex("tabnew"); },
    async () => { await ex("terminal"); }, async () => { await ex("enew"); }, async () => { await ex("e stray-file.md"); },
    async () => { await ex("bd"); }, async () => { await ex("set readonly"); }, async () => { await ex("set buftype=nofile"); },
    async () => { await keys("qa"); }, async () => { await ex('echo "one\\ntwo\\nthree\\nfour"'); }, async () => { await ex("file stray-name.md"); },
  ];

  // [weight, name, what it does]. Each returns a note for the record, or nothing.
  const ACTIONS = [
    [6, "type", async (i) => {
      const where = inEditor();
      if (!where) return "no editor has the keyboard";
      const mk = `fz${seed}x${i}q`;
      await esc();
      await keys("o" + mk);
      await esc();
      await wait(200);
      return { typed: { editor: where, marker: mk } };
    }],
    [5, "editor state", async () => { if (!inEditor()) return "no editor has the keyboard"; await esc(); const n = int(STATES.length); await STATES[n](); await wait(250); return `state ${n}`; }],
    [3, "edit", async () => { const c = chapters.length ? one(chapters) : null; await say(c ? `/mastery ${c}` : "/mastery", 800); return c; }],
    [3, "text", async () => { await say("/text", 700); }],
    [2, "excerpt", async () => { await say("/excerpt", 600); }],
    [3, "study", async () => { await say("/study", 500); }],
    [2, "side pane", async () => { const c = one(["/goals", "/today", "/anki", "/vimrc", "/home", "/todo", "/chapters", "/confusions"]); await say(c, 800); return c; }],
    [8, "alt key", async () => { await closePalette(); const k = one(["1", "2", "3", "4", "5", "6", "7", "0", "m", "h", "l", "j", "k", "o", "q", "z", "b", "9", "8", ".", "?"]); alt(k); await wait(600); return k; }],
    [3, "ctrl key", async () => { const k = one(["h", "j", "k", "l"]); if (inEditor()) await esc(); ctrl(k); await wait(400); return k; }],
    [1, "palette", async () => { alt("p"); await wait(400); if (rnd() < 0.5) { key("Escape"); await wait(250); } }],
    [2, "escape", async () => { key("Escape"); await wait(250); }],
    [2, "colon q", async () => { if (!inEditor()) return "no editor has the keyboard"; await esc(); await ex(one(["q", "wq", "w"]), 600); }],
    [3, "ways out of a pane", async () => {
      if (!inEditor()) return "no editor has the keyboard";
      await esc();
      const w = one(["q!", "qa", "wqa", "xa", "x", "close", "only", "hide", "bd!", "ZQ", "ZZ", "^Wc", "^Wq", "^Wo", "qa!", "cq", "exit", "tabclose", "wa", "update"]);
      if (w === "ZQ" || w === "ZZ") await keys(w);
      else if (w.startsWith("^W")) { ctrl("w"); await wait(60); await keys(w[2]); }
      else await ex(w, 500);
      await wait(700);
      return w;
    }],
    [1, "undo by command", async () => { await say("/undo", 900); }],
    [1, "tutor asks without a tutor", async () => { const c = one(["/links", "/steps", "/links take", "/steps drop", "/fit", "/fit check"]); await say(c, 1200); return c; }],
    [1, "half-typed prompt", async () => {
      await closePalette();
      alt("3"); await wait(300);
      const el = $("#prompt");
      if (!el) return "no prompt";
      const text = one(["/cha", "/dri", "half a thought", "/open ", "/"]);
      Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value").set.call(el, text);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      await wait(200);
      if (rnd() < 0.5) { key("Tab"); await wait(200); }
      return text;
    }],
    [2, "click a chapter", async () => {
      if (!(await home())) return MISS();
      const rows = homeRows().filter((r) => r.cls.includes("leaf") || r.cls.includes("continue"));
      if (!rows.length) return "no chapter on screen";
      const row = one(rows), b = row.el.getBoundingClientRect();
      for (const kind of ["mousedown", "mouseup", "click"]) mouse(row.el, kind, b.left + 60, b.top + b.height / 2);
      await wait(1200);
      return { clicked: row.name, section: row.cls.includes("wip-sec") };
    }],
    [4, "new chapter", async () => { const t = fresh("Chapter"); chapters.push(t); await say(`/new ${t}`, 1500); return t; }],
    [2, "new chapter from home", async () => {
      if (!(await home())) return MISS();
      const t = fresh("Chapter"); chapters.push(t);
      const under = rowsOf("s:");
      if (under.length && rnd() < 0.6) { await select(one(under)); key("a"); } else key("n");
      await finishAsk(t);
      await wait(900);
      return t;
    }],
    [2, "new book", async () => { const t = fresh("Book"); shelves.push(t); if (rnd() < 0.5) await say(`/book ${t}`, 800); else { if (!(await home())) return MISS(); key("B"); await finishAsk(t); } return t; }],
    [2, "new section", async () => {
      if (!shelves.length) return "no book yet";
      const parent = one(shelves), t = fresh("Part"), path = `${parent}::${t}`;
      shelves.push(path);
      if (rnd() < 0.5) await say(`/section ${path}`, 800);
      else { if (!(await home())) return MISS(); const rows = rowsOf("s:").filter((r) => r.item === "s:" + parent); if (!rows.length) return "its book is not on screen"; await select(rows[0]); key("s"); await finishAsk(t); }
      return path;
    }],
    [3, "open", async () => {
      if (!(await home())) return MISS();
      const rows = rowsOf("c:");
      if (!rows.length) return "no chapter on screen";
      const row = one(rows);
      await select(row);
      key(one(["Enter", "e", "l"]));
      await wait(1000);
      return row.name;
    }],
    [2, "move by command", async () => { if (!shelves.length) return "no book yet"; const to = one(shelves); await say(`/move ${to}`, 900); return to; }],
    [2, "move from home", async () => {
      if (!(await home())) return MISS();
      const rows = rowsOf("c:").concat(rowsOf("s:"));
      if (rows.length < 2) return "nothing to move";
      const row = one(rows);
      await select(row);
      key("m"); await wait(300);
      const n = int(6); for (let i = 0; i < n; i++) { key(one(["j", "k"])); await wait(50); }
      key(rnd() < 0.85 ? "Enter" : "Escape"); await wait(800);
      return row.name;
    }],
    [2, "drag", async () => {
      if (!(await home())) return MISS();
      const rows = rowsOf("c:").concat(rowsOf("s:"));
      if (rows.length < 2) return "nothing to drag";
      const a = one(rows), b = one(rows);
      if (a === b) return "same row";
      await drag(a.name, b.name, one([0.15, 0.5, 0.85]));
      return `${a.name} onto ${b.name}`;
    }],
    [2, "reorder", async () => { if (!(await home())) return MISS(); const rows = rowsOf("c:").concat(rowsOf("s:")); if (!rows.length) return "nothing there"; await select(one(rows)); key(one(["j", "k"]), { altKey: true }); await wait(500); }],
    [2, "rename", async () => {
      if (!(await home())) return MISS();
      const rows = rowsOf("c:").concat(rowsOf("s:")).filter((r) => r.name.startsWith(`F${seed} `));
      if (!rows.length) return "nothing of ours to rename";
      const row = one(rows);
      await select(row);
      key("r");
      const t = row.name + " r";
      await finishAsk(t);
      return `${row.name} to ${t}`;
    }],
    [2, "rename by command", async () => { const t = fresh("Renamed"); await say(`/rename ${t}`, 900); return t; }],
    [2, "delete", async () => {
      if (rnd() < 0.5) { await say("/delete", 1000); if (rnd() < 0.4) await say("/undo", 1200); return "by command"; }
      if (!(await home())) return MISS();
      const rows = rowsOf("c:").concat(rowsOf("s:")).filter((r) => r.name.startsWith(`F${seed} `));
      if (!rows.length) return "nothing of ours to delete";
      const row = one(rows);
      await select(row);
      // Deleting asks nothing; u brings it back.
      key("d"); await wait(900);
      const back = rnd() < 0.4;
      if (back) { key("u"); await wait(900); }
      return `${row.name}${back ? ", then undone" : ""}`;
    }],
    [2, "restore", async () => { await say("/removed", 500); await say(`/removed ${1 + int(2)}`, 1000); }],
    [2, "undo", async () => { if (!(await home())) return MISS(); key("u"); await wait(700); }],
    [2, "right click", async () => {
      if (!(await home())) return MISS();
      const rows = rowsOf("c:").concat(rowsOf("s:"));
      if (!rows.length) return "nothing there";
      const row = one(rows), b = row.el.getBoundingClientRect();
      mouse(row.el, "contextmenu", b.left + 40, b.top + 8, { button: 2 });
      await wait(350);
      const items = [...document.querySelectorAll(".menu .item")];
      if (!items.length) return "no menu";
      const it = one(items), label = it.innerText.replace(/\s+/g, " ").trim();
      const r = it.getBoundingClientRect();
      for (const kind of ["mousedown", "mouseup", "click"]) mouse(it, kind, r.left + 5, r.top + 5);
      await wait(500);
      if ($("#home-ask")) await finishAsk(fresh("Menu"));
      if (label.startsWith("Delete") && rnd() < 0.4) { key("u"); await wait(900); }
      return `${row.name}: ${label}`;
    }],
    [3, "to-do list", async (i) => {
      const what = int(5);
      if (what === 0) { await say("/todo", 900); return "opened"; }
      if (what === 1) { const t = `F${seed} item ${i}`; await say(`/todo ${t}`, 1100); return { todoAdded: t }; }
      await closePalette(); alt("9"); await wait(900);
      if (inEditor() !== "todo") return "the list did not take the keyboard";
      await esc();
      if (what === 2) { await keys("gg"); key("Enter"); await wait(300); return "ticked the first"; }
      if (what === 3) { const t = `F${seed} typed ${i}`; await keys("Go" + t); await esc(); await ex("w", 900); return { todoAdded: t }; }
      await ex(one(["q", "wq", "x", "close"]), 800);
      return "closed";
    }],
    [5, "confusions", async (i) => {
      // Everything that can be done with a chapter's confusions, from the prompt and in the pane.
      const what = int(9), n = 1 + int(4);
      if (what === 0) { await say("/confusions", 900); return "opened"; }
      if (what === 1 || what === 2) { const t = `F${seed}conf${i}q`; await say(`/confusions ${t} why`, 1300); return { confAdded: t }; }
      if (what === 3) { await say(`/resolve ${n} because F${seed}why${i}`, 1300); return `resolve ${n}`; }
      if (what === 4) { await say(one([`/park ${n}`, `/reopen ${n}`, "/resolve", "/park", `/resolve ${n}`]), 1100); return "status"; }
      await closePalette(); alt("8"); await wait(1000);
      if (inEditor() !== "confusions") return "the pane did not take the keyboard (no chapter open, or a list has it)";
      await esc();
      if (what === 5) { const t = `F${seed}typed${i}q`; await keys("Go"); key("Escape"); await wait(80); await keys("0DA- " + t + " typed"); await esc(); await ex("w", 1100); return { confTyped: t }; }
      if (what === 6) { await keys(one(["gg", "G", "ggj"])); key("Enter"); await wait(250); await ex("w", 900); return "moved one on"; }
      if (what === 7) { await keys("Go  deeper F" + seed + "d" + i); await esc(); return "wrote deeper, not saved"; }
      await ex(one(["q", "wq", "x", "close", "q!", "w"]), 800);
      return "way out";
    }],
    [4, "tutor pane", async () => {
      // Every way of studying, of leaving it, and of asking where one is, in any order.
      const c = one(["/next", "/drill", "/drill-code", "/drill goals", "/review", "/drill all", "/stop", "/exit", "/here", "/skip", "/undo", "/continue", "alt .", "alt ?", "enter"]);
      await closePalette();
      if (c === "alt .") { alt("."); await wait(900); }
      else if (c === "alt ?") { alt("?"); await wait(700); }
      else if (c === "enter") { alt("3"); await wait(300); key("Enter"); await wait(1200); }
      else await say(c, 1300);
      return c;
    }],
    [3, "answer then ask", async (i) => {
      // An answer written on the sheet, saved or not, and then the next question asked for by any
      // route there is: it has to be handed in for its grade, whatever came before.
      await closePalette(); if (inEditor()) await esc();
      const open = () => $(".qcard") && ((document.querySelector(".bar") || {}).textContent || "").includes("submits");
      if (!open()) { await say(one(["/drill", "/drill all", "/next chapter", "/review"]), 1500); }
      if (!open()) return "no question to answer";
      const asked = $(".qcard").dataset.key || "";
      if (!asked) return "not a question";
      alt("2"); await wait(500);
      if (inEditor() !== "answer") return "the sheet did not take the keyboard";
      await esc();
      const mark = `F${seed}ans${i}q`;
      await keys("Go" + mark + " is my answer"); await esc();
      if (int(2)) await ex("w", 700);
      const by = one(["/next", "/drill", "/drill all", "/review", "/drill-code", "/next chapter", "/stop", "enter", "/drill goals g1"]);
      if (by === "enter") { alt("3"); await wait(300); await prompt("", 1500); } else await say(by, 1500);
      return { answered: mark, asked, by };
    }],
    [2, "grade", async () => {
      // Hand in whatever is written, then press a grade or take the suggestion.
      await closePalette(); if (inEditor()) await esc();
      alt("Enter"); await wait(1500);
      alt("3"); await wait(300);
      const k = one(["1", "2", "3", "4", "Enter", "none"]);
      if (k !== "none") { key(k); await wait(900); }
      return k;
    }],
    [3, "label", async () => {
      const l = `F${seed}L${int(4)}`, what = int(6);
      if (what === 0) { await say(`/tag +${l}`, 1100); return `+${l}`; }
      if (what === 1) { await say(`/tag -${l}`, 1100); return `-${l}`; }
      if (what === 2) { await say(`/drill ${l}`, 1300); return `drill ${l}`; }
      if (what === 3) { await say("/tags", 700); return "list"; }
      if (what === 4) { await say("/tag", 700); return "show"; }
      if (!(await home())) return MISS();
      const rows = rowsOf("c:");
      if (!rows.length) return "no chapter on screen";
      const row = one(rows);
      await select(row);
      key("t");
      await finishAsk(rnd() < 0.7 ? l : `-${l}`);
      return `${row.name}: ${l} from the list`;
    }],
    [3, "around the chapter list", async () => {
      if (!(await home())) return MISS();
      const n = 1 + int(8);
      for (let i = 0; i < n; i++) { key(one(["j", "k", "j", "k", "ArrowDown", "ArrowUp"])); await wait(50); }
      if (rnd() < 0.3) {
        key("/"); await wait(250);
        const el = $("#home-filter");
        if (el) {
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(el, one(["F", "chap", "zzz", ""]));
          el.dispatchEvent(new Event("input", { bubbles: true }));
          await wait(250);
          key(one(["Escape", "Enter"])); await wait(400);
        }
      }
      return `${n} moves`;
    }],
    [2, "quiz", async () => { if (!(await home())) return MISS(); const rows = rowsOf("s:").concat(rowsOf("c:")); if (!rows.length) return "nothing there"; await select(one(rows)); key(one(["q", "c"])); await wait(1200); }],
    [3, "ask", async () => { const c = one(["/drill all", "/next", "/review", "/continue", "/drill"]); await say(c, 1200); return c; }],
    [2, "answer", async () => { await closePalette(); if (inEditor()) await esc(); alt("Enter"); await wait(600); key(one(["1", "2", "3"])); await wait(400); key(one(["1", "2", "3"])); await wait(600); }],
    [1, "skip", async () => { await say("/skip", 500); }],
    [2, "status", async () => { const c = one(["/done", "/wip"]); await say(c, 900); return c; }],
    [1, "paste", async () => { await say("/paste add", 900); }],
    [1, "tag", async () => { await say(`/tag F${seed}::Tag${int(3)}`, 800); }],
    [1, "history", async () => { await say("/history", 600); }],
    [1, "verify", async () => { await say("/verify", 1800); }],
    [1, "sync", async () => { await say("/sync", 1500); }],
  ];
  const total = ACTIONS.reduce((n, a) => n + a[0], 0);
  const draw = () => { let x = rnd() * total; for (const a of ACTIONS) { x -= a[0]; if (x < 0) return a; } return ACTIONS[0]; };

  // Something to start from, and words on the clipboard for /paste.
  await wait(600);
  const first = fresh("Chapter"); chapters.push(first);
  await prompt(`/mastery ${first}`, 2200);
  await keys("What is the first chapter of the walk for?");
  await esc();
  await ex("let @+ = 'Words for the walk.'");
  await prompt("/paste", 900);
  await prompt("/done", 800);
  await shot("f-start", { seed, steps });

  for (let i = 0; i < steps; i++) {
    const [, label, act] = draw();
    let note;
    try { note = await act(i); } catch (e) { note = { threw: String(e && e.stack || e).slice(0, 300) }; }
    await shot(`f${i}`, { fuzz: { i, action: label, note: note === undefined ? null : note } });
  }
  // The end: everything saved, everything checked.
  await closePalette();
  if (inEditor()) await esc();
  await prompt("/study", 600);
  await prompt("/verify", 2500);
  await shot("f-end", { seed, steps });
});
