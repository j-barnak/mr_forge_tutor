# Mr. Forge Fire

<img src="assets/logo.png" width="96" alt="Mr. Forge Fire logo">

A desktop app for studying by recall. You write the questions you want to be
able to answer, the app asks them back on a spaced schedule, you answer in a
Vim editor, and a tutor checks the answer against the chapter text. It never
supplies the answer.

## Install and sync

### Linux

1. Install `cargo binstall`, once per computer:

   ```sh
   cargo install cargo-binstall
   ```

2. Install the app (the same command updates it):

   ```sh
   cargo binstall --git https://github.com/j-barnak/mr_forge_tutor mr_forge_fire
   ```

To build the bundle yourself instead:

```sh
scripts/package.sh                      # builds dist/mr-forge-fire-linux-x86_64.tar.gz
tar -xzf dist/mr-forge-fire-linux-x86_64.tar.gz && mr-forge-fire/install.sh
```

`cargo binstall` installs the app alone and uses the `nvim` on your PATH (0.10 or newer).

The first start adds Mr. Forge Fire, with its icon, to your app launcher (rofi,
GNOME, wofi and the like); `mr_forge_fire install-launcher` does it without
opening the app.

The bundle carries the app, its fonts and its own Neovim. The only things it
expects from the system are WebKitGTK (present on GNOME desktops) and, for
sync, `git`.

### Ubuntu 22.04, 24.04, 26.04

One line installs the system libraries, the app with its own Neovim, and the
launcher entry and icon, natively for your user (i3 or sway, X11 or Wayland).
Use the script named for your release:

```sh
wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/Install2204.sh | bash   # Ubuntu 22.04
wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/Install2404.sh | bash   # Ubuntu 24.04
wget -qO- https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/Install2604.sh | bash   # Ubuntu 26.04
```

Running it again updates to the latest release. Every install and uninstall
script is in the `install` folder; the three Ubuntu ones share `install/ubuntu.sh`,
which does the work. From a checkout:

```sh
install/Install2404.sh                 # install, or update
install/Install2404.sh --check         # check an install
install/Uninstall2404.sh               # take it off again
```

An install or update never touches your study data, settings, Vim settings or
API key. If the app was installed with `cargo binstall` before, that copy is
left where it is; the launcher opens the newly installed one, on the same data.

### macOS 11 and later (Apple Silicon)

```sh
curl -fsSL https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/InstallMacAll.sh | bash
```

That downloads the latest release, checks it starts on your Mac, puts
`MrForgeFire.app` in Applications and clears the download quarantine (the app
is ad-hoc signed, not notarized). Running it again updates. From a checkout,
`install/InstallMacAll.sh --build` builds it for the Mac you are on, Intel included.

### Windows 10 and 11 (64-bit)

