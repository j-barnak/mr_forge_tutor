# UI/UX research and design spec

Researched 2026-12-20. Scope: a Linux-first, keyboard-first study app (Rust, Dioxus 0.7, WebKitGTK webview) with embedded Neovim panes.

## Summary

1. Tile panes flush, with no rounded pane corners and 1px dividers, so the chrome sits beside a cell grid the way Zed, Ghostty and Helix do.
2. Mark the focused pane with a 2px accent ring and a brighter header. Do not dim unfocused panes, because Mastery and Excerpt are read while typing elsewhere.
3. Put every app binding on the `Alt` layer plus one leader (`Alt+;`) with a which-key popup after 200 ms. Neovim keeps every unmodified key and every `Ctrl` key.
4. One command palette (`Ctrl+Shift+P`) lists every action with its shortcut. Slash commands in the tutor prompt are the same actions.
5. The tutor docks under ANSWER.md with the prompt pinned at the bottom. Streaming is append-only, batched per frame, and never steals focus.
6. Grading is four keys with the next interval shown on each. "Partial" needs a decision, because FSRS counts Hard as a pass (see open questions).
7. Body text is 15px/24px at 68ch maximum. UI text is 13px/20px. The editor grid is 14px mono with 20px cells.
8. Colours are semantic tokens. Every text token passes WCAG 2.2 AA (4.5:1) on every background layer in both themes; APCA values are listed too.
9. No `backdrop-filter`, no blur, and no dependence on GPU compositing: WebKitGTK has open bugs in all three. Draw the grid on a 2D canvas.
10. The Today tracker leads with what is due and with retention. The streak is secondary, has slack, and a missed day is drawn neutral.

How to read this document: a claim with a link is something I found at that URL. Anything marked "Judgement" is mine and has no source. Where I only saw a search-result summary and did not open the page, I say so.

---

## 1. Keyboard-first pane and tiling tools

### What I found

