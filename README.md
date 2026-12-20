# Mr. Forge Fire

<img src="assets/logo.png" width="96" alt="Mr. Forge Fire logo">

A desktop app for studying by recall. You write the questions you want to be
able to answer, the app asks them back on a spaced schedule, you answer in a
Vim editor, and a tutor checks the answer against the chapter text. It never
supplies the answer.

## Install

```sh
scripts/package.sh                      # builds dist/mr-forge-fire-linux-x86_64.tar.gz
tar -xzf dist/mr-forge-fire-linux-x86_64.tar.gz && mr-forge-fire/install.sh
```

Or, once a release is published, without building:

```sh
cargo binstall --git https://github.com/j-barnak/mr_forge_tutor mr_forge_fire
```

That installs the app alone and uses the `nvim` on your PATH (0.10 or newer).

The first start adds Mr. Forge Fire, with its icon, to your app launcher (rofi,
GNOME, wofi and the like); `mr_forge_fire install-launcher` does it without
opening the app.

The bundle carries the app, its fonts and its own Neovim. The only things it
expects from the system are WebKitGTK (present on GNOME desktops) and, for
sync, `git`.

## First run

- `/mastery <title>` starts a chapter beside your book: the topics editor above, a command line below. `Enter` starts the next bullet. `Alt+w` keeps it as work in progress, `Alt+f` finishes it and puts its topics into rotation. The same command with part of an existing name reopens that chapter to refine or add to it.
- `/drill` asks a topic; `/drill-code` adds a small program you write and run yourself, reviewed in words only.
- `/vimrc` edits your Vim settings in the app; saving applies them to every editor.
- `/history` lists earlier versions of a chapter's topics and brings one back.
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

**Study**
- `/next`: this chapter, in order
- `/drill [chapter or tag]`: mixed, spaced
- `/drill-code [chapter or tag]`: answer, then write code
- `/review`: what is due
- Answer, `Alt+Enter`, grade

**Refine a chapter**
- `Alt+m`: edit topics and text, `:w` saves
- `/history`: bring back an earlier version
- `/tag OS::OSTEP::IO`: file it in the tree

**Anki**
1. `Alt+c`: card from the current question
2. `Alt+a`: tutor suggests Front and Back
3. `Alt+v`: vet
4. `/send`

**Another computer**
1. `cargo binstall --git https://github.com/j-barnak/mr_forge_tutor mr_forge_fire`
2. `/remote <your private repo URL>`
3. Sync is automatic from then on: at start, after each change, and every two minutes

## Keys

The app takes only `Alt+<key>` and `Ctrl+Shift+P`; everything else goes to Vim.

| Key | Does |
|---|---|
| `Alt+m` | switch between studying (answer sheet and tutor) and editing (topics beside the chapter text) |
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
| `Alt+.` | stop the tutor |

Your Vim settings live in a small vimrc of your own (`:Forge <command>` runs any
app command from a mapping).

## Two modes

**Studying** shows only the answer sheet and the tutor, so nothing on screen
gives an answer away. **Editing** (`Alt+m`, `/mastery`, `/text`) shows your
topics beside the chapter text they are checked against, with the command line
underneath. `/mastery <title>` starts a new chapter there. Asking a question
(`/next`, `/drill`) always returns to studying.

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

## Development

```sh
cargo run                    # the app
cargo test -p forge-core     # scheduling, parsing, sync, import
tests/e2e/run.sh             # drives the real app headless (needs sway and grim)
mr_forge_fire check-tutor    # one live round against the API with your stored key
```
