// How the app looks to the hand and the eye, in every main view and both themes:
// nothing to click is under 24 px (WCAG 2.2 target size), and no text is under the
// contrast minimum (4.5, or 3 for large text). Editor text is the learner's own colours.
window.forgeFlow(async ({ wait, $, shot, key, alt, prompt }) => {
  const lum = (c) => { const v = c.map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]; };
  const rgba = (s) => { const m = s.match(/[\d.]+/g).map(Number); return [m[0], m[1], m[2], m.length > 3 ? m[3] : 1]; };
  const over = (top, under) => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3]));
  const bgOf = (el) => { const stack = []; for (let e = el; e; e = e.parentElement) { const b = rgba(getComputedStyle(e).backgroundColor); if (b[3] > 0) { stack.push(b); if (b[3] === 1) break; } } let c = [255, 255, 255]; for (const b of stack.reverse()) c = over(b, c); return c; };
  const seen = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && Number(s.opacity) > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth; };
  const audit = () => {
    const small = [], faint = [];
    for (const el of document.querySelectorAll("button, a, input, select, textarea, .row, .item, [role=button], .tab, .chip, .grade")) {
      if (!seen(el)) continue; const r = el.getBoundingClientRect();
      if (Math.min(r.width, r.height) < 24) small.push(`${el.tagName}.${el.className} ${Math.round(r.width)}x${Math.round(r.height)} "${el.innerText.slice(0, 20)}"`);
    }
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const done = new Set();
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const el = n.parentElement; if (!n.textContent.trim() || done.has(el) || !seen(el) || el.closest(".nv-grid, .nv, script, style")) continue; done.add(el);
      const s = getComputedStyle(el); const fg = rgba(s.color); const bg = bgOf(el); const c = over(fg, bg);
      const [a, b] = [lum(c), lum(bg)].sort((x, y) => y - x); const ratio = (a + 0.05) / (b + 0.05);
      const big = parseFloat(s.fontSize) >= 24 || (parseFloat(s.fontSize) >= 18.66 && Number(s.fontWeight) >= 700);
      if (ratio < (big ? 3 : 4.5)) faint.push(`${el.tagName}.${el.className} ${ratio.toFixed(2)} "${n.textContent.trim().slice(0, 24)}"`);
    }
    return { small: [...new Set(small)], faint: [...new Set(faint)] };
  };
  await wait(800);
  for (const theme of ["dark", "light"]) {
    await prompt(`/set theme ${theme}`); await wait(400);
    const views = [["study", "/study"], ["home", "/home"], ["chapters", "/chapters"], ["cards", "/cards"], ["goals", "/goals"], ["today", "/today"], ["todo", "/todo"], ["help", "/help"], ["tags", "/tags"], ["settings", "/set"]];
    for (const [name, cmd] of views) { await prompt(cmd); await wait(700); await shot(`inv-${theme}-${name}`, { inv: audit() }); }
    alt("p"); await wait(500); await shot(`inv-${theme}-palette`, { inv: audit() }); key("Escape"); await wait(300);
    alt(";"); await wait(500); await shot(`inv-${theme}-which`, { inv: audit() }); key("Escape"); await wait(300);
  }
  await prompt("/set theme dark"); await wait(300);
});