Download [MrForgeFire.msi](https://github.com/j-barnak/mr_forge_tutor/releases/latest/download/MrForgeFire.msi)
and double-click it. That is the whole install: no administrator prompt, the app
with its own Neovim, and a Start Menu entry. Opening a newer one updates; the
app also updates itself. To take it off: Settings > Apps > Mr. Forge Fire >
Uninstall.

The installer is not signed, so Windows may show "Windows protected your PC" the
first time: choose More info, then Run anyway. Windows 11 already has the part
that draws the app (the WebView2 Runtime); on Windows 10 the installer tells you
if it is missing. Sync between computers needs
[Git for Windows](https://git-scm.com/download/win) (`winget install Git.Git`).

The same without a click, in PowerShell or the Command Prompt:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/InstallWindows.ps1 | iex"
```

From a checkout:

```powershell
install\InstallWindows.ps1             # install, or update
install\InstallWindows.ps1 -Check      # check an install
install\UninstallWindows.ps1           # take it off again
```

### Uninstall

Each install has its way back, and each is safe to run twice. None of them
touches your study data, settings, Vim settings or API key; installing again
picks them up.

```sh
install/Uninstall2204.sh    # or Uninstall2404.sh, Uninstall2604.sh; also work as a wget one-liner
install/UninstallMacAll.sh  # macOS (or drag the app to the Trash)
install\UninstallWindows.ps1   # Windows (in PowerShell)
mr_forge_fire uninstall-launcher && cargo uninstall mr_forge_fire    # cargo binstall
```

The bundle carries the app, its fonts and its own Neovim. The only things it
expects from the system are WebKitGTK (present on GNOME desktops) and, for
sync, `git`.

### macOS (Apple Silicon)

1. Download `mr-forge-fire-macos-arm64.zip` from the
   [latest release](https://github.com/j-barnak/mr_forge_tutor/releases), unzip
   it, and drag `MrForgeFire.app` to your Applications folder.

2. The app is ad-hoc signed, not notarized, so the first launch needs one of:
   right-click the app and choose **Open**, or clear the download quarantine:

   ```sh
   xattr -dr com.apple.quarantine /Applications/MrForgeFire.app
   ```

To build the bundle yourself instead:

```sh
scripts/package-macos.sh                # builds dist/MrForgeFire.app and the zip
open dist/MrForgeFire.app
```

### Uninstall

Each way of installing has its way back. None of them touches your study data,
settings or API key; installing again picks them up.

```sh
install/Uninstall2404.sh                                             # Ubuntu (the script named for your release)
~/.local/share/mr-forge-fire-app/uninstall.sh                        # Linux bundle (install.sh)
mr_forge_fire uninstall-launcher && cargo uninstall mr_forge_fire    # cargo binstall
/Applications/MrForgeFire.app/Contents/Resources/uninstall.sh        # macOS (or drag the app to the Trash)
```

The bundle carries the app, its fonts and its own Neovim, so nothing but `git`
(for sync) is expected from the system. Your data lives in
`~/Library/Application Support/mr_forge_fire`.

### Link your progress (both platforms)

Start the app and, once per computer, link your progress:

```
/remote https://github.com/j-barnak/mr-forge-fire-progress.git
```

That repository is private: git asks for your GitHub sign-in the first time.

From then on it syncs by itself at start, after each change and every two minutes. `/sync` does it on demand, and
`mr_forge_fire sync` does it without opening the app.

## First run

- `/mastery <title>` starts a chapter beside your book: the topics editor above, a command line below. `Enter` starts the next bullet. `Alt+w` keeps it as work in progress, `Alt+f` finishes it and puts its topics into rotation. The same command with part of an existing name reopens that chapter to refine or add to it.
- `/drill` asks a topic; `/drill-code` adds a small program you write and run yourself, reviewed in words only.
- `/vimrc` edits your Vim settings in the app; saving applies them to every editor.
- `/history` lists every saved version of a chapter, topics and text, and brings one back. `/verify` checks that nothing is lost.
- `/import` brings a BookDojo folder over: chapters, topics, review history.
- `/key` stores your Anthropic API key in the OS keyring. Without it the app works self-graded.
- `/remote <git url>` syncs progress to a private repository. On another computer, install the app and give it the same command.
- `/help` lists every command. `Alt+;` shows the one-key actions. `Ctrl+Shift+P` opens the palette.

## Workflows

**Add a chapter**
1. `/mastery <title>`
2. Copy the chapter, `/paste`
3. Write topics as bullets on the left
4. `/done`

A new chapter is **work in progress** however it was made (`/new`, `/mastery <title>`,
`/text <title>`, `a` on the chapter list): it is marked `WIP`, listed under
*In progress* at the top of the chapter list, and its topics are not asked.
Only `/done` (`Alt+f`) finishes it; saving, `:wq` and switching chapters never do.
`/wip` takes a finished chapter back out while you rework it.

**Study**
- `/next`: this chapter, in order
- `/drill [chapter or tag]`: mixed, spaced
- `/drill-code [chapter or tag]`: answer, then write code
- `/review`: what is due
- Answer, `Alt+Enter`, grade
- Any of these while a question is open switches to it: the open question is set
  aside without a grade (what you had written is shown once more); an answer the
  tutor has already read takes its suggested grade, and `/undo` takes that back
- `/stop` (`/exit`, `Alt+.`) leaves whatever is open
- `/here` (`Alt+?`): what you can do right now, from where you are

**Refine a chapter**
- `Alt+m` or `/mastery`: edit the topics; `/excerpt`: edit the chapter text; `:w` saves
- `/history`: bring back an earlier version
- `/tag OS::OSTEP::IO`: file it in the tree
- `/tag +exam`: add a label to the chapter without moving it (`t` on a chapter in the list does the same); `/tag -exam` takes it off; `/drill exam` drills everything with that label; `/tags` lists them

**Books and sections** (on Home, `Alt+0`; right-click a row for the same as a menu)
- `B`: new book · `s`: new section in it · `a`: new chapter there
- `Enter`: open · `e`: edit · `q`: quiz everything in the book or section
- `m`: move (then pick where, `Enter`) · drag a row onto a book, or between rows to order
- `r`: rename · `u`: take the last move back
- `d`: delete a chapter, at once; `u` or `/undo` takes it back, `/removed` brings it back whole at any time
- The first row continues the chapter you were in; `r`, `m`, `d` work on it too

**Never lose anything**
- Every save of topics or text is kept for good, on every computer that syncs
- `/history`: the versions of this chapter; `/history <number>` brings one back
- `/verify`: checks every chapter and every kept version, and says so in plain words, chapter by chapter (it changes nothing)
- A file that goes missing or empty is put back from the last version, at start and after each sync
- One backup archive a day, apart from the data folder and from sync

**Several computers, different versions**
- Update all your computers when you can; until then an older copy still studies and saves
- History written by a newer version is kept and said so ("Update to see it"), never called damage
- While it is there, the older copy leaves books, sections and moves alone
- Each history record carries a checksum, so real damage is told apart and counted in `/verify`
- Your Vim settings sync like everything else; changed on two computers, yours stay in use and the other's are put underneath, commented out
- Per-computer things (unsaved text, the open chapter) never sync, on Linux or macOS

**Anki**
1. `Alt+c`: card from the current question
2. `Alt+a`: tutor suggests Front and Back
3. `Alt+v`: vet
4. `/send`

**Another computer**
1. `cargo binstall --git https://github.com/j-barnak/mr_forge_tutor mr_forge_fire`
2. `/remote https://github.com/j-barnak/mr-forge-fire-progress.git`
3. Sync is automatic from then on: at start, right after each `:w` (in the background, the editor never waits), after each change, and every two minutes

**To do**
- `/update`: look for a newer version and install it for the next start. The app also does this by itself when it starts; `/set auto-update false` turns that off. From a terminal: `mr_forge_fire update`
- `/todo` (`Alt+9`): your list in a pane; `/todo read chapter 5` adds an item from anywhere
- `Enter` ticks or unticks a line, `o` starts the next item, `:w` saves and syncs, `:q` closes the pane
- Changed on two computers, the two lists become one: every item of both, and anything ticked on either is ticked

**Confusions**
- `/confusions` (`Alt+8`): what confuses you about the open chapter, in a pane of its own beside the work. Each chapter has its own list
- `/confusions why does the walk happen twice` writes one down from anywhere in the chapter. In the pane, write as much under it as you like: more lines, code, anything
- A chapter with open confusions carries a filled `N CONFUSIONS` mark on the chapter list, apart from `WIP`, and the count sits in the Topics header
- The tutor is told the open ones. When it asks, it aims the question so that a good answer has to face them; it does not explain them. When it grades, it points you to the part of the chapter text that deals with one, or says the text does not settle it. It never gives links or outside material
- `/resolve 2 <what settles it>` settles one in your own words; a bare tick is not enough. The words are kept under it, and it becomes a topic of the chapter so it is asked again later (delete that line in Topics if you would rather not)
- `/park 2` sets one aside without settling it: still listed, no longer counted or sent to the tutor. `/reopen 2` brings it back
- In the pane, `Enter` moves the confusion under the cursor one step on: open, settled, parked, open. One settled this way becomes a topic when you save, just as with `/resolve`; write what settled it under it if you like. `:w` saves and syncs, `:q` closes the pane
- `/done` still finishes a chapter with confusions open, and says so
- Changed on two computers, the two lists become one: every confusion of both, every line under each, and each as far along as either had it

**Schedule fitted to you**
- `/fit check`: how well the schedule's predictions match what you actually recalled
- `/fit`: once you have 300 reviews that came a day or more apart, fits the schedule to your own
  history; it is adopted only if it predicts reviews it has not seen better than the standard one
- `/fit standard`: back to the standard schedule. Nothing in your history changes either way

**The tutor on your topics**
- `/links`: suggests which topics build on which and which are easily confused; `/links take` writes them as tags
- `/steps`: breaks the topic you just missed into smaller questions (never answers); `/steps take` puts them in front of it

**Back up**
- `/export`: one archive in Downloads
- New computer without sync: `mr_forge_fire restore <file>`

**Vim**
- `:w` saves, `:q` closes the pane, `:wq` both
- Closing by habit is safe: `:q`, `:q!`, `:qa`, `:wqa`, `:x`, `ZZ`, `ZQ`, `Ctrl+w c` close a side pane or go back from
  editing to studying; in a study pane they save, close nothing and say so. No way of quitting loses a pane or its text
- `:next`, `:drill`, `:done`, `:text` … app commands at Vim's `:` line
- `y` copies to the system clipboard, `p` pastes what you copied; `d` and `c` leave the clipboard alone
- `/vimrc`: your own settings
- One text per pane: a split, a tab, help, a terminal or `q:` closes itself, and saving never depends on what Vim is showing
- Prompt: `Up`/`Down` history, `Ctrl+w` word, `Ctrl+u` line, `Tab` completes

## Topics that build on each other

Optional. In a chapter's topics, a topic can be named, say what it comes after,
and say what it is easily confused with:

```
- What does a page table map? #name::page-table
- Why does a TLB make translation fast? #after::page-table
- Paging or segmentation: which uses fixed sizes? #like::memory-split
```

- A new topic is not asked until what it comes after has been recalled.
- Recalling a topic counts as part of a review of what it builds on, so those
  come due later; a topic missed twice gets no such credit.
- Topics marked alike are never begun on the same day or asked back to back.
- `/drill all` does not say which chapter a question is from until you answer.
- The grades are Again, Hard, Good, Easy (`1`–`4` or the buttons); `/undo`
  takes the last grade back. A right answer far slower than your usual is
  suggested as Hard.

Topics without these tags behave exactly as before.

## Keys

The app takes only `Alt+<key>` and `Ctrl+Shift+P`; everything else goes to Vim.

| Key | Does |
|---|---|
| `Alt+m` | switch between studying (answer sheet and tutor) and editing (topics, or the chapter text, above the tutor) |
| `Alt+1` `Alt+2` `Alt+3` | Topics (enters editing), Answer (enters studying), Tutor prompt |
| `Tab` at the prompt | complete a command, a chapter or a tag; again for the next match |
| `Alt+4` … `Alt+7` | Excerpt, Anki, Goals, Today (`Alt+5` again: card list ↔ editor) |
| `Alt+h` `j` `k` `l`, `Alt+o` | move between panes, back to the last one |
| `Alt+Shift+h` `j` `k` `l` | resize (dividers also drag) |
| `Alt+z`, `Alt+q` | zoom the pane, close the side pane |
| `Alt+Enter` | submit the answer, or send the vetted card to Anki |
| `Alt+n` `d` `r` `t` | next, drill, review, today |
| `Alt+c` `Alt+a` `Alt+v` | card from the topic under the cursor, ask the tutor for a Front and Back, vet the card |
| `Alt+g` then `1`–`4` | grade from any pane |
| `Alt+;` | leader: which-key strip |
| `Alt+.` | stop the tutor, or leave the open question |
| `Alt+?` | what you can do here |
| `Alt+8` | the chapter's confusions |
| `Alt+9` | the to-do list |

Your Vim settings live in a small vimrc of your own (`:Forge <command>` runs any
app command from a mapping).

## Two modes

**Studying** shows only the answer sheet and the tutor, so nothing on screen
gives an answer away. **Editing** is two panes too: what you write on top, the
tutor below. `/mastery` (`Alt+m`) puts your topics on top, `/excerpt` (or
`/text`) the chapter text they are checked against; `Ctrl+h` and `Ctrl+l` switch
between the two. `/mastery <title>` starts a new chapter there. Asking a
question (`/next`, `/drill`) always returns to studying.

A chapter is its text and its topics, together. The tutor can only check a
topic against the text it came from, so a chapter without text is never asked
(`/next`, `/drill`, `/drill-code`, `/review` and goals all leave it out) and
cannot be finished: `/done` needs the text and at least one topic. The Chapters
pane says which half is missing. `/paste` puts the clipboard in as the chapter
text, `/history` brings back an earlier version of both halves, and the pair is
synced, imported and checked at start as one.

## Anki cards

`Alt+c` on a topic turns it into a card and opens the Anki pane. You write it, or
`Alt+a` has the tutor suggest a Front and a Back from the chapter text; the
suggestion is shown beside your card and nothing changes until you take it.
Every card is read and vetted (`Alt+v`) before it can be sent, and any later
change means vetting it again. `Alt+Enter` sends it to the Anki running on this
computer through the AnkiConnect add-on (code `2055492159`); `/send all` sends
everything vetted. Cards are only ever added or updated: nothing is deleted
from Anki and its schedule is never touched.

Code in a card reaches Anki exactly as written: a fenced block is shown in a
monospaced font on a dark panel, with its indentation, blank lines and syntax
colours; `inline code` is monospaced too. A card is in Anki once: each send is
read back and compared, and a send that was cut short is taken up again
instead of adding a second note. A note you made yourself is never changed.

## Development

```sh
cargo run                    # the app
cargo test -p forge-core     # scheduling, parsing, sync, import; random sequences of book and chapter changes
cargo clippy --workspace --all-targets   # clippy's all, pedantic, nursery and cargo sets, as errors
tests/robust.sh              # full disk, kill -9 in the middle of a save
tests/e2e/run.sh             # drives the real app headless (needs sway and grim)
QUICK=1 tests/e2e/run.sh     # without the deep lanes
```

History fixtures in `crates/forge-core/tests/fixtures` were written by the
released versions themselves; `cargo run -p forge-core --example log_fixture`
at a tag makes one, or reads this version's history with that release.

The deep lanes run beside the rest, each in its own window: every state an
editor can be left in against every operation, every pair of pane actions, and
seeded random walks over all of it. A failed walk replays exactly:

```sh
FUZZ_SEEDS="7" FUZZ_STEPS=2000 DEEP_ONLY=1 tests/e2e/run.sh
mr_forge_fire check-tutor    # one live round against the API with your stored key
```