- **Zed.** The command palette is the main entry point for actions (`ctrl-shift-p` on Linux), and the commands it offers depend on what is focused. Key contexts form a tree rooted at Workspace with Panes and Panels below it, and `dev: open key context view` shows which contexts are active. Panels live in left, right and bottom docks; panes and docks can be zoomed. Sources: https://zed.dev/docs/command-palette, https://zed.dev/docs/key-bindings, https://zed.dev/blog/new-panel-system (the panel post is old; I only saw a search summary of it).
- **Helix.** `Space` in normal mode opens a menu of pickers and actions, including `?` for the command palette and `w` for window mode. Window mode (`Ctrl-w`) uses `h/j/k/l` to move between splits, `v`/`s` to split, `q` to close, `o` to keep only the current one. Source: https://docs.helix-editor.com/keymap.html
- **which-key.nvim.** Shows available bindings in a popup as you type. The default delay is 200 ms for keymaps and 0 for plugin-triggered popups, independent of `timeoutlen`. Groups are named (`group = "file"`), and a "hydra" mode keeps the popup open until `<esc>`. It ships `classic`, `modern` and `helix` presets. Source: https://github.com/folke/which-key.nvim
- **Ghostty.** Focus moves with `goto_split` in a direction. `unfocused-split-opacity` dims unfocused splits (reported default 0.7), and the option was added on GTK because users could not tell which split was focused. I saw this in search summaries of community mirrors and commit logs, not the official docs: https://www.mintlify.com/ghostty-org/ghostty/features/splits-tabs
- **Linear.** The command menu groups commands by function and ranks groups by what is focused or the current view (https://linear.app/changelog/2019-12-18-new-command-menu). The March 2026 refresh states: central elements stay prominent while navigation recedes ("Don't compete for attention you haven't earned"), the sidebar was dimmed, separators were reduced ("Structure should be felt not seen"), icons were cut back, and the greys moved from blue-tinted to a warmer, less saturated grey (https://linear.app/now/behind-the-latest-design-refresh).
- **Raycast.** Every item has an Action Panel (`Ctrl/Cmd+K`). The first action is the primary one and runs on Enter. Each action shows its shortcut on the right so shortcuts are learned over time; typing filters; Esc closes or goes back. Source: https://manual.raycast.com/action-panel
- **Warp.** Input is pinned to the bottom by default, which Warp compares to chat apps. It later added top-pinned modes after some users objected. Source: https://www.warp.dev/blog/configure-input-at-the-top-in-warp
- **Obsidian (complaints).** Directional pane-focus commands exist but are unbound by default; some panes (graph, image) never receive focus when cycling; Vim-mode users report being stranded in panes with no keyboard route out. Forum threads of varying age: https://forum.obsidian.md/t/navigation-between-the-different-panes-with-the-keyboard/1530, https://forum.obsidian.md/t/not-able-to-switch-to-graph-view-or-non-note-leaf-panes-using-shortcuts/14434
- **Neovide.** A Rust Neovim GUI that draws the grid with Skia. Cursor and scroll animation are user-tunable and smooth scrolling needs multigrid; version 0.15.0 changed the cursor so its front jumps to the destination at once and only the trail animates, to feel more responsive. Source: https://neovide.dev/configuration.html (search summary; I did not find default values).

### So this app should…

- Give every pane a directional focus binding and a numbered binding that work from every pane, including non-editor panes. No pane may be a keyboard dead end (the Obsidian failure).
- Have one palette listing every action with its shortcut on the right, ranked by focused pane. Enter runs the top item.
- Show a which-key popup 200 ms after the leader, with named groups. Keep it open for repeatable actions such as resize.
- Indicate focus with more than one signal. Judgement: use a ring and header change, not Ghostty-style dimming, because this app's unfocused panes are reading material.
- Keep navigation chrome dimmer than content, with few separators and few icons.
- Pin the tutor prompt at the bottom of its dock.
- If the cursor is animated at all, the cursor head must arrive instantly.

---

## 2. Study and SRS apps

### What I found

- **Anki review screen.** Four buttons. Again: wrong or could not recall; "if you were only partly right, grade strictly". Hard: right, but with doubts or slow. Good: right after some effort, expected 80–95% of the time. Easy: no effort. Space/Enter shows the answer, then selects Good; `1`–`4` pick a button. Each button shows the next interval. The manual says you may use only Again and Good. Source: https://docs.ankiweb.net/studying.html
- **Hard misuse.** Long forum threads report users pressing Hard when they failed. FSRS treats Hard, Good and Easy as passes, so this corrupts scheduling. One poster argues Again and Hard look too alike. The "10% of users" figure is one user's estimate. Source: https://forums.ankiweb.net/t/how-to-prevent-users-from-misusing-hard-ideas-are-welcome/49092
- **Anki authoring complaints.** Fields are HTML; users call hand-written HTML painful and say Markdown and code-highlight add-ons "break easily". A 2025 report says a highlighting add-on broke after an Anki security update. Sources: https://forums.ankiweb.net/t/code-highlighting/25600, https://forums.ankiweb.net/t/issue-with-syntax-highlighting-ng-add-on-in-anki-v25-02-6-no-theme-colors-applied-despite-configuration/63134
- **Mochi.** Cards are Markdown documents; sides are split by `---`. Review is binary (Forgot/Remembered) even with FSRS, and a user has asked for four buttons. Sources: https://mochi.cards/docs/cards/ and the Mochi forum (search summary only).
- **RemNote.** Four buttons: Forgot, Partially recalled, Recalled with effort, Easily recalled. Source: https://help.remnote.com/en/articles/6022755-basics-of-spaced-repetition (search summary).
- **Readwise.** Daily Review offers Keep and Discard; Discard is a soft removal. A missed review from the last 7 days can be "recovered" so it still counts toward the streak. Source: https://docs.readwise.io/readwise/docs/faqs/reviewing-highlights (search summary).
- **Orbit / Matuschak.** Good prompts are focused, precise, consistent, tractable and effortful. Flag a prompt for revision during review and edit it afterwards so review flow is not broken. Most tools treat each prompt as an isolated unit, which makes editing related prompts together hard; he writes prompts as plain-text Q/A lines in an ordinary editor. Source: https://andymatuschak.org/prompts/
- I found nothing specific on Mnemosyne's interface in this pass.

### So this app should…

- Author cards as plain Markdown in the Neovim pane (`## Front` / `## Back`), several cards per buffer, with a rendered preview beside it. This avoids the Anki HTML complaint and matches Matuschak's workaround.
- Put the lint rules where the research is: one detail per card (focused), no yes/no fronts (precise, effortful), non-empty back, closed code fences, a language on every fence.
- Show the next interval on every grade button, make Enter accept the default, and bind `1`–`4`.
- Make the grade labels say what they mean to the scheduler. A partly right answer is Again in Anki's own guidance, and Hard is a pass in FSRS.
- Offer "flag for revision" during review as a single key that does not leave the review.

---

## 3. AI panels beside an editor, and streaming output

### What I found

- **Zed agent panel.** Enter submits. A message sent while the agent is generating is queued and can be edited or removed. A stop button interrupts. When the thread has focus, arrows and Page keys scroll it; when the message editor has focus, `ctrl-pageup/pagedown/home/end` scroll the thread. Clicking a sent message lets you edit and resubmit. Source: https://zed.dev/docs/ai/agent-panel
- **Cursor (complaints).** Forum users object to layout changes between updates (staff call it one of the most common complaints), to Chat and Composer using different syntax for the same thing, and to chat hijacking shortcuts. Sources: https://forum.cursor.com/t/please-stop-messing-with-the-layouts-and-the-chat-button/149558, https://forum.cursor.com/t/composer-ergonomics/7039 (search summaries).
- **Stable streaming (Smashing Magazine, May 2026).** Pin to the bottom only while the gap to the bottom is under about 60px; stop on upward scroll; resume at the bottom; reset the flag when a new stream starts. Buffer characters and flush once per `requestAnimationFrame`. Extend existing nodes; never rebuild `innerHTML`. On Stop: clear the buffer, label the message "stopped", swap Stop for Retry. Use `role="log"` with `aria-live="polite"` and `aria-atomic="false"`. Under reduced motion, stop the cursor blinking. Source: https://smashingmagazine.com/2026/05/designing-stable-interfaces-streaming-content/
- **Chrome guidance.** Append chunks; do not re-parse the whole string into `innerHTML`. Use a streaming Markdown parser that holds output back until it is unambiguous. Treat model output as untrusted and sanitise it. Source: https://developer.chrome.com/docs/ai/render-llm-responses
- **Shopify.** Partial Markdown is ambiguous until its closing sequence arrives, which shows as raw syntax flashing before it turns into formatting. Source: https://shopify.engineering/sidekicks-improved-streaming (search summary).
- I searched for Claude Code's terminal UI design and found no source, so nothing here is attributed to it.

### So this app should…

- Keep one tutor surface with one command syntax. Slash commands and palette actions are the same list.
- Queue a message sent during a stream. First Esc stops the stream; it must not also discard the prompt text.
- Follow the scroll, batching, append-only and sanitising rules above (specified in the Design spec).
- Never move focus when a stream starts or ends. The user is usually typing in ANSWER.md.
- Keep the layout fixed across releases.

---

## 4. Typography

### What I found

- **Line length.** Butterick: 45–90 characters including spaces (https://practicaltypography.com/line-length.html). Baymard: 50–75 characters for body text; over 100 causes fatigue (https://baymard.com/blog/line-length-readability).
- **Line height.** Butterick: 120–145% of the font size, set unitless in CSS (https://practicaltypography.com/line-spacing.html).
- **Size and contrast interact.** APCA ties minimum contrast to size and weight: Lc 75 is the minimum for body columns at about 18px/400, 16px/500 or 14px/700; Lc 90 is preferred for body at 14px/400 (https://git.apcacontrast.com/documentation/APCA_in_a_Nutshell.html).
- **Fonts on Linux.** GNOME 48 made Adwaita Sans (a modified Inter) the UI font and Adwaita Mono (a custom Iosevka build) the monospace font, both under the SIL OFL. Ubuntu sets its own fonts instead. Sources: https://release.gnome.org/48/, https://www.omgubuntu.co.uk/2025/02/gnome-introduces-new-ui-monospace-adwaita-fonts
- **Rendering.** WebKitGTK switched from Cairo to Skia in 2.46 (https://webkitgtk.org/2024/10/04/webkitgtk-2.46.html). Users reported worse-looking fonts after the switch, and a maintainer said the two backends are not expected to look alike (https://bugs.webkit.org/show_bug.cgi?id=285320, search summary).

### So this app should…

- Cap prose at 68ch and use 1.6 line height for 15px prose, slightly above Butterick's range because dark themes and long sessions benefit from it. The 1.6 figure is my judgement.
- Use full-strength text colour for prose in the dark theme. The secondary text token reaches only about Lc 70, below APCA's body minimum of 75.
- Bundle the UI and mono fonts as app assets so rendering does not depend on what the distro installed. Judgement: Inter and JetBrains Mono (both OFL as far as I know; I did not verify the licences in this pass).
- Let the editor grid font be user-set, defaulting to the bundled mono.

---

## 5. Information density

### What I found

- Matt Ström-Awn: density is the value a user gets divided by the time and space the interface takes. On time: under 100 ms feels simultaneous and animation there makes the app feel slower; 100 ms–1 s needs a visual bridge; 1–10 s an indeterminate loader; over 10 s a determinate one. Keep separators and whitespace that carry meaning; drop decoration. Source: https://mattstromawn.com/writing/ui-density/
- Linear kept high density while reducing separators, icons and saturation (section 1).

### So this app should…

- Use compact 24–28px rows in Goals and Today, with 13px text.
- Animate nothing that completes in under 100 ms. Pane focus changes are instant.
- Show a tutor "thinking" indicator only after 300 ms without a first token (the 300 ms figure is my judgement inside Ström-Awn's 100 ms–1 s band).

---

## 6. Colour, dark mode and contrast

### What I found

- **WCAG 2.2 text contrast.** 4.5:1 for text, 3:1 for large text (about 24px, or 18.5px bold). Disabled controls are exempt. Values are thresholds: 4.499 fails. Source: https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html
- **APCA.** Lc 90 preferred for body; Lc 75 minimum for body columns; Lc 60 minimum for other content text; Lc 45 for large text and fine icons; Lc 30 absolute minimum for placeholder and disabled text; Lc 15 minimum for dividers. Its documentation says WCAG 2 overstates contrast for dark colours. Source: https://git.apcacontrast.com/documentation/APCA_in_a_Nutshell.html
- **Status.** APCA is not backward compatible with WCAG 2 and is not a WCAG 2.2 requirement (https://github.com/Myndex/apca-introduction). WCAG 2.2 remains the conformance baseline.
- **Token structure.** Radix assigns each step of a 12-step scale a role: 1 app background, 2 subtle background, 3 element background, 9 solid, 11 low-contrast text, 12 high-contrast text. It recommends semantic aliases over component-specific names. Sources: https://www.radix-ui.com/colors/docs/palette-composition/understanding-the-scale, https://www.radix-ui.com/colors/docs/overview/aliasing

### So this app should…

- Define tokens by role, not by component, and check each text token against every background layer it can sit on.
- Meet WCAG 4.5:1 everywhere, and also meet APCA Lc 60 for the secondary text token and Lc 90 for primary text in dark mode.
- Never encode a grade or diagnostic by colour alone. Each grade has a digit and a word; each diagnostic has a letter (`E`, `W`, `I`).
- Use a neutral, slightly cool grey with low saturation so the user's Neovim colour scheme is not fighting the chrome.

---

## 7. Focus indication, navigation and discoverability

### What I found

- **2.4.13 Focus Appearance (AAA).** The indicator must be at least the area of a 2 CSS px perimeter and have 3:1 contrast between the focused and unfocused states of the same pixels. An inset indicator must be thicker than 2px to meet the area rule. Source: https://www.w3.org/WAI/WCAG22/Understanding/focus-appearance
- **2.4.11 Focus Not Obscured (AA).** A focused component must not be entirely hidden by author content. **2.5.8 Target Size (AA):** 24 by 24 CSS px, or adequate spacing. Source: https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/
- which-key, Helix space mode and Raycast's shortcut hints are covered in section 1.

### So this app should…

- Draw a 2px ring on the focused pane and a 2px outline with 2px offset on focused controls, in a colour that is at least 3:1 against every background and against the default border.
- Keep the which-key popup and palette from covering the focused pane's cursor line where possible: the popup anchors to the bottom edge of the window, above the status line.
- Give dividers a hit area of at least 8px even though they draw at 1px, and make pointer targets at least 24px.

---

## 8. Motion

### What I found

- Legacy Material guidance: desktop animations should be faster and simpler than mobile, 150–200 ms (https://m1.material.io/motion/duration-easing.html). web.dev recommends asymmetric timing (https://web.dev/asymmetric-animation-timing/). Secondary guides cluster around 100/200/300 ms; I could not verify an NN/g figure.
- `prefers-reduced-motion`: remove non-essential motion; CSS updates automatically but JavaScript animations must be stopped in a `change` listener (https://web.dev/articles/prefers-reduced-motion). Smashing recommends replacing motion with a fade instead of deleting it (https://www.smashingmagazine.com/2020/09/design-reduced-motion-sensitivities). A blinking cursor counts as flashing content under reduced motion (Smashing 2026, section 3).
- The web.dev article does not say how GTK or Linux desktops expose the preference, and I found no source that does.

### So this app should…

- Animate only overlays appearing (palette, which-key, toasts) and colour changes on hover. Nothing else moves.
- Honour `prefers-reduced-motion` and also offer an in-app "Reduce motion" setting, because I could not confirm that the WebKitGTK webview receives the desktop preference.

---

## 9. Data visualisation for habit and retention trackers

### What I found

- **Streaks.** A Mobbin study of 859 streak designs (September 2026) concludes streaks count showing up, not progress, and are driven by loss aversion. It cites Lally's finding that missing one opportunity "did not materially affect the habit formation process". It recommends counting a meaningful minimum action, offering freezes or repairs, and avoiding "stark gray gaps that look like verdicts". Source: https://mobbin.com/blog/streaks-are-about-losing-a-study-of-859-streak-designs
- **Duolingo.** Says its Streak Freeze exists because slack is more motivating than rigid rules (https://blog.duolingo.com/how-duolingo-streak-builds-habit, search summary). Its figures are self-reported and correlational.
- **Calendar heatmaps.** Use a sequential scale for magnitude; a linear scale on skewed data puts almost every cell in the palest bucket; prefer discrete buckets; keep missing, zero and out-of-range cells distinct; keep thresholds stable between views; bin days in one consistent time zone. Source: https://tanstack.com/charts/v1/docs/examples/heatmaps-and-densities (search summary). I found no tested critique of heatmaps as such.

### So this app should…

- Lead the Today pane with the due queue and retention, which measure learning. The streak is a small secondary figure.
- Count a day when at least one recall attempt was graded, not when the app was opened.
- Give the streak slack and draw a missed day in the same neutral tone as "no data yet", never in red.
- Use a five-step heatmap with fixed thresholds, and expose every cell's exact value by keyboard.

---

## 10. Empty states, errors and status lines

### What I found

- **Empty states (NN/g).** Say what the state is (and do not show "no records" while still loading), explain the feature in place, and give a direct route to the key action. Source: https://www.nngroup.com/articles/empty-state-interface-design/
- **Errors (NN/g).** Place the error next to its source; use redundant indicators, never colour alone; reserve modals for errors that block progress; do not flag prematurely; say precisely what happened and how to fix it; keep the user's input; avoid blaming words such as "invalid". Source: https://www.nngroup.com/articles/error-message-guidelines/

### So this app should…

- Give each optional pane an empty state made of one sentence and the key that fixes it ("No cards yet. `Alt+c` makes one from the selection.").
- Show tutor and sync errors inline where they happened, keep the prompt text, and offer Retry.
- Show card lint diagnostics on the offending line and only after the cursor leaves that card block or on save, so a half-typed card is not flagged.

---

## 11. Accessibility basics for a webview app

Sources are the WCAG pages in sections 6 and 7 and the Smashing streaming article in section 3. The rest of this section is judgement.

- A canvas-drawn Neovim grid exposes nothing to assistive technology. Each editor pane needs an `aria-label` naming the file, and the non-editor panes should be real DOM with roles (`log` for the tutor, `list` for Goals, `grid` for the heatmap).
- Controls hidden from view must be `display: none`, not transparent, so they are not focusable (Smashing 2026).
- UI text scales with one root variable so the user can zoom the chrome independently of the grid font.

### So this app should…

- Meet WCAG 2.2 AA for all DOM chrome, plus 2.4.13 for focus, and accept that the editor grid is only as accessible as Neovim itself.

---

## 12. WebKitGTK specifics

### What I found

- **`backdrop-filter`.** There is an open WebKitGTK bug where it is applied incorrectly when the element has a sibling (https://bugs.webkit.org/show_bug.cgi?id=275819). A report against 2.50.3 on NVIDIA says the common `WEBKIT_DISABLE_DMABUF_RENDERER=1` workaround makes `backdrop-filter: blur()` stop working (https://bugs.webkit.org/show_bug.cgi?id=303811, search summary).
- **GPU path.** Tauri documents the DMABUF workaround for blank windows and "Error 71" crashes on Linux, at the cost of the faster path (https://v2.tauri.app/develop/debug/linux-graphics/). A WebKitGTK report says fonts look blurred on NVIDIA unless compositing mode is disabled (https://bugs.webkit.org/show_bug.cgi?id=263645, search summary).
- **Fonts.** Since 2.46, text is drawn by Skia with subpixel positioning in some hinting configurations, and results differ from the Cairo era (section 4). I found no source confirming how GTK font settings reach the Skia path.
- **Grid rendering.** Neovim's UI protocol says new UIs should implement `ext_linegrid` (https://neovim.io/doc/user/api-ui-events/). For xterm.js, the 2D canvas renderer was reported 5 to 45 times faster than the old DOM renderer in 2017 (https://code.visualstudio.com/blogs/2017/10/03/terminal-renderer); a later discussion says the modern DOM renderer is much closer. I found no benchmark of either approach in WebKitGTK.

### So this app should…

- Use no `backdrop-filter` and no blur. Overlays are opaque surfaces with a border.
- Look correct with compositing disabled and with CPU rendering: no reliance on transforms, filters or large animated layers.
- Draw each editor grid on a 2D canvas sized to device pixels, with only dirty rows repainted per `flush` event. Judgement, based on the xterm.js evidence: prototype this against a DOM-row renderer in the real webview before committing, and compare how canvas text and DOM text are antialiased side by side.
- Bundle fonts (section 4) so hinting differences between distros matter less.

---

# Design spec

Everything below is a decision. Values not traced to a source above are my judgement.

## Fonts

```css
--font-ui:   "Inter", "Adwaita Sans", "Cantarell", "Noto Sans", system-ui, sans-serif;
--font-read: "Inter", "Adwaita Sans", "Noto Sans", system-ui, sans-serif;
--font-mono: "JetBrains Mono", "Adwaita Mono", "Iosevka", "DejaVu Sans Mono", monospace;
```

- Bundle Inter and JetBrains Mono in `assets/` and load them with `@font-face`.
- The editor grid uses `--font-mono` unless the user sets a grid font in settings.
- Use `font-variant-numeric: tabular-nums` wherever numbers line up (status line, Goals, Today).

## Type scale

| Token | Size / line height | Use |
|---|---|---|
| `--text-micro` | 11px / 16px | key hints, heatmap labels |
| `--text-meta` | 12px / 16px | status line, pane headers, timestamps |
| `--text-ui` | 13px / 20px | default UI, lists, palette |
| `--text-read` | 15px / 24px | tutor prose, card preview, excerpt |
| `--text-h3` | 15px / 24px, weight 600 | headings in prose |
| `--text-h2` | 18px / 26px, weight 600 | pane-level headings |
| `--text-stat` | 28px / 34px, weight 600 | Today's big numbers |
| `--text-code` | 13px / 20px mono | code blocks in prose |
| `--text-grid` | 14px mono, 20px cell height | Neovim grid |

- Weights: 400 body, 500 for UI labels, 600 for headings. No weight below 400.
- Prose `max-width: 68ch`. Code blocks may extend to the pane width and scroll horizontally.
- Minimum text size anywhere is 11px, and 11px is only for labels of three words or fewer.

## Spacing and radii

- Spacing scale (px): 2, 4, 6, 8, 12, 16, 24, 32, 48. Names `--sp-1` to `--sp-9`.
- Pane inner padding: 0 for editor grids, 12 for DOM panes, 16 horizontal for prose.
- Row height: 24 in lists, 28 in the palette, 24 status line, 28 pane header.
- Radii: panes 0; controls, chips and `kbd` 4; cards and popovers 6; palette 8; heatmap cells 2.
- Borders: 1px. Shadows only on overlays: `0 8px 24px rgb(0 0 0 / 0.35)` dark, `0 8px 24px rgb(0 0 0 / 0.12)` light.

## Colour tokens

| Token | Dark | Light |
|---|---|---|
| `--bg-app` (window, status line, headers) | `#101113` | `#e9ebee` |
| `--bg-pane` (pane surface, editor default) | `#16181b` | `#fcfcfd` |
| `--bg-raised` (prompt, cards, code blocks) | `#1c1f23` | `#f3f4f6` |
| `--bg-overlay` (palette, which-key) | `#23272c` | `#ffffff` |
| `--bg-hover` | `#2a2e34` | `#e4e7eb` |
| `--bg-selected` | `#243449` | `#d6e6fb` |
| `--border-subtle` (dividers) | `#262a2f` | `#e0e3e7` |
| `--border` (controls, cards) | `#353a41` | `#c9ced5` |
| `--border-strong` (inputs, 3:1) | `#6b7480` | `#7a828d` |
| `--text-1` (primary, prose) | `#e6e8eb` | `#1b1f24` |
| `--text-2` (secondary) | `#c2c7ce` | `#454c56` |
| `--text-3` (metadata, hints) | `#9aa2ac` | `#5d6570` |
| `--text-disabled` | `#5f6670` | `#9aa1ab` |
| `--accent` (links, active text) | `#6cb0ff` | `#0f62c9` |
| `--accent-solid` (primary button) | `#6cb0ff` | `#0f62c9` |
| `--on-accent` | `#0b1626` | `#ffffff` |
| `--focus-ring` | `#8cc2ff` | `#0f62c9` |
| `--grade-fail` | `#ff7b72` | `#c62828` |
| `--grade-partial` | `#e3b341` | `#8a5a00` |
| `--grade-pass` | `#56d364` | `#146c2e` |
| `--grade-easy` | `#39c5cf` | `#0b7285` |
| `--grade-fail-bg` | `#3a1d1f` | `#fde7e7` |
| `--grade-partial-bg` | `#352a12` | `#fbf0d5` |
| `--grade-pass-bg` | `#15301d` | `#dff5e3` |
| `--grade-easy-bg` | `#11303a` | `#dbf1f5` |
| `--diag-error` | `#ff7b72` | `#c62828` |
| `--diag-warn` | `#e3b341` | `#8a5a00` |
| `--diag-info` | `#6cb0ff` | `#0f62c9` |
| `--heat-0` (studied nothing / no data) | `#1c1f23` | `#e9ebee` |
| `--heat-1` | `#1f3a2a` | `#bfe5c7` |
| `--heat-2` | `#27603a` | `#7fcf8f` |
| `--heat-3` | `#37914d` | `#3fa357` |
| `--heat-4` | `#56d364` | `#146c2e` |

### Contrast checks

WCAG ratios use the WCAG 2 relative-luminance formula. APCA Lc values come from my own implementation of the published 0.0.98G formula; confirm them in the official calculator before quoting them. Each line gives the worst case across the stated backgrounds.

Dark theme:

| Pair | WCAG (worst) | APCA Lc (worst) |
|---|---|---|
| `--text-1` on app / pane / raised / overlay / hover | 11.12:1 | 88 |
| `--text-2` on the same five layers | 8.03:1 | 68 |
| `--text-3` on the same five layers | 5.29:1 | 47 |
| `--text-1` on `--bg-selected` | 10.29:1 | 87 |
| `--accent` on the five layers | 6.04:1 | 53 |
| `--grade-fail` / `--diag-error` on the five layers | 5.41:1 | 49 |
| `--grade-partial` / `--diag-warn` on the five layers | 7.01:1 | 61 |
| `--grade-pass` on the five layers | 7.08:1 | 61 |
| `--grade-easy` on the five layers | 6.54:1 | 57 |
| each grade on its own `-bg` chip (fail is lowest) | 6.05:1 | 50 |
| `--on-accent` on `--accent-solid` | 8.03:1 | 58 |
| `--focus-ring` on app / pane / raised | 8.88:1 | n/a |
| `--focus-ring` against `--border` | 6.15:1 | n/a |
| `--border-strong` on app / pane / raised | 3.49:1 | n/a |
| `--text-disabled` on pane (exempt) | 3.07:1 | 22 |

Light theme:

| Pair | WCAG (worst) | APCA Lc (worst) |
|---|---|---|
| `--text-1` on app / pane / raised / overlay / hover | 13.35:1 | 89 |
| `--text-2` on the same five layers | 6.99:1 | 75 |
| `--text-3` on the same five layers | 4.75:1 | 65 |
| `--text-1` on `--bg-selected` | 13.07:1 | 88 |
| `--accent` / `--diag-info` on the five layers | 4.69:1 | 64 |
| `--grade-fail` / `--diag-error` on the five layers | 4.53:1 | 62 |
| `--grade-partial` / `--diag-warn` on the five layers | 4.78:1 | 65 |
| `--grade-pass` on the five layers | 5.27:1 | 68 |
| `--grade-easy` on the five layers | 4.50:1 | 63 |
| each grade on its own `-bg` chip (fail is lowest) | 4.75:1 | 65 |
| `--on-accent` on `--accent-solid` | 5.82:1 | 84 |
| `--focus-ring` on app / pane / raised | 4.87:1 | n/a |
| `--focus-ring` against `--border` | 3.68:1 | n/a |
| `--border-strong` on app / pane / raised | 3.25:1 | n/a |
| `--text-disabled` on pane (exempt) | 2.54:1 | 49 |

Notes on the numbers:

- Light `--grade-easy` on `--bg-hover` computes to 4.50:1 at two decimals. That is on the threshold, and WCAG does not allow rounding up. Do not put easy-coloured text on a hovered row in light mode, or darken it to `#0a6a7b`.
- Dark `--accent` and the dark grade colours sit at Lc 49–61, below APCA's Lc 60 for small content text in some pairings. Use them at weight 500 or above, or for words of label length; they pass WCAG AA everywhere.
- Dark `--text-3` is Lc 47–50. Under APCA that suits metadata at 12px weight 500 and nothing longer than a label. It passes WCAG AA.
- `--border` and `--border-subtle` are decorative separators (1.2–1.6:1) and carry no information alone. Anything that must be seen as a control boundary uses `--border-strong`.
- Heatmap steps 0–2 are below 3:1 against the pane in both themes. The heatmap therefore cannot be the only carrier of the data: every cell has a keyboard-reachable value, and the same data appears as numbers in the summary row.

### CSS

```css
:root {
  --bg-app: #101113;
  --bg-pane: #16181b;
  --bg-raised: #1c1f23;
  --bg-overlay: #23272c;
  --bg-hover: #2a2e34;
  --bg-selected: #243449;
  --border-subtle: #262a2f;
  --border: #353a41;
  --border-strong: #6b7480;
  --text-1: #e6e8eb;
  --text-2: #c2c7ce;
  --text-3: #9aa2ac;
  --text-disabled: #5f6670;
  --accent: #6cb0ff;
  --accent-solid: #6cb0ff;
  --on-accent: #0b1626;
  --focus-ring: #8cc2ff;
  --grade-fail: #ff7b72;
  --grade-partial: #e3b341;
  --grade-pass: #56d364;
  --grade-easy: #39c5cf;
  --grade-fail-bg: #3a1d1f;
  --grade-partial-bg: #352a12;
  --grade-pass-bg: #15301d;
  --grade-easy-bg: #11303a;
  --diag-error: #ff7b72;
  --diag-warn: #e3b341;
  --diag-info: #6cb0ff;
  --heat-0: #1c1f23;
  --heat-1: #1f3a2a;
  --heat-2: #27603a;
  --heat-3: #37914d;
  --heat-4: #56d364;
  --shadow-overlay: 0 8px 24px rgb(0 0 0 / 0.35);
  color-scheme: dark;
}

[data-theme="light"] {
  --bg-app: #e9ebee;
  --bg-pane: #fcfcfd;
  --bg-raised: #f3f4f6;
  --bg-overlay: #ffffff;
  --bg-hover: #e4e7eb;
  --bg-selected: #d6e6fb;
  --border-subtle: #e0e3e7;
  --border: #c9ced5;
  --border-strong: #7a828d;
  --text-1: #1b1f24;
  --text-2: #454c56;
  --text-3: #5d6570;
  --text-disabled: #9aa1ab;
  --accent: #0f62c9;
  --accent-solid: #0f62c9;
  --on-accent: #ffffff;
  --focus-ring: #0f62c9;
  --grade-fail: #c62828;
  --grade-partial: #8a5a00;
  --grade-pass: #146c2e;
  --grade-easy: #0b7285;
  --grade-fail-bg: #fde7e7;
  --grade-partial-bg: #fbf0d5;
  --grade-pass-bg: #dff5e3;
  --grade-easy-bg: #dbf1f5;
  --diag-error: #c62828;
  --diag-warn: #8a5a00;
  --diag-info: #0f62c9;
  --heat-0: #e9ebee;
  --heat-1: #bfe5c7;
  --heat-2: #7fcf8f;
  --heat-3: #3fa357;
  --heat-4: #146c2e;
  --shadow-overlay: 0 8px 24px rgb(0 0 0 / 0.12);
  color-scheme: light;
}
```

Editor grid colours: on attach, set Neovim's `Normal` background to `--bg-pane` and foreground to `--text-1` unless the user's config sets a colour scheme. If it does, use Neovim's reported default background for that pane's surface so the grid and its padding match.

## Pane rules

- **Default layout.** Two columns. Left: MASTERY.md (42% width). Right: ANSWER.md on top, tutor dock below it (tutor takes 40% of the column height).
- **Optional panes.** Excerpt, Cards, Goals and Today open in a third column, the side slot, one at a time. Opening another replaces the visible one; the replaced pane keeps its state. Maximum three columns.
- **Cards pane.** Splits vertically inside the side slot: editor grid on top, rendered preview below, diagnostics list as a collapsible strip between them.
- **Minimum sizes.** Editor panes 40 columns by 8 rows. Tutor log 5 lines of prose. DOM panes 280px wide. If the window cannot satisfy the minimums, the side slot closes first, then MASTERY collapses to its header.
- **Grid snapping.** An editor pane's canvas is a whole number of cells. Leftover pixels become padding in `--bg-pane`, split left/right and placed at the bottom.
- **Dividers.** 1px `--border-subtle`, 9px hit area, `col-resize` / `row-resize` cursor. Resizing by keyboard moves in steps of 2 columns or 1 row.
- **Pane header.** 28px, `--bg-app`, `--text-meta`. Contents: pane number, file or pane name, modified dot, and right-aligned state (for example "3 diagnostics", "12 due"). Unfocused: `--text-3`. Focused: `--text-1`, weight 500.
- **Focused pane.** A 2px inset ring in `--focus-ring` around the whole pane, plus the header change, plus a solid cursor. Unfocused editor panes show a hollow cursor. Content is not dimmed.
- **Zoom.** `Alt+z` makes the focused pane fill the window; the status line shows `ZOOM`. The same key restores.
- **Tutor dock.** Log above, prompt below, pinned to the bottom of the right column. The prompt is a plain multi-line text input (not Neovim), 1 line tall, growing to 8 lines, then scrolling. It sits on `--bg-raised` with a 1px `--border-strong` top edge. A grade bar appears between log and prompt only when a grade is pending.
- **Overlays.** Palette: 560px wide, top at 20% of the window height, at most 10 rows. Which-key: full-width strip above the status line, up to 4 rows of columns. Both opaque, `--bg-overlay`, 1px `--border`, `--shadow-overlay`.

## Keybindings

Rule: inside an editor pane, the app intercepts only `Alt+<key>` and `Ctrl+Shift+P`. Every unmodified key, every `Ctrl+<key>` and every `Shift+<key>` goes to Neovim in every mode. The app's reserved keys cannot be mapped in the user's Vim config; the app's own keymap file can rebind them.

| Key | Action |
|---|---|
| `Alt+h` `Alt+j` `Alt+k` `Alt+l` | Focus pane left / down / up / right |
| `Alt+1` | Focus MASTERY.md |
| `Alt+2` | Focus ANSWER.md |
| `Alt+3` | Focus tutor prompt |
| `Alt+4` … `Alt+7` | Open or focus Excerpt / Cards / Goals / Today |
| `Alt+o` | Focus the previously focused pane (toggles between the last two) |
| `Alt+q` | Close the side-slot pane |
| `Alt+z` | Zoom / unzoom focused pane |
| `Alt+H` `Alt+J` `Alt+K` `Alt+L` | Resize focused pane (repeatable) |
| `Ctrl+Shift+P` or `Alt+p` | Command palette |
| `Alt+;` | Leader: which-key popup after 200 ms |
| `Alt+/` | Focus tutor prompt with `/` typed and the slash menu open |
| `Alt+Enter` | Context send: in ANSWER, submit the answer for feedback; in Cards, send the card under the cursor to Anki if lint is clean |
| `Alt+n` | Run `/next` |
| `Alt+d` | Run `/drill` (leader `d g` for `/drill goals`) |
| `Alt+r` | Run `/review` |
| `Alt+c` | Run `/card`: new card from the visual selection or current answer |
| `Alt+t` | Run `/today` (opens Today) |
| `Alt+g` then `1`–`4` | Grade: fail / partial / pass / easy. `Alt+g Enter` accepts the tutor's suggestion |
| `Alt+.` | Stop the running stream from any pane |
| `Alt+e` | Jump to the next diagnostic in Cards |

Leader groups shown by which-key: `p` panes, `d` drill, `c` cards, `g` goals, `s` sync, `t` theme and settings, `?` all keys.

In the tutor prompt (not a Neovim pane): `Enter` sends, `Shift+Enter` inserts a newline, `Up` / `Down` walk prompt history when the caret is on the first / last line, `/` at column 0 opens the slash menu, `Tab` completes it, `Ctrl+PageUp` / `Ctrl+PageDown` scroll the log. `Esc` stops a running stream; if nothing is streaming it returns focus to ANSWER.md. The prompt text is never cleared by `Esc`.

In DOM panes (Goals, Today, card preview, tutor log when focused): `j` / `k` move, `Enter` or `l` drills in, `h` or `Backspace` goes back, `gg` / `G` jump to ends, `/` filters, `1`–`4` grade when a grade is pending.

Also expose every action to Neovim as a user command (for example `:Forge next`), so the user can add normal-mode mappings in a minimal vimrc without the app reserving more keys.

Known risks: `Alt+Space` was avoided because GNOME uses it for the window menu (my knowledge, not sourced). Window managers that use `Alt` as their modifier (i3, sway with Mod1) will swallow this whole layer, so the modifier must be configurable to `Super` or `Ctrl+Alt`.

## Status line

One global line, 24px, `--bg-app`, `--text-meta`, `--text-2`, tabular numbers. Neovim's own statusline is turned off (`laststatus=0`) in embedded panes. Left to right:

1. Vim mode of the focused editor pane as a word (`NORMAL`, `INSERT`, `VISUAL`), or the pane name for DOM panes. Text only, no coloured block.
2. File name and modified dot, then `line:col`.
3. Pending-key display (the keys typed so far in a chord, Vim's or the app's).
4. Flexible gap. Transient messages appear here for 4 s, then clear. Errors stay until dismissed.
5. Tutor state: `idle`, `thinking`, `streaming 12s`, `stopped`, `error`.
6. Cards: `E2 W1` diagnostic counts when the Cards buffer has any.
7. Due count and done count for today: `due 14 · done 9`.
8. Sync state: `synced`, `3 unpushed`, `sync failed`.
9. `ZOOM` when zoomed.

Colour is used only for error counts, a failed sync and a tutor error (all `--diag-error`, each with a word beside it).

## Motion

| Token | Value | Use |
|---|---|---|
| `--dur-0` | 0 ms | pane focus, pane open/close, zoom, grid updates |
| `--dur-1` | 80 ms | hover and selection colour, overlay exit |
| `--dur-2` | 120 ms | overlay enter (opacity plus 4px rise) |
| `--dur-3` | 200 ms | toast enter, which-key delay |
| `--ease-out` | `cubic-bezier(0.2, 0, 0, 1)` | all enters |
| `--ease-in` | `cubic-bezier(0.4, 0, 1, 1)` | all exits |

- Nothing animates for longer than 200 ms. Nothing loops except the cursor blink and the "thinking" indicator.
- Pane resizes are instant, because each one triggers a Neovim grid resize and redraw.
- No cursor movement animation in the first version.
- Reduced motion (media query or the in-app setting): overlays use an 80 ms opacity fade with no movement, the cursor does not blink, and the thinking indicator becomes the static word `thinking`.

## Streaming tutor output

1. **No focus changes.** Starting, finishing, stopping or failing a stream never moves focus or the editor cursor.
2. **Batching.** Buffer incoming text and flush once per animation frame.
3. **Append-only DOM.** Completed blocks are never re-rendered. Only the last open block is updated.
4. **Markdown.** Parse incrementally. Show inline text as it arrives; hold back an unclosed inline marker (`*`, `` ` ``, `[`) until it closes or the line ends, so raw syntax does not flash.
5. **Code blocks.** On an opening fence, create the block immediately on `--bg-raised` in mono and stream plain text into it. Apply syntax highlighting once, when the fence closes.
6. **Sanitise.** Treat model output as untrusted. Render only an allow-list of elements. Links open in the system browser after a confirm.
7. **Scroll.** Follow the bottom while the gap is 60px or less. Any upward scroll stops following. Returning to the bottom resumes. A new stream resets to following. While not following, show a "Jump to latest" control with the `G` key hint.
8. **Indicators.** If no token arrives within 300 ms, show `thinking` in the log and status line. While streaming, show a non-blinking block at the end of the text.
9. **Stop.** `Esc` in the prompt or `Alt+.` anywhere. Discard buffered text, mark the message `stopped`, and offer Retry.
10. **Queue.** A message sent while streaming is queued and shown above the prompt as editable and removable. It sends when the stream ends.
11. **Verdict.** The tutor's suggested grade is rendered once, after the stream completes, as a chip in the grade bar. It is never coloured mid-stream.
12. **Grade bar.** Four buttons labelled `1 Fail`, `2 Partial`, `3 Pass`, `4 Easy`, each with the next interval under it and the suggestion outlined in `--focus-ring`. The user's key press is the grade of record; for code answers the bar reads "Your call" instead of a suggestion when the tutor cannot verify.
13. **Errors.** Inline in the log at the point of failure, in plain words with the cause (no key set, network, rate limit) and the fix. The prompt text and any queued message are kept.
14. **Accessibility.** The log is `role="log"`, `aria-live="polite"`, `aria-atomic="false"`. The streaming block marker is `aria-hidden`.
15. **Width.** Prose in the log is capped at 68ch and left-aligned. User messages are shown as a single `--text-2` line prefixed with `›`, not as chat bubbles.

## Today tracker

Components, top to bottom, in one scrolling column with 16px gaps:

1. **Header row.** Date, and a one-line state sentence: "14 due, about 18 min" or "Nothing due. Next card tomorrow."
2. **Start control.** Primary button "Start review" with the `Alt+r` hint. Hidden when nothing is due.
3. **Due queue.** A list grouped by goal. Each row: goal name, due count, overdue count if any, estimated minutes. Rows are interleaved across goals when review starts; a caption says so. `Enter` starts a review limited to that goal.
4. **Stat row.** Four figures in `--text-stat` with `--text-meta` labels: reviews done today, minutes today, 30-day retention as a percentage against the target retention, and days studied in the last 30.
5. **Streak line.** One line of `--text-ui`: "Studied 12 days running (1 rest day used)". Rule: a day counts when at least one recall attempt was graded; one missed day in any rolling 7 does not break the run.
6. **Heatmap.** 26 weeks, columns are weeks, rows are weekdays, 12px cells with a 3px gap, month labels above, `Mon`/`Wed`/`Fri` labels at left. Colour encodes graded recall attempts per day in five fixed bins: 0, 1–9, 10–24, 25–49, 50+. Future days are outlined in `--border-subtle` with no fill; days with zero use `--heat-0`. Today has a 1px `--text-2` outline. `h/j/k/l` move a cell cursor and a line under the grid reads the date, attempts, minutes and retention for that day. A legend shows the five bins with their ranges.
7. **Retention by goal.** A compact list: goal name, 30-day retention as a number, and a 60px horizontal bar. Sorted lowest first.
8. **Grade mix.** Today's counts for fail / partial / pass / easy as four numbers with their grade words. If "partial" exceeds 25% of the last 100 grades, show a one-line note explaining what the scheduler takes partial to mean.
9. **Empty state** (no history at all): "No reviews yet. `Alt+n` starts the next section; `Alt+c` makes your first card."

The day boundary is local time with a configurable rollover hour, default 04:00, so a late session counts for the day it started.

## Goals pane

Two levels in one pane, list then detail, with a breadcrumb line.

List level:

1. **Filter bar.** Segments `Active`, `Mastered`, `All` with counts; `/` focuses a text filter; tag chips narrow by tag.
2. **Goal rows** (24px). Each: state glyph plus word (`active` / `mastered`), goal title, tags in `--text-3`, card count, due count, mean recall probability as a number, and a 48px mastery bar.
3. **Sort control.** By due first (default), lowest recall, or recently studied.
4. **Footer summary.** "7 active, 12 mastered, 214 cards".
5. **Empty state.** "No goals yet. `/drill goals` in the tutor creates them from MASTERY.md."

Detail level (`Enter` on a goal):

1. **Goal header.** Title, state, tags, date created, date mastered if any, and the mastery rule in words ("mastered when every card is above 90% recall and has two passes at least 7 days apart").
2. **Actions row** with key hints: Drill this goal, Mark mastered / reopen, Edit tags, Open source section in MASTERY.md.
3. **Card list.** Each row: first line of the card front as plain text, recall probability now as a percentage, next due as a relative date ("in 3 d", "overdue 2 d"), last grade as its word, lapse count. Sorted by lowest recall first. Overdue rows carry the word `overdue`, not just a colour.
4. **Card peek.** `Enter` or `l` on a card shows the rendered front and back in the lower half of the pane; `e` opens it in the Cards editor; `h` returns to the list.
5. **History strip.** The last 20 grades for the selected card as a row of digits `1`–`4` in their grade colours.

## Cards pane rules

- **Format.** One buffer holds many cards. A card starts at `## Front` and ends before the next `## Front`. `## Back` is required. Tags and the goal go on an optional `tags:` line above `## Front`.
- **Preview.** Shows the card under the cursor, front above back with a 1px `--border` rule between them, at `--text-read`, on a 6px-radius `--bg-raised` card capped at 68ch. Fenced code renders highlighted in `--text-code`. The preview updates 150 ms after the last change.
- **Lint.** Errors block sending; warnings do not. Errors: missing `## Back`, empty front or back, unclosed fence. Warnings: fence without a language, front longer than 240 characters, back longer than 600 characters, front that is answerable yes/no, more than one question mark in the front, duplicate front.
- **Diagnostics display.** A 2-cell sign column glyph (`E`, `W`, `I`) and an underline on the range in the grid, the message at the end of the line in `--text-3`, and the same items in the diagnostics strip. Diagnostics for the card being edited appear when the cursor leaves the card or on save.
- **Send.** `Alt+Enter` sends the current card; the header shows `sent` with a timestamp. A card with errors is not sent, and the first error is focused.

## Open questions

1. **What "Partial" maps to.** Anki's manual says a partly right answer should be Again, and FSRS counts Hard as a pass. Either define Partial as "right, but slow or hinted" (maps to Hard) and have the tutor suggest Fail for incomplete answers, or map Partial to Again with a shorter relearning step.
2. **Tutor prompt editing model.** Specified here as a plain text input. A Neovim-backed prompt would be consistent but makes `Enter` and `Esc` ambiguous.
3. **Neovim command line and messages.** Either let Neovim draw them in the grid (simplest) or externalise them (`ext_cmdline`, `ext_messages`) and draw them in the status line.
4. **Canvas versus DOM grid.** No WebKitGTK benchmark exists that I could find; needs a prototype.
5. **Modifier choice.** `Alt` collides with some tiling window managers. Confirm the user's window manager.
6. **Accent colour.** Blue was chosen to stay clear of the four grade hues. An ember accent would suit the project name but sits too close to "partial" and "warn".
7. **Reduced-motion and colour-scheme detection.** Unverified whether the webview receives the desktop preferences; the spec assumes in-app settings as the fallback.
