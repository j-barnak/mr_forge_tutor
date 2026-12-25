// Renderer for Neovim's ext_linegrid UI protocol. One instance per editor pane.
// Rust pipes `redraw` batches in; this file keeps the grid, draws dirty rows as
// DOM text runs, and sends keys, mouse, paste and resize back out.
(function () {
  if (window.ForgeNvim) return;

  const SPECIAL = {
    Enter: "CR", Escape: "Esc", Backspace: "BS", Tab: "Tab", Delete: "Del",
    Insert: "Insert", Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
    ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
    " ": "Space", "<": "lt", "\\": "Bslash", "|": "Bar",
  };
  for (let i = 1; i <= 12; i++) SPECIAL["F" + i] = "F" + i;
  const IGNORED = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock", "NumLock",
    "ScrollLock", "Dead", "Unidentified", "Process", "Compose", "AltGraph", "ContextMenu"]);

  // Translate a DOM keydown into Neovim key notation, or null to ignore it.
  function keyToNvim(e) {
    const k = e.key;
    if (IGNORED.has(k)) return null;
    const special = SPECIAL[k];
    const printable = !special && k.length >= 1 && [...k].length === 1;
    if (!special && !printable) return null;
    let mods = "";
    if (e.ctrlKey) mods += "C-";
    if (e.altKey) mods += "M-";
    if (e.metaKey) mods += "D-";
    // Shift is already folded into printable characters.
    if (e.shiftKey && special && k !== "<" && k !== "|") mods += "S-";
    if (special) {
      // Plain typed characters with a special name are still sent by name.
      return "<" + mods + special + ">";
    }
    return mods ? "<" + mods + k + ">" : k;
  }

  const rgb = (n) => "#" + (n & 0xffffff).toString(16).padStart(6, "0");

  function create(el, send, opts) {
    opts = opts || {};
    el.classList.add("nv");
    el.tabIndex = 0;
    el.innerHTML = "";
    const rowsEl = document.createElement("div");
    rowsEl.className = "nv-rows";
    const cursorEl = document.createElement("div");
    cursorEl.className = "nv-cursor";
    const probe = document.createElement("span");
    probe.className = "nv-probe";
    probe.textContent = "M".repeat(100);
    el.append(rowsEl, cursorEl, probe);

    let cols = 0, rows = 0;
    let grid = [];            // grid[row][col] = [text, hlId]
    let rowEls = [];
    let dirty = new Set();
    const hl = new Map();     // id -> attr object
    let def = { fg: 0xd0d0d0, bg: 0x101010, sp: 0xff0000 };
    let cursor = { row: 0, col: 0 };
    let modes = [], modeIdx = 0, busy = false;
    let cw = 8, ch = 18;

    function measure() {
      const r = probe.getBoundingClientRect();
      if (r.width > 0) cw = r.width / 100;
      const lh = parseFloat(getComputedStyle(el).lineHeight);
      ch = Math.max(1, Math.round(isNaN(lh) ? r.height : lh));
      el.style.setProperty("--nv-ch", ch + "px");
    }

    function blank() { return [" ", 0]; }

    function resizeGrid(w, h) {
      const old = grid;
      grid = [];
      for (let r = 0; r < h; r++) {
        const row = new Array(w);
        for (let c = 0; c < w; c++) row[c] = (old[r] && old[r][c]) || blank();
        grid.push(row);
      }
      cols = w; rows = h;
      rowsEl.innerHTML = "";
      rowEls = [];
      for (let r = 0; r < h; r++) {
        const d = document.createElement("div");
        d.className = "nv-row";
        rowsEl.appendChild(d);
        rowEls.push(d);
        dirty.add(r);
      }
    }

    function styleFor(id) {
      const a = hl.get(id) || {};
      let fg = a.foreground !== undefined ? a.foreground : def.fg;
      let bg = a.background !== undefined ? a.background : def.bg;
      if (a.reverse) { const t = fg; fg = bg; bg = t; }
      let s = "";
      if (fg !== def.fg) s += "color:" + rgb(fg) + ";";
      if (bg !== def.bg) s += "background:" + rgb(bg) + ";";
      if (a.bold) s += "font-weight:700;";
      if (a.italic) s += "font-style:italic;";
      const deco = [];
      if (a.underline || a.undercurl || a.underdouble || a.underdotted || a.underdashed) deco.push("underline");
      if (a.strikethrough) deco.push("line-through");
      if (deco.length) {
        s += "text-decoration:" + deco.join(" ") + ";";
        if (a.undercurl) s += "text-decoration-style:wavy;";
        else if (a.underdotted) s += "text-decoration-style:dotted;";
        else if (a.underdashed) s += "text-decoration-style:dashed;";
        else if (a.underdouble) s += "text-decoration-style:double;";
        const sp = a.special !== undefined ? a.special : def.sp;
        s += "text-decoration-color:" + rgb(sp) + ";";
      }
      return s;
    }

    function drawRow(r) {
      const row = grid[r], d = rowEls[r];
      if (!row || !d) return;
      const frag = document.createDocumentFragment();
      let c = 0;
      while (c < cols) {
        const id = row[c][1];
        // A wide character is followed by an empty cell; give it two cells.
        if (c + 1 < cols && row[c + 1][0] === "") {
          const s = document.createElement("span");
          s.style.cssText = styleFor(id) + "display:inline-block;width:" + (2 * cw) + "px;";
          s.textContent = row[c][0];
          frag.appendChild(s);
          c += 2;
          continue;
        }
        let text = "";
        while (c < cols && row[c][1] === id && !(c + 1 < cols && row[c + 1][0] === "")) {
          text += row[c][0];
          c++;
        }
        if (!text) { c++; continue; }
        const st = styleFor(id);
        if (st) {
          const s = document.createElement("span");
          s.style.cssText = st;
          s.textContent = text;
          frag.appendChild(s);
        } else {
          frag.appendChild(document.createTextNode(text));
        }
      }
      d.replaceChildren(frag);
    }

    function drawCursor() {
      const m = modes[modeIdx] || {};
      const shape = m.cursor_shape || "block";
      const pct = (m.cell_percentage || 100) / 100;
      const cell = (grid[cursor.row] && grid[cursor.row][cursor.col]) || blank();
      const wide = grid[cursor.row] && grid[cursor.row][cursor.col + 1] &&
        grid[cursor.row][cursor.col + 1][0] === "";
      let w = cw * (wide ? 2 : 1), h = ch, top = cursor.row * ch;
      cursorEl.textContent = "";
      if (shape === "vertical") w = Math.max(2, cw * pct);
      else if (shape === "horizontal") { h = Math.max(2, ch * pct); top += ch - h; }
      else cursorEl.textContent = cell[0];
      cursorEl.dataset.shape = shape;
      cursorEl.style.cssText = "left:" + (cursor.col * cw) + "px;top:" + top + "px;width:" + w +
        "px;height:" + h + "px;display:" + (busy ? "none" : "block") + ";";
    }

    function flush() {
      for (const r of dirty) drawRow(r);
      dirty.clear();
      drawCursor();
    }

    const H = {
      grid_resize(a) { resizeGrid(a[1], a[2]); },
      default_colors_set(a) {
        def = { fg: a[0] >= 0 ? a[0] : 0xd0d0d0, bg: a[1] >= 0 ? a[1] : 0x101010, sp: a[2] >= 0 ? a[2] : 0xff0000 };
        // The theme owns the pane colours unless the vimrc sets a colorscheme.
        if (opts.useNvimColors) {
          el.style.setProperty("--nv-fg", rgb(def.fg));
          el.style.setProperty("--nv-bg", rgb(def.bg));
        }
        for (let r = 0; r < rows; r++) dirty.add(r);
      },
      hl_attr_define(a) { hl.set(a[0], a[1] || {}); },
      grid_line(a) {
        const r = a[1];
        let c = a[2];
        const row = grid[r];
        if (!row) return;
        let id = 0;
        for (const cell of a[3]) {
          if (cell.length > 1) id = cell[1];
          const rep = cell.length > 2 ? cell[2] : 1;
          for (let i = 0; i < rep && c < cols; i++) row[c++] = [cell[0], id];
        }
        dirty.add(r);
      },
      grid_clear() {
        for (let r = 0; r < rows; r++) {
          for (let c = 0; c < cols; c++) grid[r][c] = blank();
          dirty.add(r);
        }
      },
      grid_cursor_goto(a) { cursor = { row: a[1], col: a[2] }; },
      grid_scroll(a) {
        const top = a[1], bot = a[2], left = a[3], right = a[4], n = a[5];
        const copy = (dst, src) => {
          for (let c = left; c < right; c++) grid[dst][c] = grid[src][c];
          dirty.add(dst);
        };
        if (n > 0) for (let r = top; r < bot - n; r++) copy(r, r + n);
        else for (let r = bot - 1; r >= top - n; r--) copy(r, r + n);
      },
      mode_info_set(a) { modes = a[1] || []; },
      // Only the editor with the keyboard speaks for the status line.
      mode_change(a) { modeIdx = a[1]; el.dataset.mode = a[0]; if (document.activeElement === el) send({ t: "mode", mode: a[0] }); },
      busy_start() { busy = true; },
      busy_stop() { busy = false; },
      flush() { flush(); },
    };

    function handle(msg) {
      if (msg.t === "redraw") {
        for (const ev of msg.ev) {
          const fn = H[ev[0]];
          if (!fn) continue;
          for (let i = 1; i < ev.length; i++) fn(ev[i]);
        }
      } else if (msg.t === "focus") {
        el.focus();
      } else if (msg.t === "theme") {
        requestAnimationFrame(fit);
      }
    }

    let lastSize = "";
    function fit() {
      measure();
      const r = el.getBoundingClientRect();
      const w = Math.max(10, Math.floor(r.width / cw));
      const h = Math.max(3, Math.floor(r.height / ch));
      const key = w + "x" + h;
      if (key !== lastSize && r.width > 0 && r.height > 0) {
        lastSize = key;
        send({ t: "resize", cols: w, rows: h });
      }
    }
    let fitTimer = 0;
    new ResizeObserver(() => { clearTimeout(fitTimer); fitTimer = setTimeout(fit, 40); }).observe(el);
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(fit);

    el.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      // Keys the app claims (pane switching, palette, ...) pass through untouched.
      if (window.forgeIsAppKey && window.forgeIsAppKey(e)) return;
      if (e.ctrlKey && e.shiftKey && (e.key === "V" || e.key === "v")) return; // paste event follows
      // Cmd+V on macOS: let the webview's native paste run so the "paste" event
      // below fires with the clipboard text, instead of sending it as <D-v>.
      if (e.metaKey && !e.ctrlKey && !e.altKey && (e.key === "v" || e.key === "V")) return;
      const k = keyToNvim(e);
      if (k === null) return;
      e.preventDefault();
      e.stopPropagation();
      send({ t: "key", k });
    });
    el.addEventListener("paste", (e) => {
      const text = e.clipboardData && e.clipboardData.getData("text");
      if (text) { e.preventDefault(); send({ t: "paste", text }); }
    });

    function cellAt(e) {
      const r = rowsEl.getBoundingClientRect();
      return {
        row: Math.min(rows - 1, Math.max(0, Math.floor((e.clientY - r.top) / ch))),
        col: Math.min(cols - 1, Math.max(0, Math.floor((e.clientX - r.left) / cw))),
      };
    }
    let dragging = false;
    el.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      el.focus();
      dragging = true;
      send({ t: "mouse", button: "left", action: "press", ...cellAt(e) });
    });
    window.addEventListener("mousemove", (e) => {
      if (dragging) send({ t: "mouse", button: "left", action: "drag", ...cellAt(e) });
    });
    window.addEventListener("mouseup", (e) => {
      if (!dragging) return;
      dragging = false;
      send({ t: "mouse", button: "left", action: "release", ...cellAt(e) });
    });
    el.addEventListener("wheel", (e) => {
      e.preventDefault();
      send({ t: "mouse", button: "wheel", action: e.deltaY > 0 ? "down" : "up", ...cellAt(e) });
    }, { passive: false });
    el.addEventListener("focus", () => { send({ t: "focused" }); send({ t: "mode", mode: el.dataset.mode || "normal" }); });
    el.addEventListener("blur", () => send({ t: "blur" }));

    requestAnimationFrame(fit);
    return { handle, fit, focus: () => el.focus() };
  }

  window.ForgeNvim = { create, keyToNvim };
})();
