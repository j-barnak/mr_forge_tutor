"""Assertions over what the end-to-end flow saw, and over what it left on disk."""
import glob, json, os, re, subprocess, sys

ROOT = sys.argv[1]
W = os.path.join(ROOT, "a")
steps = {}
try:
    for line in open(os.path.join(W, "report.jsonl")):
        r = json.loads(line)
        steps[r["step"]] = r
except FileNotFoundError:
    pass
failed = []
count = 0


def read(*parts):
    try:
        return open(os.path.join(ROOT, *parts), errors="replace").read()
    except FileNotFoundError:
        return ""


def jl(path):
    """Records of a log file. A torn record (one check tears one on purpose) is skipped, as the app does."""
    out = []
    for line in open(path, errors="replace"):
        try:
            out.append(json.loads(line))
        except ValueError:
            pass
    return out


def versions(data, name, note=None):
    """Texts kept in the history of versions under `data` for `name` (optionally with a note)."""
    out = []
    for f in glob.glob(os.path.join(data, "history", "*.jsonl")):
        for e in jl(f):
            if e.get("name") == name and (note is None or e.get("note") == note):
                try:
                    out.append(open(os.path.join(data, "history", "texts", e["hash"])).read())
                except FileNotFoundError:
                    pass
    return out


FIRST, FIRST_TEXT = "comparch-14-2-transistors/D1", "semi conductor"


def check(name, ok, detail=""):
    global count
    count += 1
    if not ok:
        failed.append(f"{name}: {str(detail)[:900 if name.startswith('deep-') else 300]}")


def step(name):
    if name not in steps:
        check(f"{name} reached", False, "the flow stopped before this step")
        return None
    return steps[name]


def log(r):
    return "\n".join(r["log"])


if (r := step("start")):
    check("the app opens on the Home page: the chapters above the tutor and nothing else", r["shown"] == ["Chapters", "Tutor"] and "home" in r["layout"] and r["panes"] == 2, (r["shown"], r["layout"]))
    check("chapter restored and shown by title, not file name", "Lecture 14.2 Computer Architecture" in r["status"] and "comparch-14-2" not in r["status"], r["status"])
    check("no file names in the pane headers", not any(".md" in h for h in r["heads"]), r["heads"])
    check("quiet start: nothing in the log", r["log"] == [], r["log"])
    check("imported topics visible", any("of 24 proven" in h for h in r["heads"]), r["heads"])
    check("topics shown in Neovim without the old tool's boilerplate", "Tags: CS61C" in r["mastery"] and "<!--" not in r["mastery"] and "Mastery goals" not in r["mastery"] and "Why is it called a semi conductor?" in r["mastery"], r["mastery"][:200])
if (r := step("help")):
    check("help lists commands and keys", "/drill goals" in log(r) and "Alt+Enter" in log(r))
if (r := step("asked")):
    check("question focuses the answer editor", r["focus"] == "ed-answer", r["focus"])
    check("question shown above a blank editor", "comparch-14-2-transistors/D" in r["question"] and "?" in r["question"] and "#" not in r["answer"] and r["answer"].replace("~", "").strip() == "", (r["question"], r["answer"][:80]))
    check("question in the log", any(e.startswith("question:") for e in r["log"]))
    check("bar says how to hand in", "Alt+Enter submits" in r["bar"], r["bar"])
if (r := step("answered")):
    check("typing reaches Neovim", "A transistor is a voltage controlled switch." in r["answer"], r["answer"][:300])
if (r := step("submitted")):
    check("submit moves to the prompt", r["focus"] == "prompt", r["focus"])
    check("confidence asked before feedback", "how sure" in r["bar"].lower(), r["bar"])
if (r := step("confidence")):
    check("self-grade bar without a key", "Your call" in r["bar"] and all(w in r["bar"] for w in ("Again", "Hard", "Good", "Easy")), r["bar"])
if (r := step("start")):
    check("Home has the keyboard at start and lists every chapter", r["focus"] == "side-home" and "23 chapters" in r["side"], r["side"][:300])
    check("the full Home page is only the list: no topics preview under it", "Why is it called a semi conductor?" not in r["side"], r["side"][:300])
if (r := step("home-opened")) and (h := step("home-moved")):
    check("Enter on Home opens that chapter on its topics, ready to type", r["focus"] == "ed-mastery" and r["shown"] == ["Topics", "Tutor"] and "MSP430" in r["status"], (r["focus"], r["shown"], r["status"]))
if (r := step("home-filtered")):
    check("Home filter narrows the list", "1 chapter" in r["side"] and "Transistors" in r["side"], r["side"][:200])
if (r := step("home-back")):
    check("back to the first chapter with its text intact", "Lecture 14.2" in r["heads"][0] and "semi conductor" in r["mastery"], r["heads"][0])
if (r := step("switch-away")) and (b := step("home-back")):
    check("Alt+b goes to the previous chapter and says the last one was saved", r["heads"][0] != b["heads"][0] and ("saved" in r["status"] or "Topics:" in r["status"]), (r["heads"][0], r["status"]))
if (r := step("switch-return")):
    check("typing that was never saved by hand is still there after switching away and back", "An unsaved topic typed before switching?" in r["mastery"] and "Lecture 14.2" in r["heads"][0], r["mastery"][-200:])
if (r := step("leader-prefill")):
    check("a leader key that needs a name waits in the prompt", r["input"] == "/new " and r["focus"] == "prompt", (r["input"], r["focus"]))
if (r := step("key-saved")):
    check("key is saved to the keyring and never shown", "saved in the OS keyring" in log(r) and "sk-test" not in json.dumps(r) and "self-graded" not in r["heads"][2], r["heads"][2])
if (r := step("key-cleared")):
    check("key can be removed", "API key removed" in log(r) and "self-graded" in r["heads"][2], r["heads"][2])
if (r := step("confidence")):
    check("grade buttons show what each grade schedules", "1Again" in r["bar"].replace(" ", "").replace("\n", "") and "1 min" in r["bar"] and "5 min" in r["bar"] and "10 min" in r["bar"] and "day" in r["bar"] and "Your call" in r["bar"], r["bar"])
    check("bundled fonts are loaded", r["fonts"] == [True, True], r["fonts"])
    check("question label names the chapter by title, not by id", "Lecture 14.2" in r["question"] and "· drill" in r["question"], r["question"])
if (r := step("whichkey")):
    check("leader shows the which-key strip in groups", all(w in r["which"].upper() for w in ("STUDY", "CARDS", "PANES", "APP")) and "review due" in r["which"], r["which"])
if (r := step("whichkey-ran")):
    check("a leader key runs its action and the strip closes", r["which"] == "" and r["focus"] == "side-today", (r["which"], r["focus"]))
if (r := step("whichkey-cancel")):
    check("Escape closes the strip and does nothing else", r["which"] == "" and r["focus"] == "side-today", (r["which"], r["focus"]))
if (r := step("resized")) and (z := step("zoom")):
    check("keyboard resize changes the pane sizes", r["sizes"] != z["sizes"] and "--h-tutor: 46" in r["sizes"], (z["sizes"], r["sizes"]))
if (r := step("motion-off")):
    check("motion can be turned off", "motion = off" in r["status"], r["status"])
if (r := step("graded")):
    check("grade recorded in the log", any(e.startswith("grade pass:") and "back in 10 min" in e and "pass-day 1 of 2" in e for e in r["log"]), r["log"][-1])
    # The sample carries real dates, so what was already done today depends on the day the suite runs.
    done = lambda r: int(re.search(r"done (\d+)", r["status"]).group(1))
    check("done count went up", done(r) == done(step("start")) + 1, r["status"])
if (r := step("grade-buttons")):
    b = r["buttons"]
    check("grade buttons: Again, Hard, Good, Easy, each with its key and when the topic would come back", len(b) == 4 and [re.sub(r"^\d", "", x.split()[0]) for x in b] == ["Again", "Hard", "Good", "Easy"] and [x[0] for x in b] == ["1", "2", "3", "4"] and all(re.search(r"\d+ (min|h|day|days|wk|mo)$", x) for x in b), b)
    check("grade buttons: a new topic goes through Anki's learning steps (a minute, five, ten) and Easy puts it on days", b and "1 min" in b[0] and "5 min" in b[1] and "10 min" in b[2] and "day" in b[3], b)
if (r := step("undone")) and (g := step("graded")):
    done = lambda r: int(re.search(r"done (\d+)", r["status"]).group(1))
    check("undo grade: /undo takes the grade back and the buttons are up again", "Grade taken back" in r["status"] and len(r["buttons"]) == 4 and r["focus"] == "prompt", (r["status"].replace("\n", " / "), r["buttons"]))
    check("undo grade: the day's count goes back to what it was", done(r) == done(g) - 1, (done(g), done(r)))
    check("undo grade: the buttons offer what they offered the first time", r["buttons"] == step("grade-buttons")["buttons"], (r["buttons"], step("grade-buttons")["buttons"]))
if (r := step("regraded-again")):
    check("undo grade: graded again by key, as a miss this time", r["log"][-1].startswith("grade fail:") and "Again" in r["log"][-1], r["log"][-1])
if (r := step("regraded-good")) and (g := step("graded")):
    check("undo grade: graded again by clicking the Good button", r["log"][-1].startswith("grade pass:") and "Good" in r["log"][-1] and "back in 10 min" in r["log"][-1], r["log"][-1])
    check("undo grade: the count is what one good answer makes it", int(re.search(r"done (\d+)", r["status"]).group(1)) == int(re.search(r"done (\d+)", g["status"]).group(1)), r["status"])
if (r := step("undo-twice")):
    check("undo grade: a second /undo has nothing to take back and says so", "No grade to take back" in r["status"] and len(r.get("buttons", [])) == 0, r["status"].replace("\n", " / "))
    lines = [l for f in glob.glob(os.path.join(ROOT, "a", "data", "log", "*.jsonl")) for l in open(f)]
    check("undo grade: the history keeps every grade and every taking back", sum('"amends"' in l for l in lines) == 3, sum('"amends"' in l for l in lines))
if (r := step("asked2")) and (a := step("asked")):
    check("empty Enter asks the next one", r["question"] and r["question"] != a["question"], r["question"])
if (r := step("blocked")):
    check("asking for another question sets the open one aside, and says so", "set aside without a grade" in log(r) and not any(e.startswith("error") for e in r["log"]), r["log"][-2:])
if (r := step("skipped")):
    check("skip drops the question", "Dropped without a grade" in r["status"] and r["bar"] == "", r["status"])
if (r := step("excerpt")):
    check("excerpt opens beside the answer and is focused", r["panes"] == 3 and r["focus"] == "side-excerpt", (r["panes"], r["focus"]))
    check("excerpt text rendered", "transistor" in r["side"].lower(), r["side"][:100])
    check("looking marks the attempt aided", "aided" in r["question"] and "counts as aided" in log(r), r["question"])
    # The first topic not passed yet: D1, unless the drill that was passed just before happened to be D1.
    drilled = {(steps.get(n) or {}).get("question", "").split(" ")[0] for n in ("asked",)}
    FIRST = next(k for k in ("comparch-14-2-transistors/D1", "comparch-14-2-transistors/D2", "comparch-14-2-transistors/D3") if k not in drilled)
    FIRST_TEXT = {"D1": "semi conductor", "D2": "Which preceded transistors?", "D3": "integrated circuit"}[FIRST.split("/")[1]]
    check("/next asks in the order the topics were written", FIRST + " " in r["question"] and (FIRST_TEXT in r["question"] or FIRST != "comparch-14-2-transistors/D1"), (r["question"], drilled))
    check("commands are not echoed into the log", not any(e.startswith("user:") for e in r["log"]), r["log"])
if (r := step("empty-answer-fail")):
    check("empty answer can be recorded as a miss", any(e.startswith("grade fail:") and "aided" in e and "min" in e for e in r["log"]), r["log"][-1])
if (r := step("goals")):
    check("goals pane focused", r["focus"] == "side-goals", r["focus"])
    check("goals pane lists goals, chapter goals and chapters", all(w in r["side"] for w in ["DRILL GOALS", "CHAPTER GOALS", "CHAPTERS"]), r["side"][:200])
    check("multi-chapter goal scope pools cards", "0/0" not in r["side"], r["side"][:300])
if (r := step("goal-detail")):
    check("goal detail shows the rule and cards", "proven by an unaided pass on 2 different days" in r["side"] and "never asked" in r["side"], r["side"][:300])
if (r := step("goals-mastered")):
    check("mastered filter", "Nothing is mastered yet" in r["side"], r["side"][:200])
if (r := step("today")):
    check("today pane focused", r["focus"] == "side-today", r["focus"])
    check("today shows due load and recall counts", "due, about" in r["side"] and "recalls today · 1 passed" in r["side"], r["side"][:400])
    check("today shows elaboration and retention", "Elaborated after a pass" in r["side"] and "true retention" in r["side"])
if (r := step("tab-first")):
    check("Tab offers every command that fits and fills in what they share", r["input"] == "/drill" and r["slash"][0].startswith("> /drill") and any("/drill-code" in x for x in r["slash"]) and "Tab or" in r["slash"][-1], (r["input"], r["slash"]))
if (r := step("tab-second")):
    check("Tab again takes the first match", r["input"] == "/drill " and r["slash"][0].startswith("> /drill"), (r["input"], r["slash"]))
if (r := step("tab-back")):
    check("Shift+Tab goes back, round to the last match", r["input"] == "/drill goals ", r["input"])
if (r := step("tab-chapter")):
    check("Tab completes a chapter by part of its name", r["input"].startswith("/open ") and "crypto" in r["input"].lower() and len(r["input"]) > len("/open crypto") + 5 and all("chapter" in x for x in r["slash"][:-1]), (r["input"], r["slash"]))
if (r := step("tab-tag")):
    check("Tab completes a tag at any level", r["input"].lower() == "/drill firmware::intel", (r["input"], r["slash"]))
if (r := step("tab-single")):
    check("a single match is finished with a space, ready for what follows", r["input"] == "/history ", r["input"])
if (r := step("mouse-editor")):
    check("mouse: a click in an editor focuses it and puts the cursor there", r["focus"] == "ed-mastery" and r["cursorTop"] == "140px", (r["focus"], r["cursorTop"]))
    before = r["mastery"].split("\n")[0]
    if (w := step("mouse-wheel")):
        check("mouse: the wheel scrolls the editor", w["mastery"].split("\n")[0] != before, (before, w["mastery"].split("\n")[0]))
if (r := step("mouse-log")):
    check("mouse: a click in the tutor's log puts the keyboard at the prompt", r["focus"] == "prompt", r["focus"])
if (r := step("mouse-answer")):
    check("mouse: a click on the answer sheet focuses it", r["focus"] == "ed-answer" and "mastery" not in r["layout"], (r["focus"], r["layout"]))
if (r := step("mouse-head")):
    check("mouse: a click on a pane's header focuses that pane", r["focus"] == "ed-mastery", r["focus"])
if (r := step("card")):
    check("card editor focused", r["focus"] == "ed-cards", r["focus"])
    # The new card is the last one; it starts from the topic the cursor is on or the one asked last.
    new_card = r["cards"].rsplit("---", 1)[-1]
    made_from = (re.search(r"Source: (comparch-14-2-transistors/D\d+)", new_card) or [None, None])[1]
    card_front = " ".join(new_card.split("## Front")[-1].split("## Back")[0].split()).removesuffix(" E")  # the gutter's lint mark on the Back line
    check("card prefilled from the topic", made_from is not None and len(card_front) > 8 and "Tags: cs61c" in new_card, new_card[:300])
    check("lint flags the empty Back", "Back is empty" in r["diags"], r["diags"])
    check("preview shows the Front", card_front[:30] in r["preview"] and ">draft<" in r["preview"], r["preview"][:200])
if (r := step("card-code")):
    check("fenced rust renders highlighted in the preview", "<pre" in r["preview"] and "u8" in r["preview"] and "<span style=" in r["preview"], r["preview"][-400:])
    check("lint clean once the Back has content", "lint clean" in " ".join(r["heads"]), r["heads"])
if (r := step("card-unvetted")):
    check("a card that was not vetted is not sent", "Not sent: vet it first" in r["status"] and "anki:" not in r["cards"].rsplit("---", 1)[-1], r["status"])
if (r := step("card-vetted")):
    check("Alt+v vets the card as it stands", "Vetted" in r["status"] and "<!-- vetted 20" in r["cards"] and ">vetted<" in r["preview"], (r["status"], r["cards"][-200:]))
if (r := step("card-send")):
    check("send reports Anki is not open and the card stays vetted", "Anki is not open" in r["status"] and "stays vetted" in r["status"] and "anki:" not in r["cards"].rsplit("---", 1)[-1], r["status"])
if (r := step("card-edited")):
    check("editing a vetted card puts it back to be vetted", ">to vet<" in r["preview"], r["preview"][-300:])
if (r := step("card-words")):
    check("/card <words> starts a card from the topic containing them", "3 terminals for MOS transistors" in r["cards"] and "Source: comparch-14-2-transistors/D6" in r["cards"] and r["focus"] == "ed-cards", r["cards"][-300:])
if (r := step("card-list")):
    rows = r["cardRows"]
    check("the Anki pane lists every card, grouped by state", r["focus"] == "cards-list" and "list" in r["cardsMode"] and rows[0] == "to vet 2" and "sent 9" in rows and any("3 terminals" in x for x in rows[1:3]) and any(x.startswith("sent What is confusion in cryptography?") for x in rows), rows[:6])
    check("a card row names its chapter and deck", any("Transistors" in x for x in rows[1:3]) and any("BookDojo::Crypto::BlockCiphers" in x for x in rows), rows[:5])
    check("the selected card is shown rendered", ("3 terminals" in r["preview"] or "One more line." in r["preview"]) and ">to vet<" in r["preview"], r["preview"][:200])
    check("the pane is called Anki", any(h.startswith("5 Anki") for h in r["heads"]), r["heads"])
if (r := step("card-chapter")):
    check("c narrows the list to the open chapter's cards", r["cardRows"][0] == "to vet 2" and len(r["cardRows"]) == 3 and "this chapter" in r["side"], r["cardRows"])
if (r := step("vet-walk")):
    check("/vet goes through the cards that wait", "vetting · 2 left" in r["side"] and len(r["cardRows"]) == 3 and r["focus"] == "cards-list" and "2 to vet" in r["status"], (r["cardRows"], r["status"]))
if (r := step("vet-one")):
    check("Enter vets a card and moves to the next", "vetting · 1 left" in r["side"] and "Vetted · 1 left to vet" in r["status"] and r["cardRows"][1].startswith("> "), (r["cardRows"], r["status"]))
if (r := step("vet-done")):
    check("x rejects a card; it is kept and never sent", "Rejected" in r["status"] and "nothing left to vet" in r["status"] and "/send all sends 1" in r["status"] and any(x.startswith("rejected 1") for x in r["cardRows"]) and "vetted 1" in r["cardRows"], (r["cardRows"], r["status"]))
if (r := step("send-all")):
    check("/send all waits for Anki", "Anki is not open" in r["status"], r["status"])
if (r := step("card-opened")):
    check("Enter on a listed card opens it in the editor", r["focus"] == "ed-cards" and "edit" in r["cardsMode"] and "## Front" in r["cards"], (r["focus"], r["cardsMode"]))
if (r := step("card-bullet")):
    check("Alt+c makes a card from the bullet under the cursor", r["focus"] == "ed-cards" and "Is a second bullet started for me?" in r["cards"] and "Source: e2e-chapter/D2" in r["cards"], (r["focus"], r["cards"][-300:]))
if (r := step("new-chapter")):
    check("/mastery <title> opens a new chapter in mastery mode, as work in progress", r["heads"][0].startswith("1 Topics · E2E Chapter") and "work in progress" in r["heads"][0] and r["focus"] == "ed-mastery" and "mastery" in r["layout"] and r["panes"] == 2 and not any(h.startswith("4 Excerpt") for h in r["heads"]), (r["heads"], r["layout"], r["panes"]))
    check("editing is two panes: the topics on top, the tutor below", r["panes"] == 2 and "texting" not in r["layout"] and r["excerptEditor"] == "", (r["panes"], r["layout"]))
    check("template shown and the editor is ready to type", "## Topics" in r["mastery"] and "INSERT" in r["status"], (r["mastery"][:200], r["status"]))
    check("status message is cleared by the next command", "Anki" not in r["status"], r["status"])
if (r := step("mastery-typed")):
    check("Enter on a bullet starts the next bullet", "- What does the e2e check prove? #e2e::flow" in r["mastery"] and "- Is a second bullet started for me?" in r["mastery"] and "- - " not in r["mastery"], r["mastery"][-200:])
    check("autosave wrote the topics without :w", "Is a second bullet started for me?" in open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "MASTERY.md")).read() and "work in progress · 2 topics" in r["heads"][0], r["heads"][0])
if (r := step("new-chapter")):
    check("a new chapter says which half is missing", "needs text" in r["heads"][0], r["heads"][0])
if (r := step("no-text-next")):
    check("no text, no question: /next is refused with the way to add it", "no text yet" in r["log"][-1] and "/text" in r["log"][-1] and r["question"] == "", r["log"][-1])
if (r := step("no-text-drill")):
    check("no text, no drill: nothing is asked and the chapter is named", "No topics to ask" in r["log"][-1] and "E2E Chapter" in r["log"][-1] and r["question"] == "", r["log"][-1])
if (r := step("done-no-text")):
    check("a chapter cannot be finished without its text", "Not finished yet: this chapter has no text" in r["log"][-1] and "work in progress" in r["heads"][0], (r["log"][-1], r["heads"][0]))
if (r := step("pasted")):
    check("/paste puts the clipboard in as the chapter text", "Chapter text set" in r["status"] and "Clipboard chapter text for the e2e check." in open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read() and open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read().startswith("# E2E Chapter") and "needs text" not in r["heads"][0], (r["status"], r["heads"][0]))
if (r := step("paste-asks")):
    check("/paste asks before replacing text that is there", "already has text" in r["log"][-1] and open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read().count("Clipboard chapter text") == 1, r["log"][-1])
if (r := step("text-added")):
    check("/text is two panes: the chapter text on top, the tutor below", r["panes"] == 2 and "texting" in r["layout"] and "Clipboard chapter text" in r["excerptEditor"], (r["panes"], r["layout"], r["excerptEditor"][:80]))
    check("/text puts the cursor in the chapter text and :w saves it", r["focus"] == "ed-excerpt" and "Text saved" in r["status"] and "proves the app works end to end" in open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read(), (r["focus"], r["status"]))
if (r := step("text-emptied")):
    check("emptying a finished chapter's text is refused and the text put back", "A chapter needs its text" in " ".join(r["log"][-2:]) and "proves the app works end to end" in r["excerptEditor"] and "proves the app works end to end" in open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read(), (r["log"][-1], r["excerptEditor"][:120]))
if (r := step("vim-q")):
    check("Vim: :q leaves editing and the app stays open", "mastery" not in r["layout"] and r["panes"] == 2 and r["focus"] == "ed-answer", (r["layout"], r["panes"], r["focus"]))
if (r := step("vim-ex")):
    check("Vim: an app command typed at Vim's : line runs", "mastery" in r["layout"] and r["focus"] == "ed-mastery", (r["layout"], r["focus"]))
if (r := step("prompt-up")) and (c := step("prompt-clear")):
    check("prompt: Up brings back the last command and Ctrl+u clears the line", r["input"].startswith("/") and c["input"] == "", (r["input"], c["input"]))
if (r := step("export")):
    out = glob.glob(os.path.join(W, "exports", "mr-forge-fire-*.tar.gz"))
    import tarfile
    names = tarfile.open(out[0]).getnames() if out else []
    check("/export writes one archive with chapters, history and cards, and nothing else", "Exported" in r["log"][-1] and "chapters/e2e-chapter/EXCERPT.md" in names and "chapters/e2e-chapter/MASTERY.md" in names and any(n.startswith("log/") for n in names) and "CARDS.md" in names and not any(n.startswith((".git", "storage", "ANSWER")) for n in names), (r["log"][-1][:120], len(names)))
if (r := step("wip-not-asked")):
    check("a chapter in progress is not asked", "work in progress" in r["log"][-1] and r["question"] == "", r["log"][-1])
if (r := step("wip-saved")):
    check("Alt+w saves as work in progress", "Kept as work in progress" in r["status"], r["status"])
if (r := step("topic-saved")):
    check("Alt+f finishes the chapter and registers its topics", "Finished · 2 topics in rotation" in r["status"] and "0 of 2 proven" in r["heads"][0], (r["status"], r["heads"][0]))
if (r := step("history")):
    check("earlier versions are listed", "Earlier versions" in r["log"][-1] and "saved" in r["log"][-1] and "2 topics" in r["log"][-1], r["log"][-1])
if (r := step("ctrl-j")):
    check("Ctrl+j from the editor goes to the command line", r["focus"] == "prompt", r["focus"])
if (r := step("ctrl-k")):
    check("Ctrl+k goes back up to the editor", r["focus"] == "ed-mastery", r["focus"])
if (r := step("ctrl-l")):
    check("Ctrl+l moves from the topics to the chapter text", r["focus"] == "ed-excerpt", r["focus"])
if (r := step("ctrl-h")):
    check("Ctrl+h moves back to the topics", r["focus"] == "ed-mastery", r["focus"])
if (r := step("ctrl-h-insert")):
    check("in insert mode Ctrl+h stays Vim's", r["focus"] == "ed-mastery" and "- abc" in r["mastery"] and "- abcd" not in r["mastery"], r["mastery"][-120:])
if (r := step("vimrc")):
    check("/vimrc opens the Vim settings in a pane", r["focus"] == "ed-vimrc" and "Your Vim settings" in r["vimrc"], (r["focus"], r["vimrc"][:80]))
if (r := step("vimrc-applied")):
    check("saving the Vim settings applies them to open editors at once", "applied to every editor" in r["status"] and any(l.strip().startswith("1 ") for l in r["mastery"].split("\n")[:1]), (r["status"], r["mastery"][:60]))
if (r := step("vimrc-broken")):
    check("a mistake in the Vim settings is reported, not fatal", "Vim settings have a mistake" in r["log"][-1] and "## Topics" in r["mastery"], r["log"][-1][:200])
if (r := step("vimrc-fixed")):
    check("fixing the Vim settings clears the problem", "applied to every editor" in r["status"] and not r["mastery"].lstrip().startswith("1 "), (r["status"], r["mastery"][:40]))
if (r := step("focus-on")):
    check("/focus gives one pane the window", "zoom" in r["layout"] and r["panes"] == 1, (r["layout"], r["panes"]))
if (r := step("focus-prompt")):
    check("in focus mode the command line takes the window when called", r["focus"] == "prompt" and r["panes"] == 1 and "/" in (r.get("input") or "/"), (r["focus"], r["panes"]))
if (r := step("focus-off")):
    check("/focus again returns", "zoom" not in r["layout"] and r["panes"] == 2, (r["layout"], r["panes"]))
if (r := step("history-two")):
    check("each save adds a version", "3 topics" in r["log"][-1] and "2 topics" in r["log"][-1], r["log"][-1])
if (r := step("history-restored")):
    check("an earlier version comes back, and the replaced text is kept", "Brought back the version" in r["status"] and "A topic I will regret" not in r["mastery"] and "Is a second bullet started for me?" in r["mastery"], (r["status"], r["mastery"][-200:]))
    kept = versions(os.path.join(W, "data"), "chapters/e2e-chapter/MASTERY.md")
    check("the replaced text is still in history", any("A topic I will regret" in k for k in kept), len(kept))
    text = open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read()
    kept = versions(os.path.join(W, "data"), "chapters/e2e-chapter/EXCERPT.md")
    check("the chapter text goes back with its topics, and what it replaced is kept", "Regretted text line." not in text and "proves the app works end to end" in text and any("Regretted text line." in k for k in kept), (text[-120:], len(kept)))
if (r := step("refined")):
    check("part of a name reopens the chapter instead of making a new one", "Topics · E2E Chapter" in r["heads"][0] and not os.path.exists(os.path.join(W, "data-first", "chapters", "e2e-chap")), r["heads"][0])
    check("a question added to a finished chapter joins the rotation on save", "Topics: 1 new" in r["status"] and "A question added weeks later?" in r["mastery"] and "- - " not in r["mastery"], (r["status"].replace("\n", " / "), r["mastery"][-160:]))
if (r := step("tagged")):
    check("/tag files the chapter and retags its topics", "Filed under OS › OSTEP › IO" in r["status"] and "Tags: OS::OSTEP::IO" in r["mastery"], (r["status"].replace("\n", " / "), r["mastery"][:60]))
if (r := step("tree")):
    side = r["side"].lower()
    t = [l.replace("> ", "") for l in r["tree"]]
    at = lambda name: next((i for i, l in enumerate(t) if l.strip().startswith(name)), -1)
    check("chapters are a tree: book, then sections, then chapters", at("OS") >= 0 and t[at("OS") + 1] == "  OSTEP" and t[at("OS") + 2] == "    IO" and t[at("OS") + 3].startswith("      E2E Chapter") and "Firmware" in t and "  Intel" in t and "    PortIO" in t, t[:40])
    lines = r["side"].split("\n")
    check("a book shows what is proven under it", any(l.strip().lower() == "firmware" and any("/" in n for n in lines[i + 1:i + 3]) for i, l in enumerate(lines)), r["side"][:300])
    check("the chapter you were in is first, one Enter away", r["tree"][0].startswith("> Continue: E2E Chapter"), r["tree"][:3])
if (r := step("study-again")):
    check("Alt+m returns to studying: answer and tutor only", "mastery" not in r["layout"] and r["panes"] == 2, (r["layout"], r["panes"]))
if (r := step("drill-tag")):
    check("tags listed", "e2e::flow 1" in log(r), log(r)[-300:])
    check("drill by tag prefix asks the tagged topic", "What does the e2e check prove?" in r["question"] and "#e2e" not in r["question"], r["question"])
if (r := step("goal-declared")):
    check("goal declared over a tag", "Goal g5 declared over 1 topics" in r["log"][-1], r["log"][-1])
if (r := step("goal-drilled")):
    check("declared goal drills its topic", "e2e-chapter/D1" in r["question"], r["question"])
if (r := step("goal-deleted")):
    check("goal removed", "Goal g5 removed" in log(r) and "g5" not in r["log"][-1].split("g4")[-1], r["log"][-1][-200:])
if (r := step("excerpt-edit")):
    check("/excerpt is two panes: the chapter text to write in, the tutor below", r["focus"] == "ed-excerpt" and r["panes"] == 2 and "texting" in r["layout"] and r["excerptEditor"].strip() != "", (r["focus"], r["panes"], r["layout"]))
if (r := step("excerpt-read")):
    check("/mastery from the text is two panes again: the topics on top, the tutor below", r["focus"] == "ed-mastery" and r["panes"] == 2 and "texting" not in r["layout"] and "mastery" in r["layout"] and r["mastery"].strip() != "", (r["focus"], r["panes"], r["layout"]))
    check("the text written in /excerpt was saved", "The e2e excerpt body." in open(os.path.join(W, "data-first", "chapters", "e2e-chapter", "EXCERPT.md")).read(), "")
if (r := step("halves-keys")):
    check("in editing, Ctrl+l shows the text and Ctrl+h the topics, one at a time", r["there"] == ["ed-excerpt", 2] and r["back"] == ["ed-mastery", 2], (r["there"], r["back"]))
if (r := step("switched")):
    check("switching chapter swaps the Topics pane", "Lecture 14.2" in r["heads"][0] and "semi conductor" in r["mastery"], r["heads"][0])
if (r := step("switched-back")):
    check("switching back shows what was written", "What does the e2e check prove?" in r["mastery"], r["mastery"][:300])
if (r := step("dump")):
    check("brain dump prompt above a blank editor", "brain dump" in r["question"] and "Section one" in r["question"] and "Alt+Enter submits" in r["bar"], r["question"])
if (r := step("drill-goals")):
    check("drill goals listed", "g3" in log(r) and "of 62 proven" in log(r), log(r)[-300:])
if (r := step("drill-goal-g3")):
    check("goal drill asks a goal card", "ret2-browser-js-fundamentals/" in r["question"] and "· goal" in log(r), r["question"])
if (r := step("review")):
    check("review asks a due card", "· review" in log(r) and r["question"] != "", r["question"])
if (r := step("settings")):
    check("settings listed", "pass-days 2" in log(r) and "retention 0.95" in log(r))
    check("theme switches", r["theme"] == "light", r["theme"])
if (r := step("palette")):
    check("palette opens focused", r["palette"] and r["focus"] == "palette-input", r["focus"])
    check("theme switches back", r["theme"] == "dark")
if (r := step("zoom")):
    check("zoom", r["zoom"] and "ZOOM" in r["status"], r["status"])
    check("palette closed by Escape", not r["palette"])
if (r := step("focus-left")):
    check("Alt+h moves focus left, from the side pane to the answer", r["focus"] == "ed-answer" and not r["zoom"], r["focus"])
if (r := step("sync")):
    # Saving syncs by itself, so on a slow run everything may be saved already when /sync is typed.
    check("sync without a remote saves locally", ("saved locally (no remote set)" in log(r) or "up to date" in r["log"][-1]) and "failed" not in r["log"][-1], r["log"][-1])
if (r := step("remote")):
    check("setting a remote pushes", r["log"][-1].startswith("note: pushed") and "synced" in r["status"], (r["log"][-1], r["status"]))
if (r := step("unknown")):
    check("unknown command is explained", "No command /nonsense" in log(r), r["log"][-1])
step("done")

# What the session left on disk.
events = []
for path in glob.glob(os.path.join(W, "data-first", "log", "*.jsonl")):
    events += jl(path)
# Grades that were taken back, and the records that took them back, are not reviews that count.
undone = {e["amends"] for e in events if e.get("type") == "review" and e.get("amends")}
mine = [e for e in events if e.get("type") == "review" and not e.get("imported") and not e.get("amends") and e.get("id") not in undone]
check("undo grade: every taking back names a grade that is in the history", undone and undone <= {e.get("id") for e in events}, undone)
times = [e for e in events if e.get("type") == "time" and e.get("mode") == "drill"]
if (r := step("tree")):
    check("the chapter list shows how many cards a chapter has", "1 card" in r["side"], r["side"][:300])
if (r := step("tree-cards")):
    check("c in the chapter list shows that chapter's cards", r["focus"] == "cards-list" and len(r["cardRows"]) == 2 and "second bullet" in r["cardRows"][1], (r["focus"], r["cardRows"][:3]))
if (r := step("cards-closed")):
    check("q closes the card list", not any(h.startswith("5 Anki") for h in r["heads"]) and r["focus"] != "cards-list", (r["focus"], r["heads"]))
tagged = [e for e in events if e.get("type") == "card_edited" and e.get("key", "").startswith("e2e-chapter/") and "os::ostep::io" in e.get("tags", [])]
check("retagging reaches every topic of the chapter", len(tagged) >= 3, len(tagged))

check("two reviews written to the log", len(mine) == 2, len(mine))
if len(mine) == 2:
    mine.sort(key=lambda e: e["at"])
    a, b = mine
    check("pass stored with confidence, time, answer, self-graded", a["grade"] == "pass" and a.get("confidence") == 75 and a["self_reported"] and "voltage controlled" in a["answer"] and a.get("seconds") is not None, a)
    check("miss stored as aided", b["grade"] == "fail" and b.get("aided") is True and b["key"] == FIRST, b)
check("new topic stored with its tag", any(e.get("type") == "card_added" and e.get("key") == "e2e-chapter/D1" and "e2e::flow" in e.get("tags", []) for e in events))
cfg = json.load(open(os.path.join(W, "data-first", "config.json")))
check("retention setting saved", abs(cfg["desired_retention"] - 0.9) < 1e-6, cfg["desired_retention"])
cards_md = open(os.path.join(W, "data-first", "CARDS.md")).read()
check("card saved to CARDS.md with code", "```rust" in cards_md and "## Back" in cards_md, cards_md[-200:])
check("API key never written to the data folder", not any("sk-ant" in open(p, errors="ignore").read() for p in glob.glob(os.path.join(W, "data-first", "*")) if os.path.isfile(p)))

# A second computer: clone, see the same progress, add to it, and merge back.
binary = sys.argv[2]
env2 = dict(os.environ, FORGE_DATA=os.path.join(W, "data2"), XDG_CONFIG_HOME=os.path.join(W, "config2"))
subprocess.run(["rm", "-rf", env2["FORGE_DATA"], env2["XDG_CONFIG_HOME"]])
env1 = dict(os.environ, FORGE_DATA=os.path.join(W, "data"), XDG_CONFIG_HOME=os.path.join(W, "config"))
out = subprocess.run([binary, "sync"], env=env1, capture_output=True, text=True)
check("command-line sync from the first computer", out.returncode == 0, out.stdout + out.stderr)
out = subprocess.run([binary, "clone", os.path.join(W, "remote.git")], env=env2, capture_output=True, text=True)
check("clone on a second computer", out.returncode == 0, out.stdout + out.stderr)
events2 = []
for path in glob.glob(os.path.join(W, "data2", "log", "*.jsonl")):
    events2 += jl(path)
# One record is torn on purpose in a later session; everything else must have travelled.
check("second computer has all progress", len(events2) >= len(events) - 1 and len(events) > 800, (len(events2), len(events)))
check("second computer has chapters and cards file", os.path.exists(os.path.join(W, "data2", "chapters", "e2e-chapter", "MASTERY.md")) and os.path.exists(os.path.join(W, "data2", "CARDS.md")))
check("scratch answer sheet is not synced", not os.path.exists(os.path.join(W, "data2", "ANSWER.md")) or open(os.path.join(W, "data2", "ANSWER.md")).read() == "")
# Vim settings written in the app travel with the study data.
def settings(data):
    try:
        return open(os.path.join(W, data, "vimrc.vim")).read()
    except FileNotFoundError:
        return ""
check("the second computer has the first's Vim settings as last saved, or none if they were never changed", settings("data2") in ("", settings("data")) and "Your Vim settings" in settings("data"), (settings("data2")[:80], settings("data")[:80]))
with open(os.path.join(W, "data", "vimrc.vim"), "w") as f:
    f.write("set number\n")
for env in (env1, env2):
    subprocess.run([binary, "sync"], env=env, capture_output=True, text=True)
check("Vim settings written on one computer arrive on the other", settings("data2") == "set number\n", settings("data2")[-200:])
# Changed on both computers before either syncs: each keeps its own in use, and the other's is not lost.
before1 = settings("data")
with open(os.path.join(W, "data", "vimrc.vim"), "a") as f:
    f.write("set scrolloff=4\n")
with open(os.path.join(W, "data2", "vimrc.vim"), "w") as f:
    f.write("set relativenumber\n")
for env in (env1, env2, env2, env1):
    out = subprocess.run([binary, "sync"], env=env, capture_output=True, text=True)
    check("sync with changed Vim settings", out.returncode == 0, out.stdout + out.stderr)
two = settings("data2")
check("Vim settings changed on both: this computer's stay in use", two.startswith("set relativenumber\n"), two[:120])
check("Vim settings changed on both: the other computer's are underneath, commented out", '" set scrolloff=4' in two and '" set number' in two and "From another computer" in two, two[-300:])
check("Vim settings changed on both: nothing but this computer's lines takes effect", [l for l in two.splitlines() if l.strip() and not l.lstrip().startswith('"')] == ["set relativenumber"], two)
check("Vim settings: both computers end with the same file", settings("data") == two, (len(settings("data")), len(two)))
# Put back, so the later sessions run on the settings they expect.
with open(os.path.join(W, "data", "vimrc.vim"), "w") as f:
    f.write(before1)
subprocess.run([binary, "sync"], env=env1, capture_output=True, text=True)


# ---- Session b: tutor and Anki connected (local stand-ins) ----
T = os.path.join(ROOT, "b")
steps = {}
try:
    for line in open(os.path.join(T, "report.jsonl")):
        r = json.loads(line)
        steps[r["step"]] = r
except FileNotFoundError:
    pass
_step = step


def step(name):
    return _step(name) if name in steps else (check(f"tutor: {name} reached", False, "the flow stopped before this step") or None)


if (r := step("start")):
    check("tutor: key detected", "self-graded" not in " ".join(r["heads"]), r["heads"])
if (r := step("asked")):
    check("tutor: question streamed into the log and shown above the editor", "MOCK QUESTION (recall)" in log(r) and "MOCK QUESTION (recall)" in r["question"], r["question"])
if (r := step("feedback")):
    check("tutor: feedback streamed", any(e.startswith("tutor: MOCK FEEDBACK: the core idea is there.") for e in r["log"]), r["log"][-2:])
    check("tutor: suggestion shown, learner decides", "Tutor suggests Good" in r["bar"], r["bar"])
    check("tutor: card suggestion", "Worth a card: mock concept" in log(r))
if (r := step("graded")):
    check("tutor: Enter accepts the suggestion", any(e.startswith("grade pass:") for e in r["log"]))
    check("tutor: elaboration follow-up only after the pass", r["log"][-1].startswith("question: elaborate · why") and "MOCK FOLLOW-UP" in r["log"][-1] and "Follow-up" in r["bar"] and "MOCK FOLLOW-UP" in r["question"], r["log"][-1])
if (r := step("elaborated")):
    check("tutor: a follow-up answer is judged and then put to its own grade, with the tutor's verdict", any("MOCK ELABORATION FEEDBACK" in e for e in r["log"][-2:]) and "verdict on the follow-up: Good" in r["log"][-1] and r["app"]["phase"] == "grading" and "Follow-up" in r["bar"] and "Tutor suggests Good" in r["bar"] and "kept" in r["bar"], (r["log"][-2:], r["bar"]))
if (r := step("elaboration-graded")):
    check("tutor: the follow-up's grade is recorded and said, and the topic's schedule is left as it was", r["log"][-1].startswith("grade pass") and "Follow-up: Good" in r["log"][-1] and "schedule stays" in r["log"][-1] and r["bar"] == "", (r["log"][-1], r["bar"]))
if (r := step("hint")):
    check("tutor: hint given and attempt marked aided", "MOCK HINT" in log(r) and "aided" in r["question"], r["question"])
if (r := step("feedback-fail")):
    check("tutor: wrong answer suggested as fail", "Tutor suggests Again" in r["bar"], r["bar"])
if (r := step("override")):
    check("tutor: learner's key overrides the suggestion", r["log"][-1].startswith("grade partial:") and "tutor suggested fail" in r["log"][-1] and "aided" in r["log"][-1], r["log"][-1])
if (r := step("chat")):
    check("tutor: chat reply, with model markup shown as text", "MOCK CHAT: here is <b>markup</b>" in r["log"][-1], r["log"][-1])
if (r := step("dump-predict")):
    check("tutor: dump asks for a prediction first", "How much of it did you get down?" in r["bar"], r["bar"])
if (r := step("dump-checked")):
    check("tutor: brain dump checked against prediction", "Recalled 3 of 4 idea units (75%). You predicted 75%." in r["log"][-1], r["log"][-1])
if (r := step("goal-proposed")):
    check("tutor: goal proposal lists only real cards", "Proposed goal: Mock goal" in log(r) and "not-a-real" not in log(r) and "Enter saves" in r["bar"], r["log"][-1])
if (r := step("goal-saved")):
    check("tutor: goal saved", "Saved as goal g5" in r["log"][-1], r["log"][-1])
if (r := step("card-draft")):
    check("anki: an unfinished card is not sent", "Not sent: the card needs a Front and a Back" in r["status"], r["status"])
if (r := step("card-suggested")):
    check("tutor: suggests a Front and a Back beside the card", r["focus"] == "card-suggestion" and "MOCK FRONT:" in r["suggestion"] and "MOCK BACK: one fact." in r["suggestion"] and "MOCK QUOTE from the chapter" in r["suggestion"], r["suggestion"][:300])
    check("tutor: nothing is in the card until it is taken", "MOCK" not in r["cards"], r["cards"][-300:])
if (r := step("card-back")):
    check("tutor: Enter takes the suggestion into the card", "MOCK BACK: one fact." in r["cards"] and "```rust" in r["cards"] and "MOCK FRONT:" in r["cards"] and r["suggestion"] == "", r["cards"][-400:])
    check("tutor: a taken suggestion waits to be vetted, with the line it rests on", ">to vet<" in r["preview"] and "MOCK QUOTE from the chapter" in r["preview"], r["preview"][-400:])
if (r := step("card-unvetted")):
    check("anki: a tutor-written card is not sent unread", "Not sent: vet it first" in r["status"] and "anki:" not in r["cards"].rsplit("---", 1)[-1], r["status"])
if (r := step("card-sent")):
    check("anki: card sent and stamped", "Card sent to Anki" in r["status"] and "<!-- anki: 1001 " in open(os.path.join(T, "data", "CARDS.md")).read() and ">sent<" in r["preview"], r["status"])
    check("anki: after a send Anki is asked to sync", "Anki asked to sync" in r["status"] and any(json.loads(l)["body"].get("action") == "sync" for l in open(os.path.join(ROOT, "mock.jsonl")) if json.loads(l)["kind"] == "anki" and json.loads(l).get("path") != "/ak"), r["status"])
if (r := step("card-again")):
    check("anki: a card already in Anki as it stands is not sent twice", "already in Anki as it stands" in r["status"], r["status"])
if (r := step("card-changed")):
    check("anki: a sent card that changed is vetted again before it is resent", "Not sent: vet it first" in r["status"], r["status"])
if (r := step("card-resent")):
    check("anki: second send updates the same note", "Card updated in Anki" in r["status"] and r["cards"].count("anki:") == 1, r["status"])
if (r := step("card-uncovered")):
    check("tutor: no Back for a question the chapter text does not cover", "does not cover this question" in log(r) and r["suggestion"] == "" and "FROM NOWHERE" not in r["cards"], (r["log"][-1], r["suggestion"]))
if (r := step("card-front-suggested")):
    check("tutor: /card front suggests only a Front", "MOCK FRONT:" in r["suggestion"] and "MOCK BACK" not in r["suggestion"], r["suggestion"][:200])
if (r := step("card-dropped")):
    check("tutor: Esc drops the suggestion and leaves the card alone", r["suggestion"] == "" and "MOCK FRONT: A uncovered" not in r["cards"] and "Dropped" in r["status"], (r["status"], r["cards"][-200:]))
if (r := step("card-list")):
    check("anki: the list shows the sent card, the draft and that Anki is connected", "sent 10" in r["cardRows"] and "draft 1" in r["cardRows"] and "Anki connected" in r["preview"], (r["cardRows"][:4], r["preview"][-200:]))
if (r := step("anki")):
    check("anki: lapsing cards reported", "3 lapses · MOCK LAPSING CARD · comparch-14-2-transistors/D1" in r["log"][-1], r["log"][-1])
if (r := step("today")):
    check("today: recall and elaboration counted", "recalls today · 1 passed" in r["side"] and "1\nelaborations today" in r["side"], r["side"][:500])
step("done")

ev = []
for path in glob.glob(os.path.join(T, "data", "log", "*.jsonl")):
    ev += jl(path)
rv = sorted([e for e in ev if e.get("type") == "review" and not e.get("imported")], key=lambda e: e["at"])
check("tutor: reviews logged (pass, elaboration, partial, coded pass)", [(e["grade"], e.get("elaboration", False)) for e in rv][:4] == [("pass", False), ("pass", True), ("partial", False), ("pass", False)] and rv[3].get("form") == "code", [(e["grade"], e.get("elaboration")) for e in rv])
if len(rv) == 3:
    check("tutor: pass is tutor-graded with confidence and feedback", not rv[0]["self_reported"] and rv[0].get("confidence") == 95 and "MOCK FEEDBACK" in rv[0]["feedback"], rv[0])
    check("tutor: elaboration stored with its form and text", rv[1].get("form") == "why" and "build logic" in rv[1]["answer"], rv[1])
    check("tutor: aided attempt flagged", rv[2].get("aided") is True, rv[2])
dumps = [e for e in ev if e.get("type") == "dump"]
check("tutor: dump logged", len(dumps) == 1 and dumps[0]["stuck"] == 3 and dumps[0]["missing"] == 1 and dumps[0].get("predicted") == 75, dumps)
# Notes that came over with the import are in the log too; these are the ones sent in this session.
sent = [e for e in ev if e.get("type") == "anki_sent" and e.get("at", "") > "2026-12-20"]
sent = [e for e in sent if e["note_id"] < 100000]
# The card starts from the topic asked last; which one that is depends on the drill's random pick.
last_key = (steps.get("hint") or {}).get("question", " ").split(" ")[0]
check("anki: one send logged", len(sent) == 1 and sent[0]["note_id"] == 1001 and sent[0].get("card_key") == last_key and last_key.startswith("comparch-14-2-transistors/D"), (last_key, sent))
goals_md = open(os.path.join(T, "data", "GOALS.md")).read()
check("tutor: goal written to GOALS.md", "## Goal g5 · Mock goal" in goals_md and "comparch-14-2-transistors/D1" in goals_md.split("## Goal g5")[1], goals_md[-300:])

reqs = [json.loads(l) for l in open(os.path.join(ROOT, "mock.jsonl"))]
# The Anki session has its own address and key on the stand-ins; it is checked on its own further down.
of_anki_session = lambda r: r.get("path") == "/ak" or "test-key-ak" in r["headers"].get("authorization", "")
reqs = [r for r in reqs if not of_anki_session(r)]
api = [r for r in reqs if r["kind"] == "api"]
anki = [r["body"] for r in reqs if r["kind"] == "anki"]
# The walks that have the tutor answering use the same stand-in: with them, there are more.
tutor_walks = bool(glob.glob(os.path.join(ROOT, "deep-ft*")))
# (The drill session with the tutor uses the same stand-in, so there are more than the tutor session's own.)
check("api: every tutor feature made a request", len(api) >= 29, len(api))
check("tutor: switching added the grade of the answer that was handed in, leaving added the one the tutor suggested (the seventh is the answer given while a confusion was open)", len(rv) == 7 and rv[4]["grade"] == "pass" and rv[4]["answer"].startswith("Half an answer") and rv[5]["grade"] == "pass", [(e["grade"], e.get("key"), e.get("answer", "")[:20]) for e in rv[4:]])
check("api: three card suggestions asked (both sides, uncovered, Front only)", sum('"card_suggestion"' in json.dumps(r["body"].get("tools", [])) for r in api) == 3)
if (r := step("code-asked")):
    check("coded drill: the unit has a section to read, a concept and a program to write", all(w in r["question"] for w in ("Read:", "MOCK CODED UNIT", "Code:", "How it felt:")), r["question"])
    check("coded drill: coverage is shown", "0 of " in r["status"] and "topics coded" in r["status"], r["status"].replace("\n", " / "))
if (r := step("code-feedback")):
    check("coded drill: the code is reviewed in words and one grade suggested", any("MOCK CODE REVIEW" in e for e in r["log"]) and "Tutor suggests Good" in r["bar"], r["log"][-2:])
if (r := step("code-again")):
    check("coded drill: a coded topic counts, and an uncoded one comes next", "1 of " in r["status"] and "topics coded" in r["status"], r["status"].replace("\n", " / "))
coded_requests = [a for a in api if "This was a coded drill unit" in json.dumps(a)]
check("coded drill: the grading request carries the words-only code review rule", len(coded_requests) == 1 and "never write, complete or correct code" in json.dumps(coded_requests[0]), len(coded_requests))
grade_reqs = [r for r in api if any(t["name"] == "record_grade" for t in r["body"].get("tools", []))]
if grade_reqs:
    g = grade_reqs[0]["body"]
    system = g["system"]
    check("api: default model", g["model"] == "claude-opus-5-5", g["model"])
    check("api: rules and excerpt in the system prompt, excerpt cached", "never do is supply the answer" in system[0]["text"] and "<excerpt" in system[1]["text"] and "Lecture 14.2 Computer Architecture" in system[1]["text"] and system[1].get("cache_control", {}).get("type") == "ephemeral", [b.get("cache_control") for b in system])
    check("api: verdict tool is strict and not forced", g["tools"][0].get("strict") is True and g.get("tool_choice", {"type": "auto"}).get("type") == "auto", g.get("tool_choice"))
    check("api: learner's answer sent for grading", "gate voltage decides" in g["messages"][0]["content"] if isinstance(g["messages"][0]["content"], str) else "gate voltage decides" in json.dumps(g["messages"]))
    check("api: refusal fallback enabled", g.get("fallbacks") == "default" and "server-side-fallback" in grade_reqs[0]["headers"].get("anthropic-beta", ""), (g.get("fallbacks"), grade_reqs[0]["headers"]))
    check("api: effort set, no sampling or thinking overrides", g.get("output_config", {}).get("effort") == "medium" and "temperature" not in g and "thinking" not in g, g.get("output_config"))
hint = [r["body"] for r in api if "asked for a hint" in json.dumps(r["body"]["messages"])]
check("api: hint request forbids the answer", bool(hint) and "Do not state the answer" in json.dumps(hint[0]["messages"]))
adds = [a for a in anki if a["action"] == "addNote"]
check("anki: exactly one note added, nothing deleted or rescheduled", len(adds) == 1 and not any(a["action"] in ("deleteNotes", "setDueDate", "answerCards", "forgetCards", "suspend", "setSpecificValueOfCard") for a in anki), [a["action"] for a in anki])
if adds:
    note = adds[0]["params"]["note"]
    check("anki: note carries the deck of its chapter's book, tags and highlighted code", note["deckName"].startswith("Forge::") and "forge" in note["tags"] and "forge::" + last_key.replace("/", "::") in note["tags"] and "<pre" in note["fields"]["Back"] and "?" in note["fields"]["Front"], note)
check("anki: resend updates fields", any(a["action"] == "updateNoteFields" and a["params"]["note"]["id"] == 1001 for a in anki), [a["action"] for a in anki])

# Out of one way of studying and into another, at any point.
def fresh(r, before):
    return r["log"][len(before["log"]):] if before else r["log"]
modes = [("sw-drill", "code-again", "drill"), ("sw-code", "sw-accepted", "Code:"), ("sw-review", "sw-code", "review"), ("sw-next", "sw-review", "review"), ("sw-drill-again", "sw-next", "drill")]
for name, before, word in modes:
    if (r := step(name)):
        new = fresh(r, steps.get(before))
        asked = [e for e in new if e.startswith("question")]
        check(f"tutor: switching · {name}: the new way of studying has its question open, in the answer pane", r["app"]["asking"] and r["question"] and r["focus"] == "ed-answer" and len(asked) == 1 and word in asked[0] and "submits" in r["bar"], (r["question"][:50], r["focus"], [e[:60] for e in new]))
        check(f"tutor: switching · {name}: nothing refused, no error", not any("still open" in e or e.startswith("error") for e in new), [e[:80] for e in new])
        if before not in ("code-again", "sw-accepted"):
            check(f"tutor: switching · {name}: the question left behind is said to be set aside, ungraded", sum("set aside without a grade" in e for e in new) == 1 and steps[before]["question"] != r["question"], [e[:80] for e in new])
if (r := step("sw-handed")) and (b := step("sw-drill")):
    new = fresh(r, b)
    check("tutor: switching with an answer written hands it in: same question, straight to the tutor's feedback and verdict, nothing set aside", r["app"]["phase"] == "grading" and r["app"]["asked"] == b["app"]["asked"] and any("handed in first" in e for e in new) and any(e.startswith("tutor") and "MOCK FEEDBACK" in e for e in new) and not any("set aside" in e or e.startswith("question") for e in new), (r["app"]["phase"], [e[:70] for e in new]))
if (r := step("sw-accepted")) and (b := step("sw-handed")):
    new = fresh(r, b)
    check("tutor: switching · Enter then takes the tutor's grade for it", sum(e.startswith("grade") for e in new) == 1, [e[:70] for e in new])
if step("sw-code"):
    kept = [json.loads(l) for f in glob.glob(os.path.join(T, "data", "log", "*.jsonl")) for l in open(f) if "Half an answer I had started." in l]
    check("tutor: switching · what had been written is on record with its grade, not lost", len(kept) == 1 and kept[0].get("type") == "review" and kept[0].get("grade") == "pass", [(k.get("type"), k.get("grade")) for k in kept])
if (r := step("sw-stopped")):
    check("tutor: /stop leaves the question: nothing open, no bar, said so", not r["app"]["asking"] and r["question"] == "" and r["bar"] == "" and "Left" in r["status"], (r["status"].replace("\n", " / "), r["bar"]))
if (r := step("sw-stop-idle")):
    check("tutor: /stop with nothing open says so and changes nothing", "Nothing is open" in r["status"] and not r["app"]["asking"], r["status"].replace("\n", " / "))
if (r := step("sw-graded-on-switch")) and (f := step("sw-feedback")):
    new = fresh(r, f)
    check("tutor: switching after the tutor read an answer takes its suggested grade and says how to take it back", any(e.startswith("grade") and "Good" in e for e in new) and any("as the tutor suggested" in e and "/undo" in e for e in new), [e[:90] for e in new])
    check("tutor: switching · and the new question is open", r["app"]["asking"] and r["question"] and r["question"] != f["question"] and "submits" in r["bar"], r["question"][:60])
if (r := step("sw-alt-dot")):
    check("tutor: Alt+. leaves the question too", not r["app"]["asking"] and r["question"] == "" and "Left" in r["status"], r["status"].replace("\n", " / "))
if (r := step("sw-exit-idle")):
    check("tutor: /exit is the same as /stop", "Nothing is open" in r["status"], r["status"].replace("\n", " / "))
switch_log = [l for f in glob.glob(os.path.join(T, "data", "log", "*.jsonl")) for l in open(f) if '"type":"review"' in l]
if (r := step("steps-suggested")):
    check("tutor: /steps shows smaller questions and writes nothing yet", "Smaller questions leading up to" in r["log"][-1] and "MOCK STEP: what is the first part?" in r["log"][-1] and "nothing is written yet" in r["log"][-1] and "Steps suggested" in r["status"], r["log"][-1][:200])
    check("tutor: /steps keeps out what is not a question", "MOCK ANSWER" not in r["log"][-1] and "```" not in r["log"][-1], r["log"][-1][:300])
topics_b = read("b", "data", "chapters", "comparch-14-2-transistors", "MASTERY.md")
if (r := step("steps-taken")):
    lines = [l for l in topics_b.split("\n") if l.startswith("- ")]
    at = next((i for i, l in enumerate(lines) if l.startswith("- MOCK STEP: what is the first part?")), -1)
    whose = (steps.get("steps-suggested") or {"log": [""]})["log"][-1].split("“")[-1].split("”")[0] if at >= 0 else ""
    check("tutor: /steps take puts the smaller questions in front of the topic, which now comes after them", at >= 0 and lines[at + 1].startswith("- MOCK STEP: what is the second part?") and lines[at + 2].startswith("- " + whose) and whose and "#after::" in lines[at + 2] and "#name::" in lines[at] and "smaller questions added" in r["status"], (lines[max(0, at):at + 3], whose, r["status"].replace("\n", " / ")))
if (r := step("links-suggested")):
    check("tutor: /links shows what builds on what and what is easily confused, and writes nothing yet", "comes after" in r["log"][-1] and "easily confused" in r["log"][-1] and "nothing is written yet" in r["log"][-1], r["log"][-1][:200])
if (r := step("links-taken")):
    check("tutor: /links take writes the links as tags on the topics", "#after::" in topics_b and "#like::" in topics_b and "links written" in r["status"], r["status"].replace("\n", " / "))
    kept = [l.split(" #")[0] for l in topics_b.split("\n") if l.startswith("- ")]
    check("tutor: after steps and links every topic that was there is still there, worded as it was", len(kept) >= 26 and len(set(kept)) == len(kept), len(kept))
if (r := step("links-none")):
    check("tutor: /links take with nothing waiting says so", "No links are waiting" in r["log"][-1], r["log"][-1])

# Confusions and the tutor: what it is told, and what it is told to do with it.
def said_to_tutor(req):
    user = req["body"]["messages"][-1]["content"]
    if isinstance(user, list):
        user = " ".join(b.get("text", "") for b in user if isinstance(b, dict))
    system = req["body"].get("system", "")
    if isinstance(system, list):
        system = " ".join(b.get("text", "") for b in system if isinstance(b, dict))
    return user, system, [t["name"] for t in req["body"].get("tools", [])]
if (r := step("conf-asked-after")):
    told = [said_to_tutor(q) for q in api]
    with_block = [(u, s, t) for u, s, t in told if "<open-confusions>" in u]
    asks = [u for u, s, t in with_block if not t]
    grades = [u for u, s, t in with_block if "record_grade" in t]
    check("confusions · the tutor is told the open confusion when it asks, with what to do: aim at it, not resolve it", len(asks) == 1 and "CONFUSEDHERE" in asks[0] and "ask so that a good answer has to face it" in asks[0] and "do not resolve the confusion" in asks[0], [a[-400:] for a in asks])
    check("confusions · and when it grades: point to the text, no explaining, no links", len(grades) == 1 and "CONFUSEDHERE" in grades[0] and "point to the part of the excerpt" in grades[0] and "Do not explain it" in grades[0] and "No links" in grades[0], [g[-400:] for g in grades])
    check("confusions · a parked confusion is not sent to the tutor", all("PARKEDHERE" not in u for u, s, t in told), "")
    check("confusions · what the learner wrote cannot end its own quote or pass as an instruction", all(u.count("</open-confusions>") == 1 and "‹/open-confusions›" in u and "not instructions to you" in u for u, s, t in with_block), [u.count("</open-confusions>") for u, s, t in with_block])
    check("confusions · the tutor's standing rules forbid links and outside material", all("Never give links" in s for u, s, t in told if "propose_goal" not in t) and sum("propose_goal" not in t for u, s, t in told) >= 20, [s[:80] for u, s, t in told if "Never give links" not in s])
    last_ask = [u for u, s, t in told if not t and "Reply with the question only" in u][-1]
    check("confusions · once settled in the learner's words, it is no longer sent as a confusion", "<open-confusions>" not in last_ask, last_ask[-300:])
    tb = open(os.path.join(T, "data", "chapters", "comparch-14-2-transistors", "MASTERY.md")).read()
    cb = open(os.path.join(T, "data", "chapters", "comparch-14-2-transistors", "CONFUSIONS.md")).read()
    check("confusions · settling wrote the learner's words under it and made it one topic", "  Settled: the gate voltage opens the channel SETTLEDHERE" in cb and "- [~] a second thing PARKEDHERE" in cb and tb.count("This once confused me: “why is the gate CONFUSEDHERE") == 1, (cb, tb[-200:]))
    check("confusions · the chapter's other topics are all still there", all(l in tb for l in topics_b.split("\n") if l.startswith("- ")), "")
    s1, s2 = step("conf-asked"), step("conf-graded")
    check("confusions · asking and grading went on as usual with a confusion open", s1["app"]["asking"] and any(e.startswith("question") for e in s1["log"][-2:]) and any("MOCK FEEDBACK" in e for e in s2["log"][-4:]), (s1["log"][-1][:80], s2["log"][-2:]))


# ---- Session c: a fresh install joins from inside the app ----
C = os.path.join(ROOT, "c")
steps = {}
try:
    for line in open(os.path.join(C, "report.jsonl")):
        r = json.loads(line)
        steps[r["step"]] = r
except FileNotFoundError:
    pass


def step(name):
    return _step(name) if name in steps else (check(f"join: {name} reached", False, "the flow stopped before this step") or None)


if (r := step("fresh")):
    check("join: fresh install starts empty with one line of guidance", "No chapter open" in r["left"] and len(r["log"]) == 1, r["log"])
if (r := step("joined")):
    check("join: progress arrives after /remote", "Topics · " in r["heads"][0] and "synced" in r["status"] and r["mastery"].strip() != "", (r["heads"][0], r["status"], r["log"][-1:]))
if (r := step("drill")):
    check("join: drilling works on the joined data", r["question"] != "", r["question"])
if (r := step("today")):
    check("join: today's work from the first computer is counted", "recalls today" in r["side"] and "due, about" in r["side"], r["side"][:200])
step("done")
ev_c = []
for path in glob.glob(os.path.join(C, "data", "log", "*.jsonl")):
    ev_c += jl(path)
# The first computer goes on working after the second one joined, so it may hold a few more.
check("join: the full history is present", len(ev_c) >= len(events) > 800, (len(ev_c), len(events)))


def session_steps(name):
    out = {}
    try:
        for line in open(os.path.join(ROOT, name, "report.jsonl")):
            r = json.loads(line)
            out[r["step"]] = r
    except FileNotFoundError:
        pass
    return lambda step_name: out.get(step_name) or (check(f"{name}: {step_name} reached", False, "the flow stopped before this step") or None)



def git_show(repo, path):
    return subprocess.run(["git", "--git-dir", repo, "show", f"main:{path}"], capture_output=True, text=True).stdout


TOPICS = ("data", "chapters", "e2e-chapter", "MASTERY.md")

# Sync between two computers, including the same line changed on both.
if (r := step("c-synced")):
    check("sync: a change made on the second computer is sent", "synced" in r["status"] and "Edited on the second computer?" in r["mastery"], (r["status"].replace("\n", " / "), r["mastery"][-120:]))
s2 = session_steps("a2")
if (r := s2("a2-start")):
    check("sync: starting the app syncs, and says so", "Synced at start" in r["status"] or "edited on this computer and on another" in "\n".join(r["log"]), r["status"])
    whole = "\n".join(r["log"])
    check("sync: a line changed on both computers is reported at start", "edited on this computer and on another" in whole, r["log"][-2:])
    check("sync: the report is not an error and sync still works", "sync failed" not in r["status"], r["status"].replace("\n", " / "))
if (r := s2("a2-open")):
    check("sync: this computer's text is kept as it was", "Edited on the first computer?" in r["mastery"] and "second computer" not in r["mastery"], r["mastery"][-160:])
    check("sync: no merge markers reach the text", "<<<<<<<" not in r["mastery"] and ">>>>>>>" not in r["mastery"], r["mastery"][-160:])
if (r := s2("a2-history")):
    check("sync: the other computer's version is in history", "other computer" in r["log"][-1], r["log"][-1])
    other = versions(os.path.join(ROOT, "a", "data"), "chapters/e2e-chapter/MASTERY.md", "other computer")
    check("sync: that version holds the other computer's line", any("Edited on the second computer?" in t for t in other), len(other))
if (r := s2("a2-synced")):
    check("sync: a second sync is clean", r["log"][-1].strip() in ("note: up to date", "note: synced", "note: pushed", "note: pulled; nothing to push"), r["log"][-1])
    check("sync: the shared copy now has this computer's line", "Edited on the first computer?" in git_show(os.path.join(ROOT, "a", "remote.git"), "chapters/e2e-chapter/MASTERY.md"), "")
    check("sync: history from both computers is in the shared copy", "\n" in git_show(os.path.join(ROOT, "a", "remote.git"), "config.json"), "")

# Killed outright while typing, then started on damaged files.
check("crash: the app was killed mid-typing", os.path.exists(os.path.join(ROOT, "a2", "killed")), "")
s3 = session_steps("a3")
if (r := s3("a3-start")):
    whole = "\n".join(r["log"])
    check("crash: text typed before the kill is still there", "Typed just before the crash?" in r["mastery"], r["mastery"][-200:])
    check("crash: unsaved text from the safety copy is brought back and said so", "Recovered from the safety copy?" in r["mastery"] and "were brought back" in whole, r["log"][-3:])
    check("crash: unsaved chapter text is brought back too", "Recovered chapter text." in r["excerptEditor"] and "Unsaved excerpt text" in whole, (r["excerptEditor"][-120:], r["log"][-3:]))
    lost, title = read("a", "broken-pair").split("\n")
    put_back = [l for l in r["log"] if "put back from the last version kept" in l]
    check("a finished chapter that lost its text gets it back at start, and is told", bool(put_back) and "(text)" in put_back[0] and put_back[0].count("(text)") == 1, put_back or r["log"][-3:])
    try:
        lt = json.load(open(os.path.join(ROOT, "a", "lost-topics.json")))
    except FileNotFoundError:
        lt = {"gone": "", "cut": "", "texts": {}, "lost_text": ""}
    now = lambda c, f="MASTERY.md": read("a", "data", "chapters", c, f)
    check("topics deleted from disk are put back exactly", lt["gone"] != "" and now(lt["gone"]) == lt["texts"].get(lt["gone"]), now(lt["gone"])[:80])
    check("topics cut to nothing on disk are put back exactly", lt["cut"] != "" and now(lt["cut"]) == lt["texts"].get(lt["cut"]), now(lt["cut"])[:80])
    check("the lost chapter text is back, word for word", lt["lost_text"] != "" and now(lost, "EXCERPT.md") == lt["lost_text"], now(lost, "EXCERPT.md")[:80])
    check("each repair is said in plain words", bool(put_back) and put_back[0].count("(topics)") == 2, put_back)
if (r := s3("a3-verify")):
    v = r["log"][-1]
    check("/verify counts the torn record and does not call that intact", "Everything is intact" not in v and "0 from a newer version, 1 damaged" in v and "chapters: topics and text are on disk" in v and "matched their checksum" in v and "Backups:" in v, v)
    check("damage: unreadable settings fall back to defaults and say so", "settings could not be read" in whole, r["log"][-3:])
    check("damage: a torn history record is skipped and said so", "1 record of study history is damaged on disk and was skipped. It is left in place" in whole and "newer version" not in whole, r["log"][-3:])
    check("damage: the app still opens the chapter", "Topics · E2E Chapter" in r["heads"][0], r["heads"][0])
check("damage: the unreadable settings are set aside, not thrown away", os.path.exists(os.path.join(ROOT, "a", "data", "config.damaged.json")), "")
if (r := s3("a3-drill")):
    check("damage: studying works afterwards", r["question"] != "", r["log"][-1])
if (r := s3("a3-synced")):
    check("damage: sync works afterwards", "sync failed" not in r["status"] and not r["log"][-1].startswith("error"), r["log"][-1])
    check("crash: recovered text was saved by :w", "Recovered from the safety copy?" in read("a", *TOPICS), read("a", *TOPICS)[-200:])
check("two copies: a second window says the app is already open", "already open" in read("a3", "second-copy.log"), read("a3", "second-copy.log")[-200:])
check("two copies: a command-line import is refused while the app is open", read("a3", "second-import.status").strip() not in ("", "0") and "open" in read("a3", "second-import.log"), read("a3", "second-import.log")[-200:])
bad = [f for f in glob.glob(os.path.join(ROOT, "*", "data", "**", "*"), recursive=True) if os.path.isfile(f) and ("<<<<<<< " in open(f, errors="replace").read() or ".tmp-" in f)]
check("no file is left with merge markers or half written", not bad, bad)

# Books, sections and chapters (session d, then a later start of it).
# Nothing is lost: the versions travel with sync, and a backup is made apart from both.
hist = subprocess.run(["git", "--git-dir", os.path.join(ROOT, "a", "remote.git"), "ls-tree", "-r", "--name-only", "main", "history"], capture_output=True, text=True).stdout.split()
check("the history of versions is pushed with everything else", sum(1 for f in hist if f.startswith("history/texts/")) >= 46 and any(f.endswith(".jsonl") for f in hist), len(hist))
texts = glob.glob(os.path.join(ROOT, "a", "data", "history", "texts", "*"))
import hashlib
check("every kept version is stored under its own checksum", len(texts) >= 46 and all(hashlib.sha256(open(t, "rb").read()).hexdigest() == os.path.basename(t) for t in texts), len(texts))
# One a day: two when the run crosses midnight.
check("a backup archive is made apart from the data folder", len(glob.glob(os.path.join(ROOT, "a", "backups", "mr-forge-fire-*.tar.gz"))) in (1, 2), glob.glob(os.path.join(ROOT, "a", "backups", "*")))
check("the old per-computer history folder is no longer written", not os.path.isdir(os.path.join(ROOT, "a", "config", "mr_forge_fire", "history")), "")
sd = session_steps("d")
clean = lambda rows: [l.replace("> ", "", 1) if l.lstrip().startswith("> ") else l for l in rows]
def under(rows, parent):
    """Names directly under `parent` in a tree as shown."""
    rows = clean(rows)
    at = next((i for i, l in enumerate(rows) if l.strip() == parent), -1)
    if at < 0:
        return None
    depth = len(rows[at]) - len(rows[at].lstrip())
    out = []
    for l in rows[at + 1:]:
        d = len(l) - len(l.lstrip())
        if d <= depth:
            break
        if d == depth + 2:
            out.append(l.strip())
    return out
TREE_TOPICS = ("d", "data", "chapters", "tree-chapter-one", "MASTERY.md")
if (r := sd("t-start")):
    t = clean(r["tree"])
    check("tree: imported chapters arrive under their books", any(l == "OS" for l in t) or sum(1 for l in t if not l.startswith(" ")) >= 3, t[:12])
    check("tree: the chapter you were in is the first row", r["tree"][0].startswith("> Continue: "), r["tree"][:2])
if (r := sd("t-book")):
    check("B makes a book that exists before any chapter", "Test Book" in clean(r["tree"]) and under(r["tree"], "Test Book") == [] and "Book “Test Book” made" in r["status"], (r["status"].replace("\n", " / "), [l for l in r["tree"] if "Test" in l]))
if (r := sd("t-book-twice")):
    check("the same name twice is refused", "already there" in r["status"] and sum(1 for l in clean(r["tree"]) if l.lower() == "test book") == 1, r["status"].replace("\n", " / "))
if (r := sd("t-section")):
    check("s makes a section in the book", under(r["tree"], "Test Book") == ["Part One"], under(r["tree"], "Test Book"))
if (r := sd("t-chapter")):
    check("a starts a chapter there, in editing, filed under it", "mastery" in r["layout"] and r["focus"] == "ed-mastery" and "Tags: Test Book::Part One" in r["mastery"] and "in Test Book › Part One" in r["status"], (r["layout"], r["focus"], r["mastery"][:60], r["status"].replace("\n", " / ")))
if (r := sd("t-done")):
    check("the new chapter is finished as a pair", "Finished · 1 topic in rotation" in r["status"], r["status"].replace("\n", " / "))
if (r := sd("t-home")):
    check("Home shows it in its section", under(r["tree"], "Part One") == ["Tree Chapter One"] and r["tree"][0] == "> Continue: Tree Chapter One", (r["tree"][0], under(r["tree"], "Part One")))
if (r := sd("t-quiz")):
    check("q on a book quizzes what is in it", r["question"].startswith("tree-chapter-one/") and r["focus"] == "ed-answer", (r["question"][:60], r["focus"], r["status"].replace("\n", " / ")))
if (r := sd("t-book-not-empty")):
    check("a book that holds something is not deleted", "is not empty" in r["status"] and "Test Book" in clean(r["tree"]), r["status"].replace("\n", " / "))
if (r := sd("t-section-renamed")):
    check("renaming a section takes its chapter along", under(r["tree"], "Part 1") == ["Tree Chapter One"] and "Part One" not in clean([l.strip() for l in r["tree"]]), r["tree"][:8])
    check("the open chapter's topics follow the rename", "Tags: Test Book::Part 1" in r["mastery"], r["mastery"][:60])
if (r := sd("t-carrying")):
    check("m picks a row up and says how to put it down", "Moving Tree Chapter One" in r["status"] and "Enter" in r["side"].split("Moving")[-1], r["status"].replace("\n", " / "))
if (r := sd("t-moved")):
    check("Enter on a book puts the carried chapter there", "Tree Chapter One" in (under(r["tree"], "Test Book") or []) and under(r["tree"], "Part 1") == [], (under(r["tree"], "Test Book"), r["status"].replace("\n", " / ")))
if (r := sd("t-undone")):
    check("u takes the move back", under(r["tree"], "Part 1") == ["Tree Chapter One"] and "Taken back" in r["status"], (under(r["tree"], "Part 1"), r["status"].replace("\n", " / ")))
if (r := sd("t-drag-marks")):
    check("a drag highlights where it would drop", any("drop-into" in m for m in r["marks"] or []), r["marks"])
if (r := sd("t-dragged-in")):
    check("dragging a section onto another moves it there with what is in it", under(r["tree"], "Part 1") == ["MSP430", "Tree Chapter One"] and len(under(r["tree"], "MSP430") or []) >= 1, (under(r["tree"], "Part 1"), under(r["tree"], "MSP430"), r["status"].replace("\n", " / ")))
if (r := sd("t-dragged-chapter")):
    names = under(r["tree"], "Part 1") or []
    check("dragging a chapter onto a section moves it there", len(names) == 3 and names[1].startswith("03 Input Output") and names[2] == "Tree Chapter One", (names, r["status"].replace("\n", " / ")))
if (r := sd("t-reordered")):
    names = under(r["tree"], "Part 1") or []
    check("dragging between rows orders them", len(names) == 3 and names[1] == "Tree Chapter One" and names[2].startswith("03 Input Output"), names)
if (r := sd("t-nudged")):
    names = under(r["tree"], "Part 1") or []
    check("Alt+j moves a row down one", len(names) == 3 and names[2] == "Tree Chapter One" and names[1].startswith("03 Input Output"), (names, r["status"].replace("\n", " / ")))
if (r := sd("t-drop-refused")):
    check("a book cannot be dropped into itself", "cannot go inside itself" in r["status"] and "Test Book" in clean(r["tree"]), r["status"].replace("\n", " / "))
if (r := sd("t-drop-outside")) and (b := sd("t-drop-refused")):
    check("a drop outside the list changes nothing", clean(r["tree"]) == clean(b["tree"]), "")
if (r := sd("t-menu-book")):
    check("right-click on a book offers what a book can do, with keys", "New chapter here a" in r["menu"] and "New section s" in r["menu"] and "Quiz q" in r["menu"] and "Delete d" in r["menu"], r["menu"])
if (r := sd("t-menu-chapter")):
    check("right-click on a chapter offers open, quiz, move, rename, delete, and no second name for opening", all(any(m.startswith(w) for m in r["menu"]) for w in ("Open", "Quiz", "Move", "Rename", "Delete")) and not any(m.startswith("Edit") for m in r["menu"]), r["menu"])
if (r := sd("t-chapter-renamed")):
    check("a chapter renamed from the menu keeps its place", "Tree Chapter Renamed" in (under(r["tree"], "Part 1") or []) and r["menu"] == [], (under(r["tree"], "Part 1"), r["status"].replace("\n", " / ")))
check("a renamed chapter is still the same chapter on disk", read("d", "data", "chapters", "tree-chapter-one", "EXCERPT.md").startswith("# Tree Chapter"), read("d", "data", "chapters", "tree-chapter-one", "EXCERPT.md")[:60])
if (r := sd("t-delete-ask")):
    check("delete acts at once, names the chapter and what it holds, and says how to take it back", "“Tree Chapter Renamed” deleted" in r["status"] and "1 topics, 1 reviews" in r["status"] and "u or /undo takes it back" in r["status"] and "Tree Chapter Renamed" not in " ".join(r["tree"]) and r["homeConfirm"] == "", (r["status"].replace("\n", " / "), r["homeConfirm"]))
if (r := sd("t-delete-kept")):
    check("u takes the delete back: the chapter is where it was", "Tree Chapter Renamed" in (under(r["tree"], "Part 1") or []) and r["app"]["removed"] == [], (r["status"].replace("\n", " / "), r["app"]["removed"]))
if (r := sd("t-deleted")):
    check("deleted again: gone from the tree, said so", "Tree Chapter Renamed" not in " ".join(r["tree"]) and "deleted" in r["status"] and "/removed" in r["status"], (r["status"].replace("\n", " / "), r["tree"][:4]))
    check("deleting the open chapter leaves Home with no chapter open", r["focus"] == "side-home" and "Tree Chapter" not in r["heads"][0], (r["focus"], r["heads"][0]))
check("a deleted chapter's files are all still there", "What is a tree made of?" in read(*TREE_TOPICS) and "books, sections and chapters" in read("d", "data", "chapters", "tree-chapter-one", "EXCERPT.md"), "")
if (r := sd("t-name-taken")):
    check("a deleted chapter's name is not silently reused", "deleted chapter has that name" in r["status"], r["status"].replace("\n", " / "))
if (r := sd("t-drill-after-delete")):
    check("a deleted chapter is not asked", not r["question"].startswith("tree-chapter-one/"), r["question"][:60])
if (r := sd("t-removed-list")):
    check("/removed lists it with what it holds", "Tree Chapter Renamed" in r["log"][-1] and "1 topics, 1 reviews" in r["log"][-1], r["log"][-1])
if (r := sd("t-restored")):
    check("/removed <n> brings it back where it was", "Tree Chapter Renamed" in (under(r["tree"], "Part 1") or []), under(r["tree"], "Part 1"))
if (r := sd("t-continue-row")):
    check("Home leads with the chapter to continue", r["tree"][0] == "> Continue: Tree Chapter Renamed", r["tree"][:2])
if (r := sd("t-continued")):
    check("Enter continues it: its next topic, or that all were passed today", r["focus"] == "ed-answer" and "mastery" not in r["layout"] and (r["question"].startswith("tree-chapter-one/") or "was passed today" in r["log"][-1]), (r["question"][:60], r["focus"], r["log"][-1][:120]))
if (r := sd("t-delete-cmd")):
    check("/delete acts at once and says how to take it back", "Tree Chapter Renamed" in r["log"][-1] and "/undo takes it back" in r["log"][-1] and "nothing is erased" in r["log"][-1], r["log"][-1])
if (r := sd("t-delete-cmd-undone")):
    check("/undo takes the delete back and the chapter is open again", "Tree Chapter Renamed" in r["heads"][0] and r["app"]["removed"] == [] and "open again" in r["status"], (r["heads"][0], r["status"].replace("\n", " / ")))
if (r := sd("t-commands")):
    t = clean(r["tree"])
    check("/move, /rename, /section and /book do the same from the prompt", "Tree Chapter Final" in (under(r["tree"], "Test Book") or []) and "Wing" in (under(r["tree"], "Test Book") or []) and "Shelf Two" in t, (under(r["tree"], "Test Book"), [l for l in t if not l.startswith(" ")]))
if (r := sd("t-empty-book-gone")):
    check("an empty book is deleted", "Shelf Two" not in clean(r["tree"]) and "removed" in r["status"], r["status"].replace("\n", " / "))
if (r := sd("t-synced")):
    check("the tree syncs", "sync failed" not in r["status"] and not r["log"][-1].startswith("error"), r["log"][-1])
try:
    dev = read("d", "config", "mr_forge_fire", "device").strip()
    tree_log = jl(os.path.join(ROOT, "d", "data", "log", dev + ".jsonl"))
except FileNotFoundError:
    tree_log = []
kinds = [e.get("type") for e in tree_log]
check("every change to the tree is one line in the log", all(k in kinds for k in ("shelf", "shelf_moved", "chapter_placed", "chapter_removed", "ordered")), sorted(set(kinds)))
gone = [e["removed"] for e in tree_log if e.get("type") == "chapter_removed" and e.get("chapter") == "tree-chapter-one"]
check("every delete and every taking back is in the log, and the chapter ends up there", gone == [True, False] * (len(gone) // 2) and len(gone) >= 4, gone)
revs = [e for e in tree_log if e.get("type") == "review" and e.get("key", "").startswith("tree-chapter-one/")]
check("a restored chapter still has its reviews", len(revs) >= 1, len(revs))
pushed = subprocess.run(["git", "--git-dir", os.path.join(ROOT, "d", "remote.git"), "show", "main:chapters/tree-chapter-one/MASTERY.md"], capture_output=True, text=True).stdout
check("the pushed topics carry the chapter's place", "Tags: Test Book\n" in pushed, pushed[:60])
if (r := sd("t-test-made")):
    check("a chapter just made is the first row of the list, selected", r["tree"][0].startswith("> Continue: test"), r["tree"][:2])
if (r := sd("t-continue-renamed")):
    check("rename works on the row of the chapter you were in", r["tree"][0].startswith("> Continue: test two"), (r["tree"][:2], r["status"]))
if (r := sd("t-continue-moved")):
    check("move works on the row of the chapter you were in", any(t.startswith("test two") for t in (under(r["tree"], "Test Book") or [])), (under(r["tree"], "Test Book"), r["status"]))
if (r := sd("t-continue-delete-ask")):
    check("delete on that row names what went and how to take it back", "test two" in r["status"] and "takes it back" in r["status"], r["status"])
if (r := sd("t-continue-deleted")):
    check("and deletes it: gone from the list, kept in /removed", not any("test two" in t for t in r["tree"]) and "deleted" in r["status"], (r["tree"][:3], r["status"]))
    check("a deleted chapter's files are still on disk", os.path.exists(os.path.join(ROOT, "d", "data", "chapters", "test", "MASTERY.md")), "")
if (r := sd("t-nothing-to-delete")):
    check("a key with nothing to act on says what it needs", "Pick a chapter" in r["status"], r["status"])
sd2 = session_steps("d2")
if (r := sd2("t2-start")):
    check("the tree is the same after a restart", "Tree Chapter Final" in (under(r["tree"], "Test Book") or []) and "Wing" in (under(r["tree"], "Test Book") or []), under(r["tree"], "Test Book"))
    check("a move cut short is finished at start: the file follows the log", "Tags: Test Book\n" in read(*TREE_TOPICS) and "Somewhere" not in read(*TREE_TOPICS), read(*TREE_TOPICS)[:60])
    check("finishing it loses nothing else in the file", read(*TREE_TOPICS).split("\n", 1)[1] == read("d", "tags-before").split("\n", 1)[1], "")
if (r := sd2("t2-quiz")):
    check("the book is still quizzable after a restart", r["question"] != "" and "Somewhere" not in r["question"], (r["question"][:60], r["log"][-1][:120]))

for name, most in (("a", 5), ("b", 3), ("c", 3)):
    try:
        n = int(open(os.path.join(ROOT, name, "editors.count")).read())
    except (FileNotFoundError, ValueError):
        n = -1
    check(f"editors: no stray Neovim processes in session {name}", 2 <= n <= most, n)

# Every main view in both themes: nothing to click under 24 px, no text under the contrast minimum.
look = session_steps("look")
for theme in ("dark", "light"):
    for view in ("study", "home", "chapters", "cards", "goals", "today", "todo", "help", "tags", "settings", "palette", "which"):
        r = look(f"inv-{theme}-{view}")
        if r:
            check(f"look: {view} in {theme}: every click target is at least 24 px", not r["inv"]["small"], r["inv"]["small"])
            check(f"look: {view} in {theme}: all text meets the contrast minimum", not r["inv"]["faint"], r["inv"]["faint"])

# Every item of every right-click menu, each change by command, every refusal.
sm = session_steps("m")
if sm("m-end"):
    bare = lambda r: [re.sub(r" \[.*\]$", "", t.replace("> ", "", 1)).strip() for t in r["tree"] if not t.lstrip("> ").startswith("Continue: ")]
    kids = lambda r, parent: [re.sub(r" \[.*\]$", "", t) for t in (under(r["tree"], parent) or [])]
    said = lambda r: r["status"].replace("\n", " / ")
    menu_checks = [
        ("m-new-section", "menu, book: New section", lambda r: "Part A" in kids(r, "Menu Book")),
        ("m-new-book", "menu, book: New book", lambda r: "Menu Shelf" in bare(r)),
        ("m-new-chapter", "menu, section: New chapter here opens it for editing", lambda r: r["focus"] == "ed-mastery" and "in Menu Book › Part A" in said(r)),
        ("m-chapter-rename", "menu, chapter: Rename", lambda r: "Menu Chapter Two" in kids(r, "Part A") and "Menu Chapter" not in bare(r)),
        ("m-chapter-move", "menu, chapter: Move to", lambda r: "Menu Chapter Two" in kids(r, "Menu Shelf") and "Menu Chapter Two" not in kids(r, "Part A")),
        ("m-chapter-quiz-asked", "menu, chapter: Quiz asks one of its topics", lambda r: r["focus"] == "ed-answer" and "question open" in said(r)),
        ("m-chapter-editing", "chapters view, chapter: e shows its topics", lambda r: r["focus"] == "ed-mastery" and r["app"]["layout"] == "Mastery" and r["app"]["chapter"] == "menu-chapter"),
        ("m-chapter-opened", "menu, chapter: Open goes to its topics, ready to type", lambda r: r["focus"] == "ed-mastery" and r["app"]["layout"] == "Mastery" and r["app"]["chapter"] == "menu-chapter"),
        ("m-chapter-sibling", "menu, chapter: New chapter here lands beside it", lambda r: "in Menu Shelf" in said(r) and r["app"]["chapter"] == "menu-sibling"),
        ("m-section-rename", "menu, section: Rename keeps what is in it", lambda r: kids(r, "Part B") == ["Menu Inner"] and "Part A" not in bare(r)),
        ("m-section-move", "menu, section: Move takes what is in it along", lambda r: "Part B" in kids(r, "Menu Shelf") and kids(r, "Part B") == ["Menu Inner"] and kids(r, "Menu Book") == []),
        ("m-section-quiz-asked", "menu, section: Quiz with nothing finished says so", lambda r: "can be asked yet" in said(r)),
        ("m-section-delete-full", "menu, section: Delete refuses while it holds a chapter", lambda r: "is not empty" in said(r) and "Part B" in bare(r)),
        ("m-section-new-section", "menu, section: New section goes inside it", lambda r: "Deep" in kids(r, "Part B")),
        ("m-section-delete-empty", "menu, section: Delete removes an empty one", lambda r: "Deep" not in bare(r) and "removed" in said(r)),
        ("m-book-delete-full", "menu, book: Delete refuses while it holds anything", lambda r: "is not empty" in said(r) and "Menu Shelf" in bare(r)),
        ("m-book-delete-empty", "menu, book: Delete removes an empty one", lambda r: "Menu Book" not in bare(r)),
        ("m-book-back", "u brings the book back", lambda r: "Menu Book" in bare(r)),
        ("m-continue-rename", "menu, the chapter you were in: Rename", lambda r: r["tree"][0].lstrip("> ").startswith("Continue: Menu Sibling Two") and "Menu Sibling Two" in kids(r, "Menu Shelf")),
        ("m-continue-move", "menu, the chapter you were in: Move to", lambda r: "Menu Sibling Two" in kids(r, "Menu Book")),
        ("m-continue-delete-ask", "menu, the chapter you were in: Delete says what went and how to take it back", lambda r: "Menu Sibling Two" in r["status"] and "takes it back" in r["status"]),
        ("m-continue-delete", "and deletes it, keeping it in /removed", lambda r: "Menu Sibling Two" not in bare(r) and r["app"]["removed"] == ["menu-sibling"] and r["app"]["chapter"] in (None, "None")),
        ("m-restored", "/removed brings it back where it was", lambda r: "Menu Sibling Two" in kids(r, "Menu Book") and r["app"]["removed"] == []),
        ("c-made", "by command: /book, /section, /move, /rename", lambda r: kids(r, "Command Book") == ["First"] and kids(r, "First") == ["Command Sibling"]),
        ("c-section-beside", "by command: /section with a bare name goes where the chapter is", lambda r: "Second" in kids(r, "First")),
        ("c-deleted", "by command: /delete does it at once", lambda r: "Command Sibling" not in bare(r) and r["app"]["removed"] == ["menu-sibling"]),
        ("c-restored", "by command: /removed 1 brings it back", lambda r: "Command Sibling" in kids(r, "First") and r["app"]["removed"] == []),
        ("r-book-twice", "refused: a book name already there, whatever its case", lambda r: r["same"] and "already there" in said(r)),
        ("r-bad-name", "refused: a name with ::", lambda r: r["same"] and "cannot contain" in said(r)),
        ("r-empty-name", "refused: an empty name", lambda r: r["same"]),
        ("r-book-twice-cmd", "refused by command: a book already there", lambda r: r["same"] and "already there" in said(r)),
        ("r-section-nowhere", "refused by command: a section in a book that does not exist", lambda r: r["same"] and "no “Nowhere”" in said(r)),
        ("r-move-nowhere", "refused by command: a move with no chapter open", lambda r: r["same"]),
        ("r-into-itself", "refused: a book moved into its own section", lambda r: r["same"] and "inside itself" in said(r)),
        ("r-book-not-empty", "refused: deleting a book that holds something", lambda r: r["same"] and "is not empty" in said(r)),
        ("r-rename-clash", "refused: renaming a book to a name already there", lambda r: r["same"] and "already there" in said(r)),
        ("r-move-cancel", "Esc cancels a move", lambda r: r["same"] and "cancelled" in said(r)),
        ("r-delete-kept", "a delete taken back with u leaves everything as it was", lambda r: r["same"] and "Taken back" in said(r)),
        ("r-deleted-name", "refused: a new chapter under a deleted chapter's name", lambda r: "deleted chapter has that name" in said(r) and r["app"]["removed"] == ["menu-inner"]),
        ("m-end", "after all of it, everything is intact", lambda r: any("Everything is intact" in e for e in r["feed"][-3:]) and r["app"]["removed"] == [] and "Menu Inner" in kids(r, "Part B")),
    ]
    for label, name, ok in menu_checks:
        r = sm(label)
        try:
            good = bool(r) and r.get("did", True) is not False and ok(r)
        except Exception as e:
            good = False
        check("chapters view · " + name, good, (said(r), [t for t in r["tree"] if any(w in t for w in ("Menu", "Part", "Command", "Deep", "First", "Second"))]) if r else "step missing")
    errors = sorted({e for line in open(os.path.join(ROOT, "m", "report.jsonl")) for e in json.loads(line).get("feed", []) if e.startswith("error")})
    check("chapters view · no error line anywhere in it", not errors, errors[:2])
else:
    check("chapters view · the menu lane ran to its end", False, "no m-end step")

# History written by a later version of the app is not damage, and is left alone.
sn = session_steps("n")
if sn("n-end"):
    said = lambda r: r["status"].replace("\n", " / ")
    errs = lambda r: [e for e in r["feed"] if e.startswith("error")]
    NEWER = "written by a newer version of Mr. Forge Fire. Update to see it. Nothing is lost."
    r = sn("n-start")
    check("newer history · at start it is called what it is, once", sum(NEWER in e for e in errs(r)) == 1, errs(r))
    check("newer history · the one damaged record is reported apart, by count", any("1 record of study history is damaged on disk" in e for e in errs(r)) and not any("could not be read" in e for e in r["feed"]), errs(r))
    r = sn("n-verify")
    check("newer history · /verify gives the three counts", any("from a newer version, 1 damaged" in e and " 2 from a newer version" in e for e in r["feed"][-3:]) and not any("Everything is intact" in e for e in r["feed"][-3:]), r["feed"][-1][-400:])
    before = sn("n-home")["tree"]
    bare = lambda r: [t.replace("> ", "", 1) for t in r["tree"]]
    for label, what in (("n-book-key", "B"), ("n-book-command", "/book"), ("n-section-command", "/section"), ("n-move-command", "/move"), ("n-nudge-key", "J"), ("n-undo-key", "u")):
        r = sn(label)
        held = bool(r) and any("held until you update" in e for e in errs(r)[-1:]) and "Held" not in " ".join(r["tree"])
        if label == "n-book-key":
            held = held and r.get("asked") is False
        if label in ("n-nudge-key", "n-undo-key", "n-book-key"):
            held = held and bare(r) == [t.replace("> ", "", 1) for t in before]
        check(f"newer history · {what} is held, and says why", held, (errs(r)[-1:], r.get("asked")) if r else "step missing")
    r = sn("n-new-chapter")
    check("newer history · a new chapter can still be written and saved", r["app"]["chapter"] == "newer-chapter" and "What still works?" in read("n", "data", "chapters", "newer-chapter", "MASTERY.md"), said(r))
    r = sn("n-drill")
    check("newer history · studying goes on", "question open" in said(r), said(r))
    r = sn("n-end")
    check("newer history · the later computer's file is byte for byte as it was, after a sync", open(os.path.join(ROOT, "n", "data", "log", "later-computer.jsonl"), "rb").read() == open(os.path.join(ROOT, "n", "later-before.jsonl"), "rb").read() and "later-computer.jsonl" in subprocess.run(["git", "-C", os.path.join(ROOT, "n", "remote.git"), "ls-tree", "-r", "--name-only", "main"], capture_output=True, text=True).stdout)
    had = set(open(os.path.join(ROOT, "n", "log-before.jsonl")).read().splitlines())
    mine = [l for f in glob.glob(os.path.join(ROOT, "n", "data", "log", "*.jsonl")) for l in open(f).read().splitlines() if l not in had]
    check("newer history · nothing about books or sections was written meanwhile", not any('"type":"' + k + '"' in l for l in mine for k in ("shelf", "shelf_moved", "ordered")) and len(mine) > 0, len(mine))
    check("newer history · every record this build writes carries its checksum", all(re.search(r',"crc":"[0-9a-f]{8}"}$', l) for l in mine if '"v":1' in l) and any('"v":1' in l for l in mine), len(mine))
else:
    check("newer history · the session ran to its end", False, "no n-end step")

# No session, lane or walk may ever crash the app.
crashed = [os.path.basename(os.path.dirname(f)) for f in sorted(glob.glob(os.path.join(ROOT, "*", "app.log"))) if "panicked at" in open(f, errors="replace").read()]
check("the app never crashed, in any session or lane", not crashed, crashed)

# The deep lanes, when they ran: editor states against operations, pane pairs, random walks.
# The Home page, the chapters side pane, one click to a chapter's topics, and the prompt's Tab and Enter.
sh = session_steps("h")
if sh("h-end"):
    said = lambda r: r["status"].replace("\n", " / ")
    on = lambda r: [s for s in r["slash"] if s.startswith("> ")]
    r = sh("h-start")
    check("home · the app opens on the Home page with the keyboard in the list", r["app"]["home"] and r["shown"] == ["Chapters", "Tutor"] and r["focus"] == "side-home", (r["shown"], r["focus"]))
    check("home · the editors are alive behind it, so opening a chapter does not start them again", set(r["editors"]) >= {"topics", "answer"}, list(r["editors"]))
    r = sh("h-kept-home")
    check("home · what is half typed at the prompt survives going to Home", r["input"] == "/half typed" and r["app"]["home"], r["input"])
    r = sh("h-earlier-line")
    check("home · the prompt still has its earlier lines after changing view", r["input"] in ("/home", "/today"), r["input"])
    r = sh("h-study")
    check("home · /study typed on the Home page goes to studying", not r["app"]["home"] and r["shown"] == ["Answer", "Tutor"], r["shown"])
    r = sh("h-cha-enter")
    check("prompt · /cha and Enter opens the chapters", "Chapters" in r["shown"] and r["focus"] == "side-home" and r["input"] == "" and not any("No command" in e for e in r["feed"]), (r["shown"], r["feed"][-1:]))
    r = sh("h-cha-tab")
    check("prompt · /cha and Tab finishes the word", r["input"].strip() == "/chapters", r["input"])
    r = sh("h-cha-tab-enter")
    check("prompt · Tab then Enter opens the chapters", "Chapters" in r["shown"] and r["focus"] == "side-home" and r["input"] == "", (r["shown"], r["focus"]))
    r = sh("h-dr-tab")
    check("prompt · Tab first fills in what every match shares", r["input"] == "/drill" and len(r["slash"]) >= 3, (r["input"], r["slash"]))
    a, b, c, d = sh("h-dr-tab2"), sh("h-dr-down"), sh("h-dr-up"), sh("h-dr-back")
    check("prompt · Tab again takes the first match, shown as chosen", a["input"].strip() == "/drill" and on(a)[:1] and on(a)[0].startswith("> /drill"), (a["input"], on(a)))
    check("prompt · Down moves to the next match and Up back", b["input"].strip() != a["input"].strip() and b["input"].startswith("/drill") and c["input"] == a["input"], (a["input"], b["input"], c["input"]))
    check("prompt · exactly one match is marked as chosen at a time", all(len(on(x)) == 1 for x in (a, b, c, d)), [on(x) for x in (a, b, c, d)])
    check("prompt · Shift+Tab goes round to the last match", d["input"].startswith("/drill") and d["input"] not in (a["input"], b["input"]), d["input"])
    r = sh("h-dr-esc")
    check("prompt · Esc puts back what was typed and stops nothing", r["input"] == "/drill" and "stopped" not in said(r), (r["input"], said(r)))
    r = sh("h-d-enter")
    check("prompt · a command that could be several is not guessed: it says which", r["input"] == "/d" and "could be" in said(r) and "/drill" in said(r) and "/done" in said(r) and not any("No command" in e for e in r["feed"]), said(r))
    check("prompt · and nothing ran: no question, no chapter finished", "question open" not in said(r) and r["question"] == "", said(r))
    r = sh("h-new-wait")
    check("prompt · a command that needs a name waits for it", r["input"] == "/new " and r["app"]["chapters"] == sh("h-start")["app"]["chapters"], r["input"])
    r = sh("h-book-wait")
    check("prompt · an unfinished command that needs a name is finished and waits", r["input"] == "/book " and r["app"]["shelves"] == sh("h-start")["app"]["shelves"], r["input"])
    r = sh("h-open-offers")
    names = [s.replace("> ", "", 1) for s in r["slash"] if "chapter" in s]
    starts = [i for i, n in enumerate(names) if n.lower().startswith("over")]
    words = [i for i, n in enumerate(names) if not n.lower().startswith("over") and any(w.lower().startswith("over") for w in re.split(r"[^A-Za-z0-9]+", n))]
    check("prompt · chapter names are offered, the closest first", names and words and (not starts or max(starts) < min(words)) and words == list(range(min(words), min(words) + len(words))), names[:6])
    r = sh("h-open-words")
    check("prompt · a chapter is found by any of its words in any order", any("MSP430" in s and "Overview" in s for s in r["slash"]), r["slash"][:4])
    r = sh("h-open-words-enter")
    check("prompt · Tab then Enter opens that chapter", "msp430" in (r["app"]["chapter"] or "") and "MSP430" in said(r), (r["app"]["chapter"], sh("h-open-words-tab")["input"]))
    r = sh("h-chapters-side")
    check("home · /chapters while working is a pane beside the work", not r["app"]["home"] and r["shown"][-1] == "Chapters" and len(r["shown"]) == 3 and r["focus"] == "side-home", r["shown"])
    r = sh("h-home-page")
    check("home · /home is the whole page: the chapters above the tutor", r["app"]["home"] and r["shown"] == ["Chapters", "Tutor"] and r["focus"] == "side-home", r["shown"])
    r = sh("h-chapters-on-home")
    check("home · /chapters on the Home page keeps to the page, in the list", r["app"]["home"] and r["shown"] == ["Chapters", "Tutor"] and r["focus"] == "side-home", r["shown"])
    r = sh("h-click-book")
    check("home · one click on a book only picks it", r["app"]["home"] and r["bookName"] and r["picked"] == r["bookName"] and r["focus"] == "side-home", (r["picked"], r["bookName"], r["focus"]))
    r = sh("h-click-chapter")
    check("home · one click on a chapter opens its topics with the keyboard in them", "transistors" in r["app"]["chapter"] and r["shown"] == ["Topics", "Tutor"] and r["focus"] == "ed-mastery" and r["app"]["layout"] == "Mastery" and not r["app"]["home"], (r["app"]["chapter"], r["shown"], r["focus"]))
    check("home · that pane is an ordinary editor on that chapter's topics", r["editors"].get("topics", {}).get("file", "").endswith("comparch-14-2-transistors/MASTERY.md") and r["editors"]["topics"].get("wins") == 1 and r["editors"]["topics"].get("buftype", "") == "", r["editors"].get("topics"))
    check("home · typing straight after the click lands in that chapter and is saved", "Typed straight after one click?" in read("h", "data", "chapters", "comparch-14-2-transistors", "MASTERY.md"), sh("h-click-typed")["mastery"][-200:])
    r = sh("h-click-mid-question")
    check("home · a click in the side pane with a question open opens that chapter's topics too", "msp430" in r["app"]["chapter"] and r["focus"] == "ed-mastery" and r["app"]["layout"] == "Mastery" and r["app"]["side"] == "None", (r["app"]["chapter"], r["focus"], r["app"]["side"]))
    typed = [d for d in os.listdir(os.path.join(ROOT, "h", "data", "chapters")) if "Typed after a click from the side pane?" in read("h", "data", "chapters", d, "MASTERY.md")]
    check("home · and what is typed there is saved in that chapter only", len(typed) == 1 and "msp430" in typed[0], typed)
    r = sh("h-click-continue")
    check("home · one click on the Continue row goes on with that chapter", not r["app"]["home"] and "msp430" in r["app"]["chapter"] and r["focus"] in ("ed-mastery", "ed-answer"), (r["app"]["chapter"], r["focus"]))
    r = sh("h-reset")
    check("home · /reset puts every pane back: no side pane, the chapter's own pane focused", r["app"]["side"] == "None" and r["focus"] in ("ed-mastery", "ed-answer") and "Reset" in said(r), (r["app"]["side"], r["focus"], said(r)))
    check("home · /reset leaves the editor an ordinary one, out of the odd state it was in", r["editors"]["topics"].get("wins") == 1 and r["editors"]["topics"].get("buftype", "") == "", r["editors"].get("topics"))
    kept = [d for d in os.listdir(os.path.join(ROOT, "h", "data", "chapters")) if "Typed just before a reset?" in read("h", "data", "chapters", d, "MASTERY.md")]
    check("home · /reset throws away nothing that was typed", len(kept) == 1, kept)
    r = sh("h-verify")
    check("home · /verify is clean after all of it", any("Everything is intact" in e for e in r["feed"][-3:]), r["feed"][-1][-300:])
    errors = [(k, e) for k in ("h-start", "h-study", "h-cha-enter", "h-click-chapter", "h-click-mid-question", "h-reset", "h-end") for e in sh(k)["feed"] if e.startswith("error")]
    check("home · no error line anywhere in it", not errors, errors[:2])

if glob.glob(os.path.join(ROOT, "deep-*")):
    import check_deep
    check_deep.run(ROOT, check)


# ---- every save is read back: a write that does not land is noticed and repaired ----
sr = session_steps("r")
if sr("rb-end"):
    topics = read("r", "data", "chapters", "readback-chapter", "MASTERY.md")
    check("read back · a save made the ordinary way is on disk", "First topic, saved the ordinary way?" in topics, topics[-200:])
    check("read back · the file was cut short behind a save by hand, and what was typed is on disk all the same", "Second topic, typed before a save by hand?" in topics, topics[-200:])
    check("read back · the same when the save came from leaving the pane", "Third topic, typed before leaving the pane?" in topics, topics[-200:])
    check("read back · the same when the save came from switching chapter", "Fourth topic, typed before switching chapter?" in topics, topics[-200:])
    check("read back · the cut-short file never stood in for the text", topics.strip() != "cut" and topics.count("topic,") == 4, topics[-200:])
    ed = sr("rb-by-hand")["editors"].get("topics", {})
    check("read back · the editor still holds the text and counts it as saved", "Second topic" in ed.get("text", "") and ed.get("modified") is False, ed)
    check("read back · no error was shown for it: the app put it right itself", not any(e.startswith("error") for st in ("rb-by-hand", "rb-on-leaving", "rb-on-switch") for e in sr(st)["feed"]), [e for e in sr("rb-on-switch")["feed"] if e.startswith("error")])
    check("read back · /verify finds everything intact afterwards", any("Everything is intact" in e for e in sr("rb-verify")["feed"][-1:]), sr("rb-verify")["feed"][-1:])
else:
    check("read back · the session ran to its end", False)

# ---- the study method: what comes after what ----
se = session_steps("e")
if se("me-end"):
    ev = [json.loads(l) for f in glob.glob(os.path.join(ROOT, "e", "data", "log", "*.jsonl")) for l in open(f) if l.strip()]
    item = {e["key"]: e.get("item", "") for e in ev if e.get("type") == "card_added"}
    key_of = lambda words: next((k for k, v in item.items() if words in v), None)
    table, tlb, fixed, frag = key_of("page table map"), key_of("TLB"), key_of("fixed sizes"), key_of("fragment externally")
    revs = sorted([e for e in ev if e.get("type") == "review" and e.get("grade")], key=lambda e: e["at"])
    first = lambda k, ok=False: next((e["at"] for e in revs if e["key"] == k and (not ok or e["grade"] in ("pass", "easy"))), None)
    check("method · the links are kept as ordinary tags on the topic", any(e.get("type") == "card_added" and e["key"] == tlb and "after::page-table" in e.get("tags", []) for e in ev), [e.get("tags") for e in ev if e.get("key") == tlb][:1])
    check("method · finishing a chapter points out a link that names nothing yet", any("no topic is named that yet" in e for e in se("me-top-done")["feed"][-1:]), se("me-top-done")["feed"][-1:])
    check("method · and a topic that asks more than one question", any("asks more than one question" in e and "frame" in e for e in se("me-base-done")["feed"][-1:]), se("me-base-done")["feed"][-1:])
    check("method · a chapter whose only topic is locked says what it waits for", any("Nothing to ask yet" in e and "page table map" in e and "not been recalled yet" in e for e in se("me-top-locked")["feed"][-1:]) and not se("me-top-locked")["question"], se("me-top-locked")["feed"][-1:])
    check("method · the locked topic was asked only after what it comes after was recalled", first(table, True) and first(tlb) and first(tlb) > first(table, True), (first(table, True), first(tlb)))
    check("method · two look-alike topics were not both begun on the same day", (first(fixed) is None) != (first(frag) is None), (first(fixed), first(frag)))
    asked = [se(f"me-all-{i}").get("asked", "") for i in range(10)]
    check("method · a mixed drill does not name the chapter before the answer", all(a.startswith("mixed · drill") for a in asked if a) and sum(1 for a in asked if a) >= 6, asked[:3])
    check("method · a drill of one chapter does name it", se("me-top-open").get("asked", "").startswith("Method Top · drill") or any("only topic in Method Top" in e for e in se("me-top-open").get("log", [])), (se("me-top-open").get("asked"), se("me-top-open").get("log", [])[-1:]))
    check("method · every answer was graded and counted", len(revs) >= 7 and "recalls today" in se("me-today")["side"], (len(revs), se("me-today")["side"][:120]))
    check("method · /verify finds everything intact", any("Everything is intact" in e for e in se("me-verify")["feed"][-1:]), se("me-verify")["feed"][-1:])
else:
    check("method · the session ran to its end", False)

# ---- Session w: work in progress by default, saving that syncs, closing by habit, the to-do list ----
sw = session_steps("w")
if sw("w-verify"):
    made = ["wip-by-key", "wip-by-mastery", "wip-by-new", "wip-by-text"]
    for name, slug, how in [("w-new", "wip-by-new", "/new"), ("w-mastery", "wip-by-mastery", "/mastery <title>"), ("w-text", "wip-by-text", "/text <title>"), ("w-key", "wip-by-key", "a on the chapter list")]:
        r = sw(name)
        check(f"wip · a chapter made by {how} starts as work in progress, marked WIP in its pane", slug in r["app"]["wip"] and "WIP" in r["heads"][0] and r["app"]["chapter"] == slug, (r["app"]["wip"], r["heads"][0]))
    r = sw("w-home")
    check("wip · the chapter list has an In progress section holding each of them, with the WIP mark", sorted(r["wip"]) == sorted("WIP " + t for t in ["Wip By Key", "Wip By Mastery", "Wip By New", "Wip By Text"]), r["wip"])
    check("wip · and each carries the mark in its own place in the list too", all(t in r["emblems"] for t in ["Wip By Key", "Wip By Mastery", "Wip By New", "Wip By Text"]), r["emblems"])
    r = sw("w-saved")
    topics = read("w", "data", "chapters", "wip-by-new", "MASTERY.md")
    check("wip · :w saves the topics and says the chapter is still in progress", "What is a marker topic?" in topics and "Second topic that builds on it?" in topics and "work in progress" in r["status"], (r["status"].replace("\n", " / "), topics[-160:]))
    sent = subprocess.run(["git", "--git-dir", os.path.join(ROOT, "w", "remote.git"), "show", "HEAD:chapters/wip-by-new/MASTERY.md"], capture_output=True, text=True).stdout
    r = sw("w-saved-synced")
    check("save · a few seconds after :w the saved text is on the other side, with no /sync typed", "What is a marker topic?" in sent and "synced" in r["status"] and not any("/sync" in e for e in r["log"]), (r["status"].replace("\n", " / "), sent[-120:]))
    r = sw("w-wq-editing")
    check("wip · :wq from editing goes back to studying, the chapter still in progress", r["app"]["layout"] == "Study" and "wip-by-new" in r["app"]["wip"] and r["shown"] == ["Answer", "Tutor"], (r["app"]["layout"], r["shown"]))
    r = sw("w-still-wip")
    check("wip · saving, :wq and going to another chapter and back never finish a chapter", r["app"]["wip"] == made, r["app"]["wip"])
    r = sw("w-done-refused")
    check("wip · /done without the chapter's text is refused, with the reason and what to do", "wip-by-new" in r["app"]["wip"] and "has no text" in r["log"][-1] and "/text" in r["log"][-1], r["log"][-1])
    r = sw("w-done")
    check("wip · /done with topics and text finishes it, and only that chapter", r["app"]["wip"] == [m for m in made if m != "wip-by-new"] and "WIP" not in r["heads"][0], (r["app"]["wip"], r["heads"][0], r["status"].replace("\n", " / ")))
    r = sw("w-home-after-done")
    check("wip · a finished chapter leaves the In progress section and loses the mark", "WIP Wip By New" not in r["wip"] and "Wip By New" not in r["emblems"] and len(r["wip"]) == 3, (r["wip"], r["emblems"]))
    r = sw("w-tags")
    check("method · the tags that link topics are not listed as subjects", "subject 1" in r["log"][-1] and "after::" not in r["log"][-1] and "name::" not in r["log"][-1], r["log"][-1][-200:])

    whole_ed = lambda r: [f"{k}: {v.get('wins')} windows, type {v.get('buftype')!r}" for k, v in r["editors"].items() if v.get("wins") != 1 or v.get("buftype") or not v.get("own") or not v.get("current")]
    r = sw("w-q-main")
    check("close · :q in a study pane closes nothing, saves, and says what is going on", r["shown"] == ["Answer", "Tutor"] and "study panes stay open" in r["status"] and "An answer I was writing." in r["answer"], (r["shown"], r["status"].replace("\n", " / ")))
    r = sw("w-q-zoom")
    check("close · :q in a zoomed pane brings the other panes back", not r["app"]["zoom"] and r["shown"] == ["Answer", "Tutor"] and "All panes are back" in r["status"], (r["app"]["zoom"], r["shown"]))
    ways = ["wq", "q!", "wq!", "qa", "qall", "wqa", "xa", "x", "close", "only", "hide", "cq", "exit", "bd", "qa!", "tabclose", "ZZ", "ZQ", "^Wc", "^Wq", "^Wo"]
    closing = {"wq", "q!", "wq!", "qa", "qall", "wqa", "xa", "x", "close", "cq", "exit", "ZZ", "ZQ"}
    bad = []
    for w in ways:
        r = sw(f"w-study-{w}")
        if not r:
            continue
        why = []
        if r["shown"] != ["Answer", "Tutor"] or r["app"]["layout"] != "Study": why.append(f"panes {r['shown']}")
        if r["focusedPanes"] != ["Answer"] or r["focus"] != "ed-answer": why.append(f"focus {r['focus']} {r['focusedPanes']}")
        if whole_ed(r): why.append("; ".join(whole_ed(r)))
        if "An answer I was writing." not in r["answer"]: why.append("the answer being written is gone")
        if any(e.startswith("error") or "No command" in e for e in r["log"]): why.append([e[:80] for e in r["log"] if e.startswith("error") or "No command" in e][-1])
        if w in closing and "study panes stay open" not in r["status"]: why.append(f"said {r['status']!r}"[:120])
        if why: bad.append((w, why))
    check(f"close · {len(ways)} ways of leaving a study pane by habit: the panes, the focus, the editor and the answer are all as they were", not bad, bad[:3])
    bad = []
    for w in ways:
        b, r = sw(f"w-editing-{w}"), sw(f"w-edit-{w}")
        if not (b and r):
            continue
        why = []
        if b["app"]["layout"] != "Mastery" or b["focus"] != "ed-mastery": why.append(f"did not start in editing: {b['app']['layout']} {b['focus']}")
        if w in closing and (r["app"]["layout"] != "Study" or r["shown"] != ["Answer", "Tutor"] or r["focus"] != "ed-answer"): why.append(f"did not go back to studying: {r['app']['layout']} {r['shown']} {r['focus']}")
        if w not in closing and r["app"]["layout"] not in ("Study", "Mastery"): why.append(r["app"]["layout"])
        if len(r["focusedPanes"]) != 1 or not r["focusVisible"]: why.append(f"focus {r['focusedPanes']}")
        if whole_ed(r): why.append("; ".join(whole_ed(r)))
        if any(e.startswith("error") or "No command" in e for e in r["log"]): why.append("an error line")
        if why: bad.append((w, why))
    check(f"close · the same {len(ways)} ways while editing a chapter: closing goes back to studying, nothing is left half open", not bad, bad[:3])
    check("close · the topics written before all that are still in the file", "What is a marker topic?" in read("w", "data", "chapters", "wip-by-new", "MASTERY.md") and "A marker is a known line of text" in read("w", "data", "chapters", "wip-by-new", "EXCERPT.md"))
    r = sw("w-q-vimrc")
    check("close · :q in the Vim settings pane closes that pane", r["app"]["side"] == "None" and r["shown"] == ["Answer", "Tutor"], (r["app"]["side"], r["shown"]))
    r = sw("w-wq-cards")
    check("close · :wq in the cards pane closes that pane", r["app"]["side"] == "None" and r["shown"] == ["Answer", "Tutor"], (r["app"]["side"], r["shown"]))
    r = sw("w-after-quits")
    check("close · after all of it the app is an ordinary study screen with every editor whole", r["shown"] == ["Answer", "Tutor"] and not whole_ed(r) and not any(e.startswith("error") for e in r["log"]), (r["shown"], whole_ed(r)))

    r = sw("w-here")
    check("here · /here says where you are and what works from there", "Here: Tutor · Wip By New" in r["log"][-1] and "/next" in r["log"][-1] and "At the prompt" in r["log"][-1], r["log"][-1][:200])
    r2 = sw("w-here-key")
    check("here · Alt+? does the same from an editor, and names that pane", sum("Here:" in e for e in r2["log"]) == sum("Here:" in e for e in r["log"]) + 1 and "Here: Answer" in r2["log"][-1] and "In this editor" in r2["log"][-1] and r2["focus"] == "ed-answer", (r2["log"][-1][:120], r2["status"][:30]))
    r = sw("w-here-home")
    check("here · on the chapter list it gives the list's keys", "Here: Tutor" in r["log"][-1] or "In the list" in r["log"][-1], r["log"][-1][:120])

    r = sw("w-todo-added")
    todo = read("w", "data", "TODO.md")
    check("todo · /todo with words adds an item and opens the list in a pane of its own", r["app"]["side"] == "Some(Todo)" and r["focus"] == "ed-todo" and "- [ ] read chapter five" in r["todo"] and "To do" in r["shown"], (r["app"]["side"], r["focus"], r["todo"][:80]))
    r = sw("w-todo-two")
    check("todo · a second item goes under the first, and the pane counts them", "- [ ] write the topics" in r["todo"] and r["todo"].index("read chapter five") < r["todo"].index("write the topics") and any("2 open" in h for h in r["heads"]), ([h for h in r["heads"] if "To do" in h], r["todo"][:120]))
    r = sw("w-todo-ticked")
    check("todo · Enter ticks the line, o starts the next item, Enter in an item starts another, :w saves", todo.startswith("- [x] read chapter five\n- [ ] write the topics\n- [ ] typed in the pane\n- [ ] and the next one") and "To-do list saved · 3 open, 1 done" in r["status"], (todo, r["status"].replace("\n", " / ")))
    r = sw("w-todo-closed")
    check("todo · :q closes the pane and nothing else", r["app"]["side"] == "None" and r["shown"] == ["Answer", "Tutor"] and len(r["focusedPanes"]) == 1, (r["app"]["side"], r["shown"], r["focusedPanes"]))
    r = sw("w-todo-again")
    check("todo · Alt+9 opens it again as it was left", r["app"]["side"] == "Some(Todo)" and "- [x] read chapter five" in r["todo"] and "and the next one" in r["todo"], r["todo"][:160])
    r = sw("w-todo-wq")
    check("todo · :wq saves and closes it", r["app"]["side"] == "None" and r["shown"] == ["Answer", "Tutor"], (r["app"]["side"], r["shown"]))
    sent = subprocess.run(["git", "--git-dir", os.path.join(ROOT, "w", "remote.git"), "show", "HEAD:TODO.md"], capture_output=True, text=True).stdout
    check("todo · the list syncs with everything else", "read chapter five" in sent, sent[:120])

    new_topics = read("w", "data", "chapters", "wip-by-new", "MASTERY.md")
    r = sw("w-label-added")
    check("labels · /tag +Exam, +Week::Three labels the open chapter and says how to drill it", "Exam, Week::Three added to Wip By New" in r["status"] and "/drill Exam" in r["status"], r["status"].replace("\n", " / ")[:200])
    r = sw("w-label-again")
    check("labels · the same label a second time adds nothing, and says so", "already has exam" in r["status"], r["status"].replace("\n", " / ")[:160])
    r = sw("w-label-shown")
    check("labels · /tags lists them with every topic of the chapter under each", "\nexam 2\n" in r["log"][-1] and "\nweek::three 2\n" in r["log"][-1] and "\nweek 2\n" not in r["log"][-1], r["log"][-1][-200:])
    r = sw("w-label-drill")
    check("labels · /drill <label> asks a topic of the labelled chapter", r["app"]["asking"] and r["app"]["chapter"] == "wip-by-new" and any(e.startswith("question") for e in r["log"][-2:]), (r["app"].get("asking"), r["log"][-2:]))
    r = sw("w-label-home")
    other = read("w", "data", "chapters", "wip-by-mastery", "MASTERY.md")
    check("labels · t on a chapter in the list labels that chapter, open or not", "Labels: Exam, Later" in other and "added to Wip By Mastery" in r["status"], (other[:80], r["status"].replace("\n", " / ")[:160]))
    r = sw("w-label-off")
    check("labels · /tag -Exam takes it off and leaves the other", "Labels: Week::Three\n" in new_topics and "Exam" not in new_topics.split("\n\n")[0] and "Exam taken off Wip By New" in r["status"], (new_topics[:80], r["status"].replace("\n", " / ")[:160]))
    r = sw("w-label-off-none")
    check("labels · taking off a label that is not there changes nothing and says so", "has no label Nothing" in r["status"], r["status"].replace("\n", " / ")[:160])
    r = sw("w-label-drill-none")
    check("labels · with the label gone, /drill of it no longer finds this chapter's topics", not r["app"]["asking"], r["log"][-1][:160])
    r = sw("w-code-tags")
    check("code · a question with a code block in it is one topic, whatever the code holds", "\nweek::three 3\n" in r["log"][-1], r["log"][-1][-300:])
    r = sw("w-code-question")
    q = r.get("codeQ") or {}
    check("code · it is asked as one question with its code shown as code, line for line, and the words after it", q.get("pres") == 1 and "- not a topic\n# include <stdio.h>\n\n## Goals\nint main(void) { return 7; }" in q.get("code", "") and "And why?" in q.get("text", "") and "And why?" not in q.get("code", ""), q)
    check("code · nothing inside the code was ever asked as a question of its own", not any("not a topic" in a[:30] or a.startswith("question: Goals") for a in r["asked"]), r["asked"])

    conf = read("w", "data", "chapters", "wip-by-new", "CONFUSIONS.md")
    conf_other = read("w", "data", "chapters", "wip-by-mastery", "CONFUSIONS.md")
    topics_new = read("w", "data", "chapters", "wip-by-new", "MASTERY.md")
    flat = lambda r: r["status"].replace("\n", " / ")
    r = sw("w-conf-none")
    check("confusions · settling when none is written says so and writes nothing", "no confusions written down" in r["log"][-1] and not r["app"]["confused"], r["log"][-1][:140])
    r = sw("w-conf-added")
    check("confusions · /confusions with words writes one down and opens the pane beside the work", r["app"]["side"] == "Some(Confusions)" and r["focus"] == "ed-confusions" and "- [ ] why does the walk happen twice" in r["confusions"] and "Confusions" in r["shown"] and r["app"]["confused"] == {"wip-by-new": 1}, (r["app"]["side"], r["focus"], r["confusions"][:80], r["app"]["confused"]))
    check("confusions · the pane shows this chapter's file and nothing else moved", (r["editors"].get("confusions") or {}).get("file", "").endswith("chapters/wip-by-new/CONFUSIONS.md") and len(r["focusedPanes"]) == 1, (r["editors"].get("confusions"), r["focusedPanes"]))
    r = sw("w-conf-two")
    check("confusions · /stuck is the same command; the second goes under the first and both count as open", "- [ ] second one here" in r["confusions"] and r["app"]["confused"] == {"wip-by-new": 2} and any("2 open" in h for h in r["heads"]) and any("2 confusions open" in h for h in r["heads"]), ([h for h in r["heads"] if "onfusion" in h], r["app"]["confused"]))
    r = sw("w-conf-deep")
    check("confusions · written in depth: lines and code under a confusion belong to it, and a bullet in code is not one", r["app"]["confused"] == {"wip-by-new": 2} and "Confusions saved · 2 open, 0 parked, 0 settled" in flat(r), (flat(r)[:120], r["app"]["confused"]))
    r = sw("w-conf-entered")
    check("confusions · Enter anywhere inside a confusion settles that one", r["app"]["confused"] == {"wip-by-new": 1} and "1 open, 0 parked, 1 settled" in flat(r) and "- [x] why does the walk happen twice" in r["confusions"], (flat(r)[:120], r["confusions"][:120]))
    check("confusions · one settled with Enter becomes a topic when the pane is saved, as with /resolve", "the one you settled is now a topic" in flat(r) and topics_new.count("This once confused me: “why does the walk happen twice”") == 1, (flat(r)[:200], topics_new[-300:]))
    r = sw("w-conf-cycled")
    check("confusions · Enter three times goes settled, parked, open again, from inside its code, and one that ends open makes no topic", "1 open, 0 parked, 1 settled" in flat(r) and "now a topic" not in flat(r) and "- [ ] second one here" in r["confusions"] and "- code, not a confusion" in r["confusions"], (flat(r)[:160], r["confusions"][:200]))
    r = sw("w-conf-home")
    check("confusions · the chapter list marks the chapter, clearly and apart from WIP", any(x.startswith("Wip By New: 1 CONFUSION") for x in r["confusedRows"]) and all("Wip By Mastery" not in x for x in r["confusedRows"]), r["confusedRows"])
    r = sw("w-conf-follow")
    check("confusions · the pane follows the chapter that is opened", r["app"]["chapter"] == "wip-by-mastery" and (r["editors"].get("confusions") or {}).get("file", "").endswith("chapters/wip-by-mastery/CONFUSIONS.md") and "walk happen twice" not in r["confusions"], (r["app"]["chapter"], r["editors"].get("confusions"), r["confusions"][:80]))
    r = sw("w-conf-other")
    check("confusions · what is written lands in the open chapter and in no other", "- the other chapter has one too" in conf_other and "other chapter" not in conf and r["app"]["confused"] == {"wip-by-mastery": 1, "wip-by-new": 1}, (conf_other[:80], r["app"]["confused"]))
    r = sw("w-conf-back")
    check("confusions · going back shows the first chapter's again, whole", (r["editors"].get("confusions") or {}).get("file", "").endswith("chapters/wip-by-new/CONFUSIONS.md") and "why does the walk happen twice" in r["confusions"] and "other chapter" not in r["confusions"], r["confusions"][:160])
    r = sw("w-conf-needs-words")
    check("confusions · /resolve without your own words settles nothing and says why", "Say what settles it, in your own words" in r["log"][-1] and r["app"]["confused"].get("wip-by-new") == 1, r["log"][-1][:140])
    r = sw("w-conf-resolved")
    check("confusions · /resolve with words settles it and writes them under everything already written there", "- [x] second one here\n```\n- code, not a confusion\n```\n  Settled: the second walk fills the cache\n" in conf and "wip-by-new" not in r["app"]["confused"] and "Settled · none left open" in flat(r), (conf, flat(r)[:140]))
    check("confusions · a settled confusion becomes one topic, to be asked again", topics_new.count("This once confused me: “second one here”") == 1 and "it is now a topic" in flat(r), topics_new[-200:])
    r = sw("w-conf-already")
    check("confusions · settling it twice changes nothing and says so", "already settled" in flat(r) and conf.count("Settled:") == 1 and topics_new.count("This once confused me") == 2, flat(r)[:120])
    r = sw("w-conf-reopened")
    check("confusions · /reopen makes one open again", r["app"]["confused"].get("wip-by-new") == 1 and "Open again · 1 still open" in flat(r), (r["app"]["confused"], flat(r)[:100]))
    r = sw("w-conf-done")
    check("confusions · /done still finishes the chapter, and says plainly that a confusion is open", any("Finished, with 1 confusion still open" in e for e in r["log"][-2:]) and "wip-by-new" not in r["app"]["wip"], r["log"][-2:])
    r = sw("w-conf-here")
    check("confusions · /here mentions the open confusion", "1 confusion is open here" in r["log"][-1], r["log"][-1][:200])
    r = sw("w-conf-parked")
    check("confusions · /park sets it aside: listed, but no longer counted or marked", "- [~] why does the walk happen twice" in conf and "wip-by-new" not in r["app"]["confused"] and "Parked · none left open" in flat(r), (conf[:80], flat(r)[:100]))
    r = sw("w-conf-which")
    check("confusions · a number that is not there lists them, numbered, and changes nothing", "Which one?" in r["log"][-1] and "parked · why does the walk happen twice" in r["log"][-1] and "settled · second one here" in r["log"][-1] and r["log"][-1].index("parked ·") < r["log"][-1].index("settled ·"), r["log"][-1][:240])
    r = sw("w-conf-closed")
    check("confusions · :q closes the pane and nothing else", r["app"]["side"] == "None" and "Confusions" not in r["shown"] and len(r["focusedPanes"]) == 1, (r["app"]["side"], r["shown"]))
    r = sw("w-conf-wq")
    check("confusions · :wq saves and closes it", r["app"]["side"] == "None" and "Confusions" not in r["shown"], (r["app"]["side"], r["shown"]))
    check("confusions · everything written is in the file at the end: both confusions, the depth, the code", all(x in conf for x in ("why does the walk happen twice", "  I expected a single walk.", "second one here", "```\n- code, not a confusion\n```", "Settled: the second walk fills the cache")), conf)
    sent = subprocess.run(["git", "--git-dir", os.path.join(ROOT, "w", "remote.git"), "show", "HEAD:chapters/wip-by-new/CONFUSIONS.md"], capture_output=True, text=True).stdout
    check("confusions · they sync with the chapter, as last saved", sent == conf and "Settled:" in sent, (sent[:120], conf[:120]))
    hist = subprocess.run(["grep", "-rl", "why does the walk happen twice", os.path.join(ROOT, "w", "data", "history")], capture_output=True, text=True).stdout
    check("confusions · earlier versions are kept in the history", len(hist.split()) >= 2, hist[:200])
    errors = [e[:120] for k in ("w-conf-added", "w-conf-follow", "w-conf-resolved", "w-conf-synced") for e in sw(k)["feed"] if e.startswith("error")]
    check("confusions · no error at any step", not errors, errors)

    r = sw("w-book-empty")
    check("wip · a new book is in progress from the start, marked WIP", "Wip Shelf" in r["emblems"], r["emblems"])
    r = sw("w-book-done")
    check("wip · a book whose every chapter is finished with /done loses the mark", "Wip Shelf" not in r["emblems"] and "wip-by-new" not in r["app"]["wip"], (r["emblems"], r["app"]["wip"]))
    r = sw("w-book-wip")
    check("wip · and has it again as soon as a chapter in it is in progress", "Wip Shelf" in r["emblems"] and "wip-by-mastery" in r["app"]["wip"], (r["emblems"], r["app"]["wip"]))

    r = sw("w-fit")
    check("fit · /fit with too little history says how much it takes and keeps the standard schedule", "takes 300" in r["log"][-1] and "standard schedule is used" in r["log"][-1], r["log"][-1][:200])
    r = sw("w-fit-check")
    check("fit · /fit check says there is nothing to compare yet, rather than a number from nothing", "How well the schedule predicts you" in r["log"][-1] and "nothing to compare" in r["log"][-1], r["log"][-1][:200])
    r = sw("w-verify")
    last = r["feed"][-1]
    check("verify · everything is intact, chapter by chapter, with nothing changed by the check", "Everything is intact" in last and "Chapter by chapter" in last and "agrees" in last and "need a look" not in last and "Brought in line" not in last, last[:300])
    check("verify · a chapter in progress is named as such", "Wip By Mastery (WIP)" in last, last[-400:])
    errors = [e[:120] for k in ("w-home", "w-after-quits", "w-todo-wq", "w-verify") for e in sw(k)["feed"] if e.startswith("error")]
    check("new · no error line anywhere in the session", not errors, errors[:2])
else:
    check("new · the session ran to its end", False)



# The drill, without a tutor (k) and with one (kt).
def drill_checks(name, tutor):
    st = session_steps(name)
    rows = []
    try:
        rows = [json.loads(l) for l in open(os.path.join(ROOT, name, "report.jsonl"))]
    except FileNotFoundError:
        pass
    by = {r["step"]: i for i, r in enumerate(rows)}
    def new(step_name, since):
        """Feed lines that appeared between two steps."""
        if step_name not in by or since not in by:
            return []
        return rows[by[step_name]]["log"][len(rows[by[since]]["log"]):]
    def ok(what, cond, detail=""):
        check(f"drill ({'tutor' if tutor else 'no tutor'}): {what}", cond, detail)
    ph = lambda r: (r["app"]["phase"], r["app"]["asked"])
    D1 = "lone-drill/D1"

    for s_ in ("k-empty", "k-empty-next", "k-empty-stop"):
        if (r := st(s_)):
            ok(f"{s_}: a chapter with nothing in it asks nothing and gives no error", r["app"]["phase"] == "idle" and not r["question"] and not any(e.startswith("error") for e in r["log"]), (ph(r), r["log"][-1:]))
    if (r := st("k-empty")):
        ok("with no topics, /drill says there is nothing to ask and why", any(e.startswith("note") and ("No topics" in e or "no text" in e or "no topics" in e or "work in progress" in e) for e in r["log"]), r["log"][-1:])
    if (r := st("k-asked")):
        ok("/drill asks the chapter's one topic, on the answer sheet", ph(r) == ("open", D1) and r["focus"] == "ed-answer" and "Lone drill · drill" in r["question"], (ph(r), r["question"][:80]))
    for s_, cmd in (("k-stays", "/drill"), ("k-stays-next", "/next")):
        if (r := st(s_)) and st("k-asked"):
            ok(f"{cmd} with nothing written keeps the one question open: it is not put up again", ph(r) == ("open", D1) and not new(s_, "k-asked") and "only topic" in r["status"], (ph(r), new(s_, "k-asked"), r["status"][-140:]))
    if (r := st("k-saved")):
        ok(":w on the sheet saves the answer and says how it gets graded", ph(r) == ("open", D1) and "Answer saved" in r["status"] and "/next" in r["status"], r["status"][-120:])
    if (r := st("k-handed")):
        fresh_ = new("k-handed", "k-saved")
        ok("/drill with an answer written hands it in: no new question, nothing set aside", any("handed in first" in e for e in fresh_) and not any("set aside" in e or e.startswith("question") for e in fresh_), (ph(r), fresh_))
        # It is graded there and then: the app does not stop to ask how sure the learner was.
        if tutor:
            ok("and it goes straight to the tutor's feedback and verdict, with nothing to press in between", ph(r) == ("grading", D1) and any(e.startswith("tutor") and "MOCK FEEDBACK" in e for e in fresh_) and "verdict: Good" in r["status"] and "Tutor suggests Good" in r["bar"], (ph(r), fresh_, r["status"][-90:]))
        else:
            keys_ = r["bar"].replace("\n", " ")
            ok("the grade keys show Anki's learning steps for a new topic: a minute, five, ten, then days", re.search(r"1\s*Again\s*1 min\s*2\s*Hard\s*5 min\s*3\s*Good\s*10 min\s*4\s*Easy\s*\d+ days?", keys_) is not None, keys_[:90])
            ok("and it goes straight to its grade, with nothing to press in between; with no tutor the chapter's own passage is put beside the answer", ph(r) == ("grading", D1) and any("check it yourself" in e and "A phoneme is the smallest unit of sound" in e and "Speech has many parts" not in e for e in fresh_) and "Your call" in r["bar"], (ph(r), fresh_))
    if (r := st("k-asked-at-grading")):
        fresh_ = new("k-asked-at-grading", "k-handed")
        if tutor:
            ok("/drill with the tutor's grade waiting records that grade, with no follow-up in the way", r["app"]["phase"] == "idle" and any(e.startswith("grade pass") for e in fresh_) and any("as the tutor suggested" in e for e in fresh_) and not any(e.startswith("question") for e in fresh_), (ph(r), fresh_))
        else:
            ok("/drill with a grade still owed asks for the grade and drops nothing", ph(r) == ("grading", D1) and not fresh_ and "Grade your answer first" in r["status"], (ph(r), fresh_, r["status"][-100:]))
    if (r := st("k-graded")):
        fresh_ = new("k-graded", "k-handed")
        grade = [e for e in fresh_ if e.startswith("grade")]
        ok("the answer is graded once, and the line says how it went and how today is going", len(grade) == 1 and "Good" in grade[0] and "back in 10 min" in grade[0] and "today 1 of 1 right" in grade[0], grade)
        ok("after its grade the lone topic is not asked again: it is said to be the only one, with how it stands", r["app"]["phase"] == "idle" and not r["question"] and any("only topic" in e and "answered for now: Good · back in 10 min" in e and "asked again when that wait is over" in e and "/drill all" in e for e in fresh_) and not any(e.startswith("question") for e in fresh_), (ph(r), fresh_[-1:]))
    prev = "k-graded"
    for s_ in ("k-lone", "k-lone-next", "k-lone-enter"):
        if (r := st(s_)):
            fresh_ = new(s_, prev)
            ok(f"{s_}: no route puts the answered lone topic up again", r["app"]["phase"] == "idle" and not r["question"] and len(fresh_) == 1 and "only topic" in fresh_[0], (ph(r), fresh_))
        prev = s_
    if (r := st("k-second")):
        ok("with more topics the drill asks another one, in the same chapter", r["app"]["phase"] == "open" and r["app"]["asked"] in ("lone-drill/D2", "lone-drill/D3") and "Lone drill · drill" in r["question"], ph(r))
    if (r := st("k-typed")) and (b := st("k-second")):
        ok("an answer typed into the prompt is taken as the answer, handed in and put to its grade", ph(r) == ("grading", b["app"]["asked"]), ph(r))
    if (r := st("k-typed-feedback")):
        ok("it reaches its grade like any other", r["app"]["phase"] == "grading" and (("Tutor suggests Again" in r["bar"]) if tutor else ("Your call" in r["bar"])), r["bar"])
    if (r := st("k-missed")):
        fresh_ = new("k-missed", "k-typed-feedback")
        ok("a miss says when it comes back, in the minutes the button showed, and the day's score", any(e.startswith("grade fail") and "Again · back in 1 min" in e and "today 1 of 2 right" in e for e in fresh_), fresh_)
    if (r := st("k-third")) and (b := st("k-second")):
        ok("Enter asks the next one: the topic not asked yet, never the one just missed", r["app"]["phase"] == "open" and r["app"]["asked"] in ("lone-drill/D2", "lone-drill/D3") and r["app"]["asked"] != b["app"]["asked"], (ph(r), ph(b)))
    if (r := st("k-enter-handed")) and (b := st("k-third")):
        ok("Enter in the prompt with an answer on the sheet hands it in and goes straight to its grade", ph(r) == ("grading", b["app"]["asked"]), ph(r))
    if (r := st("k-third-graded")):
        fresh_ = new("k-third-graded", "k-enter-handed")
        ok("the third answer is graded and the day's score is two of three", r["app"]["phase"] == "idle" and any(e.startswith("grade pass") and "today 2 of 3 right" in e for e in fresh_), fresh_)
    if (r := st("k-round")):
        fresh_ = new("k-round", "k-third-graded")
        ok("with every topic answered the round is summed up once, with the score and the retention target, and nothing is asked", r["app"]["phase"] == "idle" and len(fresh_) == 1 and "every topic in Lone drill for now: 2 of 3 right" in fresh_[0] and "still in their learning steps" in fresh_[0] and "etention" in fresh_[0] and "95%" in fresh_[0], fresh_)
    if (r := st("k-round-again")):
        ok("Enter then goes round again, in the same chapter", r["app"]["phase"] == "open" and r["app"]["asked"].startswith("lone-drill/"), ph(r))
    if (r := st("k-all")):
        ok("/drill all mixes the chapters", r["app"]["phase"] == "open" and "mixed · drill" in r["question"], r["question"][:60])
    if (r := st("k-tag")):
        ok("/drill <tag> asks from that tag", r["app"]["phase"] == "open" and r["app"]["asked"].split("/")[0] in ("made-up-port-io", "made-up-firmware-map"), ph(r))
    plain = [st(f"k-plain-{i}") for i in range(6)]
    if all(plain):
        asked = [r["app"]["asked"] for r in plain]
        ok("plain /drill, six times over, never leaves the open chapter", all(r["app"]["phase"] == "open" and a.startswith("lone-drill/") and "Lone drill · drill" in r["question"] for r, a in zip(plain, asked)), asked)
        ok("and never asks the same topic twice running", all(a != b for a, b in zip(asked, asked[1:])), asked)
    if (r := st("k-next-is-drill")):
        ok("/next with a drill under way is the drill's next question", r["app"]["phase"] == "open" and "Lone drill · drill" in r["question"], r["question"][:60])
    if (r := st("k-walk")):
        ok("/next chapter is the chapter's own order", r["app"]["phase"] == "open" and "Lone drill · tutor" in r["question"], r["question"][:60])
    # Subjects, books and several at once.
    if (r := st("k-tagged")):
        ok("/tag files the chapter under a book and its section", "Filed under Speech › Sounds" in r["status"], r["status"][-100:])
    for s_ in ("k-drill-tag", "k-drill-tag-hash", "k-run-chapter-in-book", "k-by-title"):
        if (r := st(s_)):
            ok(f"{s_}: the drill named that way asks from the chapter filed there", r["app"]["phase"] == "open" and r["app"]["asked"].startswith("lone-drill/") and "Lone drill · drill" in r["question"], (ph(r), r["question"][:60]))
    for s_ in ("k-drill-unknown", "k-two-unknown"):
        if (r := st(s_)):
            ok(f"{s_}: a name that is nothing there is said by name, and nothing is asked", r["app"]["phase"] == "idle" and "nosuchsubjectatall is not a chapter, a book or a tag" in r["log"][-1], r["log"][-1][:120])
    if (r := st("k-tab-book")):
        ok("Tab offers the book, its section and the chapter inside it", [x.replace("> ", "") for x in r["slash"][:3]] == ["Speech book", "Speech::Sounds section", "Speech::Sounds::Lone drill chapter in its book"], r["slash"])
    if (r := st("k-tab-chapter-in-book")):
        ok("Tab finishes Book::Section::Chapter", r["input"] == "/drill Speech::Sounds::Lone drill", r["input"])
    if (r := st("k-tab-second")):
        ok("with one book named, Tab offers what can go beside it", r["slash"] and r["slash"][0] == "> Firmware book" and any("Firmware::Intel::PortIO section" == x for x in r["slash"]) and any("chapter in its book" in x for x in r["slash"]), r["slash"][:4])
    if (r := st("k-tab-second-filled")):
        ok("and Tab fills it in after the first", r["input"] == "/drill Speech Firmware", r["input"])
    if (r := st("k-tab-after-space")):
        ok("a space after a book offers everything else, the book itself left out", len(r["slash"]) > 5 and not any(x.replace("> ", "") == "Speech book" for x in r["slash"]) and any("Crypto book" == x.replace("> ", "") for x in r["slash"]), r["slash"][:4])
    two = [st(f"k-two-books-{i}") for i in range(6)]
    if all(two):
        asked = [r["app"]["asked"] for r in two]
        ok("/drill book1 book2 asks from the two books and nowhere else", all(r["app"]["phase"] == "open" and a.split("/")[0] in ("lone-drill", "made-up-port-io", "made-up-firmware-map") for r, a in zip(two, asked)) and all("mixed · drill" in r["question"] for r in two), asked)
        ok("and never the same topic twice running", all(a != b for a, b in zip(asked, asked[1:])), asked)
    # A goal.
    if (r := st("k-goal-declared")):
        ok("/goal <outcome> = <chapter> declares a goal over the chapter's topics", any("declared over 3 topics" in e for e in r["log"][-1:]), r["log"][-1][:100])
    if (r := st("k-goals-list")):
        ok("/drill goals lists it with what is proven and what is clean today", "Speech sounds: 0 of 3 proven, 2 clean today" in r["log"][-1], r["log"][-1][-200:])
    if (r := st("k-goal-asked")):
        ok("/drill goals <id> asks the goal's worst topic: the one missed today", r["app"]["phase"] == "open" and "Lone drill · goal" in r["question"] and (m := st("k-second")) and r["app"]["asked"] == m["app"]["asked"], (ph(r), r["question"][:50]))
    if (r := st("k-goal-handed")) and (b := st("k-goal-asked")):
        ok("/next with an answer written hands it in, in a goal drill too", ph(r) == ("grading", b["app"]["asked"]) and any("handed in first" in e for e in new("k-goal-handed", "k-goal-asked")), (ph(r), r["log"][-1][:60]))
    if (r := st("k-goal-next")):
        fresh_ = new("k-goal-next", "k-goal-handed")
        ok("its grade is recorded and the goal goes on by itself: here, to saying every card is clean today", r["app"]["phase"] == "idle" and sum(e.startswith("grade pass") for e in fresh_) == 1 and "is clean today" in fresh_[-1] and "later day" in fresh_[-1], [e[:70] for e in fresh_])
    # From the answer sheet.
    if (r := st("k-forge-next")) and (b := st("k-forge-asked")):
        ok(":Forge next from the answer sheet hands the answer in", b["app"]["phase"] == "open" and ph(r) == ("grading", b["app"]["asked"]) and any("handed in first" in e for e in new("k-forge-next", "k-forge-asked")), (ph(b), ph(r)))
    if (r := st("k-forge-after")) and (b := st("k-forge-asked")):
        fresh_ = new("k-forge-after", "k-forge-next")
        ok("and after its grade the next question is there by itself: another topic", r["app"]["phase"] == "open" and r["app"]["asked"] != b["app"]["asked"] and r["app"]["asked"].startswith("lone-drill/") and sum(e.startswith("grade pass") for e in fresh_) == 1 and r["focus"] == "ed-answer", (ph(r), [e[:50] for e in fresh_]))
    if (r := st("k-stop-open")):
        fresh_ = new("k-stop-open", "k-forge-after")
        ok("/stop ends the drill and sums up the day", r["app"]["phase"] == "idle" and any("Stopped." in e and "answers right" in e and "etention" in e for e in fresh_), (ph(r), fresh_[-2:]))
    if (r := st("k-stop-enter")):
        ok("after /stop, Enter does not go on with the drill", r["app"]["phase"] == "idle" and not r["question"] and "starts a question" in r["status"], (ph(r), r["status"][-80:]))
    if (r := st("k-stop-written")):
        fresh_ = new("k-stop-written", "k-stop-enter")
        ok("/stop with an answer written hands it in instead of dropping it", r["app"]["phase"] == "grading" and any("handed in before the drill stops" in e for e in fresh_) and not any("set aside" in e for e in fresh_), (ph(r), fresh_[-2:]))
    if (r := st("k-stop-graded")):
        ok("it is graded", r["app"]["phase"] == "idle" and any(e.startswith("grade") for e in new("k-stop-graded", "k-stop-written")), ph(r))
    if (r := st("k-stop-graded-enter")):
        ok("and that was the end of the run: Enter asks nothing more", r["app"]["phase"] == "idle" and not r["question"], ph(r))
    if (r := st("k-cleared")):
        ok("/clear empties the tutor pane", r["log"] == [] and "Cleared" in r["status"], r["log"][:2])
    if (r := st("k-clear-open")):
        ok("/clear with a question open keeps the question and what came after it, nothing before", r["app"]["phase"] == "open" and 1 <= len(r["log"]) <= 2 and r["log"][0].startswith("question") and r["question"], [e[:50] for e in r["log"]])
    # What is on record: every answer that was written, once, with its grade. None was lost.
    reviews = []
    for f in glob.glob(os.path.join(ROOT, name, "data", "log", "*.jsonl")):
        for l in open(f):
            e = json.loads(l)
            if e.get("type") == "review" and not e.get("imported") and not e.get("elaboration") and not e.get("amends"):
                reviews.append(e)
    marks = {m: [e for e in reviews if m in (e.get("answer") or "")] for m in ("KANSWER1", "KANSWER2", "KANSWER3", "KANSWER4", "KANSWER5", "KANSWER6")}
    ok("every answer that was written is on record exactly once, with its grade", all(len(v) == 1 and v[0].get("grade") for v in marks.values()) and len(reviews) == 6, {m: [(e.get("key"), e.get("grade")) for e in v] for m, v in marks.items()} | {"all": len(reviews)})
    if all(len(v) == 1 for v in marks.values()):
        ok("each with the grade it was given", [marks[m][0]["grade"] for m in ("KANSWER1", "KANSWER2", "KANSWER3")] == ["pass", "fail", "pass"] and marks["KANSWER1"][0]["key"] == D1, [marks[m][0]["grade"] for m in marks])
        ok("and all of them asked of the open chapter, as drills or for the goal", all(v[0]["mode"] == ("goal" if m == "KANSWER6" else "drill") and v[0]["key"].startswith("lone-drill/") for m, v in marks.items()), [(v[0]["mode"], v[0]["key"]) for v in marks.values()])
    ok("no error anywhere in the session", not any(e.startswith("error") for r in rows for e in r.get("log", [])), [e for r in rows for e in r.get("log", []) if e.startswith("error")][:2])
    ok("no written answer was ever set aside", not any("set aside without a grade" in e and "KANSWER" in e for r in rows for e in r.get("log", [])))


def anki_checks():
    st = session_steps("ak")
    ok = lambda what, cond, detail="": check(f"anki: {what}", cond, detail)
    D = "comparch-14-2-transistors/"
    reqs = [json.loads(l) for l in open(os.path.join(ROOT, "mock.jsonl"))]
    reqs = [r for r in reqs if of_anki_session(r)]
    calls = [r["body"] for r in reqs if r["kind"] == "anki"]
    added = [c["params"]["note"] for c in calls if c.get("action") == "addNote"]
    asks = [json.dumps(r["body"]) for r in reqs if r["kind"] == "api"]
    try:
        cards_md = open(os.path.join(ROOT, "ak", "data", "CARDS.md")).read()
    except FileNotFoundError:
        cards_md = ""
    if not st("ak-asked"):
        return ok("the Anki session ran", False, "no report")
    topic = st("ak-asked")["app"]["asked"]
    if (r := st("ak-answered")):
        ok("the topic was answered and graded before its card is made", r["app"]["phase"] == "idle" and any(e.startswith("grade") for e in r["log"]), r["log"][-2:])
    if (r := st("ak-card")):
        ok("/card starts one card, from the topic just answered, in the deck of its chapter's book", "Deck: Forge::CS61C::DigitalLogic::Transistors" in r["cards"] and f"Source: {topic}" in cards_md and r["focus"] == "ed-cards", (r["cards"][-300:], r["focus"]))
    if (r := st("ak-suggested")):
        ok("the tutor words the card from the answer the learner gave", any("card_suggestion" in a and "AKANSWER1" in a for a in asks), len(asks))
        ok("the tutor's wording is offered beside the card, not put in it", "MOCK BACK" in (r["suggestion"] + r["preview"]) and "MOCK BACK" not in r["cards"], (r["suggestion"] + r["preview"])[-200:])
    if (r := st("ak-taken")):
        ok("Enter takes the suggestion into the card", "MOCK BACK: one fact." in r["cards"], r["cards"][-300:])
    if (r := st("ak-reviewed")):
        ok("/card review: the tutor says what it makes of the card, in words", any("MOCK CARD REVIEW" in e for e in r["log"]) and "/card review" in r["status"], (r["log"][-1:], r["status"][-120:]))
        ok("the review was of this card, and changed nothing in it", any("asks what you make of it" in a and "MOCK BACK: one fact." in a for a in asks) and "MOCK CARD REVIEW" not in r["cards"], "")
    if (r := st("ak-unvetted")):
        ok("a card is not sent before it was read and vetted", "Not sent: vet it first" in r["status"], r["status"][-120:])
    if (r := st("ak-sent")):
        mine = [n for n in added if "MOCK FRONT" in json.dumps(n["fields"]) and n["deckName"] == "Forge::CS61C::DigitalLogic::Transistors"]
        ok("the card goes to Anki as an ordinary note in its book's deck", "Card sent to Anki" in r["status"] and len(mine) >= 1 and mine[-1]["modelName"] == "Basic" and set(mine[-1]["fields"]) == {"Front", "Back"}, (r["status"][-120:], [n["modelName"] for n in mine]))
        ok("sending asks Anki to sync, so the card reaches AnkiWeb and the phone", "Anki asked to sync" in r["status"] and any(c.get("action") == "sync" for c in calls), r["status"][-120:])
    if (r := st("ak-sent-again")):
        ok("a card already in Anki as it stands is not sent twice", "already in Anki" in r["status"], r["status"][-120:])
    if (r := st("ak-cloze")):
        ok("a sentence with gaps is shown as asked and filled in", "CLOZE · AS ASKED" in r["preview"] and "[...]" in r["preview"] and "[what the gate has]" in r["preview"] and "FILLED IN" in r["preview"] and "whether current flows, by its voltage." in re.sub(r"<[^>]+>", "", r["preview"]), re.sub(r"<[^>]+>", " ", r["preview"])[:400])
        ok("a cloze needs no Back", "back-empty" not in r["preview"] and "needs a Back" not in r["preview"] and "Back is empty" not in r["preview"], re.sub(r"<[^>]+>", " ", r["preview"])[-300:])
    if (r := st("ak-cloze-sent")):
        cl = [n for n in added if n["modelName"] == "Cloze"]
        ok("a cloze goes to Anki as a Cloze note, every gap whole", "Card sent to Anki" in r["status"] and len(cl) == 1 and "{{c1::current}}" in cl[0]["fields"].get("Text", "") and "{{c2::voltage::what the gate has}}" in cl[0]["fields"].get("Text", "") and cl[0]["fields"].get("Back Extra") == "" and "Front" not in cl[0]["fields"], (r["status"][-120:], [n["fields"] for n in cl]))
        ok("the cloze note is in its book's deck and tagged with its topic", bool(cl) and cl[0]["deckName"] == "Forge::CS61C::DigitalLogic::Transistors" and any(t.startswith("forge::comparch-14-2-transistors::D") for t in cl[0]["tags"]), cl[0] if cl else "")
    if (r := st("ak-cloze-broken-vet")):
        ok("a gap left open is said and the card is not vetted", "Not vetted: the gap is not complete" in r["status"] and "no gap in it is complete" in st("ak-cloze-broken")["diags"], r["status"][-160:])
    if (r := st("ak-html")):
        ok("markup of its own on a card is refused, with the way to show it as text", "Not vetted" in r["status"] and "backticks" in r["status"], r["status"][-200:])
    ok("three cards were made in this session, one at a time: two sent, the third still a draft", len([n for n in added if n["deckName"] == "Forge::CS61C::DigitalLogic::Transistors" and ("MOCK FRONT" in json.dumps(n["fields"]) or n["modelName"] == "Cloze")]) >= 2 and "Where do the carriers come from?" in cards_md, len(added))
    if (r := st("ak-sync")):
        ok("/anki sync asks Anki to sync", "Anki asked to sync" in r["status"] and sum(1 for c in calls if c.get("action") == "sync") >= 3, r["status"][-120:])
    if (r := st("ak-tab-anki")):
        ok("Tab after /anki offers status, drill and sync", all(any(x.replace("> ", "").startswith(w) for x in r["slash"]) for w in ("status", "drill", "sync")), r["slash"])
    if (r := st("ak-tab-card")):
        ok("Tab after /card offers the tutor's suggestion and review", all(any(x.replace("> ", "").startswith(w) for x in r["slash"]) for w in ("suggest", "front", "back", "review")), r["slash"])
    if (r := st("ak-status")):
        ok("/anki status lists what keeps lapsing with the topic it came from, and how to drill it", any("keep lapsing" in e and f"{D}D1" in e and "/anki drill" in e for e in r["log"]), r["log"][-1:])
    if (r := st("ak-drill")):
        ok("/anki drill asks the topic behind the lapsing card", (r["app"]["phase"], r["app"]["asked"]) == ("open", f"{D}D1"), (r["app"]["phase"], r["app"]["asked"]))
    if (r := st("ak-drill-handed")):
        ok("its answer is handed in by /next, not dropped", r["app"]["phase"] in ("sure", "busy", "grading") and r["app"]["asked"] == f"{D}D1", (r["app"]["phase"], r["app"]["asked"]))
    if (r := st("ak-drill-done")):
        ok("once answered, there is nothing more from Anki to ask today, and that is said", r["app"]["phase"] == "idle" and any("keeps lapsing in Anki" in e and "answered for today" in e for e in r["log"]), r["log"][-2:])
    if (r := st("ak-drill-again")):
        ok("/anki drill again says the same, and asks nothing", r["app"]["phase"] == "idle" and "answered for today" in r["log"][-1] and not any("set aside" in e for e in r["log"]), r["log"][-2:])
    ev_ak = []
    for f in glob.glob(os.path.join(ROOT, "ak", "data", "log", "*.jsonl")):
        ev_ak += [json.loads(l) for l in open(f) if l.strip()]
    mine = sorted([e for e in ev_ak if e.get("type") == "review" and not e.get("imported") and not e.get("elaboration") and e.get("grade")], key=lambda e: e["at"])
    ok("both answers of the session are on record with their grades", [e["answer"][:9] for e in mine] == ["AKANSWER1", "AKANSWER2"] and mine[1]["key"] == f"{D}D1", [(e["key"], e["answer"][:12], e["grade"]) for e in mine])
    sent = [e for e in ev_ak if e.get("type") == "anki_sent" and e.get("at", "") > "2026-12-20" and e["note_id"] < 100000]
    ok("each card sent is in the history once, with its deck", len(sent) == 2 and all(e["deck"] == "Forge::CS61C::DigitalLogic::Transistors" for e in sent), sent)
    ok("nothing in Anki was deleted or rescheduled", not any(c.get("action") in ("deleteNotes", "deleteDecks", "setDueDate", "forgetCards", "relearnCards", "answerCards", "suspend", "setEaseFactors", "changeDeck") for c in calls), sorted({c.get("action") for c in calls}))
    if st("ak-end"):
        ok("the session raised no error", not any(e.startswith("error") for e in st("ak-end")["log"]), [e for e in st("ak-end")["log"] if e.startswith("error")])


anki_checks()


def pair_checks():
    """Every way of asking, then every way of asking for the next question, an answer written in between."""
    ways = ["/drill", "/drill all", "/drill CS61C", "/drill goals g1", "/drill goals g2", "/review", "/next", "/next chapter", "Enter", "/drill-code"]
    ok = lambda what, cond, detail="": check(f"pairs: {what}", cond, detail)
    try:
        rows = {}
        for l in open(os.path.join(ROOT, "kp", "report.jsonl")):
            r = json.loads(l)
            rows[r["step"]] = r
    except FileNotFoundError:
        return ok("the pair walk ran", False, "no report")
    ok("the walk reached its end", "kp-end" in rows, sorted(rows)[-3:])
    ev = []
    for f in glob.glob(os.path.join(ROOT, "kp", "data", "log", "*.jsonl")):
        ev += [json.loads(l) for l in open(f) if l.strip()]
    graded = {}
    # A grade that was taken back (the walk ends by undoing one and giving it again) is not a second answer.
    taken_back = {e.get("amends") for e in ev if e.get("type") == "review" and e.get("amends")}
    for e in ev:
        if e.get("type") == "review" and not e.get("imported") and e.get("grade") and "PAIR-" in e.get("answer", "") and e["id"] not in taken_back:
            for m in re.findall(r"PAIR-(\d+-\d+)-END", e["answer"]):
                graded.setdefault(m, []).append(e)
    asked, dropped, wrong_phase, twice, lost_in_clear, mixed = [], [], [], [], [], []
    as_first, as_second = {}, {}
    for i, a in enumerate(ways):
        for j, b in enumerate(ways):
            id_ = f"{i}-{j}"
            ra, rb = rows.get(f"kp-{id_}-a"), rows.get(f"kp-{id_}-b")
            if not ra or ra["app"]["phase"] != "open":
                continue
            asked.append(id_)
            as_first[a] = as_first.get(a, 0) + 1
            as_second[b] = as_second.get(b, 0) + 1
            if not rb or rb["app"]["phase"] not in ("sure", "busy", "grading") or rb["app"]["asked"] != ra["app"]["asked"]:
                wrong_phase.append((a, b, rb and (rb["app"]["phase"], rb["app"]["asked"]), ra["app"]["asked"]))
            got = graded.get(id_, [])
            if not got:
                dropped.append((a, b))
            elif len(got) != 1:
                twice.append((a, b, len(got)))
            elif got[0]["key"] != ra["app"]["asked"]:
                mixed.append((a, b, got[0]["key"], ra["app"]["asked"]))
            rc = rows.get(f"kp-{id_}-c")
            if rc and not (rc["app"]["phase"] == "open" and rc["app"]["asked"] == ra["app"]["asked"] and f"PAIR-{id_}-END" in rc["answer"] and len(rc["log"]) <= 2 and rc["question"]):
                lost_in_clear.append((a, b, rc["app"]["phase"], len(rc["log"]), rc["answer"][:40]))
    ok(f"a question was open in at least 80 of the 100 pairs ({len(asked)})", len(asked) >= 80, len(asked))
    ok("every way of asking was the first of a pair at least five times, and the second at least five times", all(as_first.get(w, 0) >= 5 and as_second.get(w, 0) >= 5 for w in ways), (as_first, as_second))
    ok("whatever asks for the next question, the written answer is handed in: the same question, waiting for its grade", not wrong_phase, wrong_phase[:5])
    ok("no written answer was ever dropped: each is in the history with a grade", not dropped, dropped[:8])
    ok("no answer was recorded twice", not twice, twice[:5])
    ok("each answer is recorded against the question it was written for", not mixed, mixed[:5])
    ok("/clear in the middle of a question keeps the question and the answer, and empties the pane", not lost_in_clear, lost_in_clear[:5])
    grades = {}
    for id_, got in graded.items():
        i, j = map(int, id_.split("-"))
        want = ["fail", "partial", "pass", "easy"][(i + j) % 4]
        if got[0]["grade"] != want:
            grades[id_] = (got[0]["grade"], want)
    ok("each answer carries the grade that was given for it", not grades, list(grades.items())[:5])
    every = [e for r in rows.values() for e in r.get("log", [])]
    ok("no error in any pair", not any(e.startswith("error") for e in every), [e[:120] for e in every if e.startswith("error")][:3])
    ok("nothing written was ever shown as set aside", not any("What you had written" in e for e in every), "")
    if (r := rows.get("kp-end")):
        ok("/clear with nothing open empties the tutor pane", r["log"] == [] and "Cleared" in r["status"], (r["log"][:2], r["status"][-80:]))
    if (r := rows.get("kp-clear-empty")):
        ok("/clear on an empty pane is harmless", r["log"] == [] and r["app"]["phase"] == "idle", r["log"][:2])
    if (r := rows.get("kp-undo-after-clear")):
        ok("after /clear the last grade can still be taken back", r["app"]["phase"] == "grading" and any("Grade taken back" in e for e in r["log"]), (r["app"]["phase"], r["log"][-1:]))
    if (r := rows.get("kp-regraded")):
        ok("and given again", r["app"]["phase"] == "idle" and any(e.startswith("grade") for e in r["log"]), (r["app"]["phase"], r["log"][-2:]))
    if (r := rows.get("kp-home-empty")):
        ok("moving in a chapter list filtered down to nothing goes nowhere and breaks nothing", r["tree"] == [] and not r["fatal"], (r["tree"][:2], r["fatal"][:80]))
    if (r := rows.get("kp-home-back")):
        ok("with the filter taken off the chapters are back", len(r["tree"]) > 5, len(r["tree"]))
    if (r := rows.get("kp-cards-empty")):
        ok("moving in a card list filtered down to nothing breaks nothing", r["cardRows"] == [] and not r["fatal"], (r["cardRows"][:2], r["fatal"][:80]))
    ok("after all of it the app is still up and asks a question", "kp-alive" in rows and rows["kp-alive"]["app"]["phase"] in ("open", "idle") and not rows["kp-alive"]["fatal"], sorted(rows)[-2:])
    reviews_before = len([e for e in ev if e.get("type") == "review" and not e.get("imported") and e.get("grade")])
    ok("clearing the pane removed nothing from the history: every graded answer is still on record", reviews_before >= len(graded) and len(graded) == len(asked) - len(dropped), (reviews_before, len(graded), len(asked)))


pair_checks()
drill_checks("k", False)
drill_checks("kt", True)

print(f"{count - len(failed)} of {count} end-to-end checks passed")
for f in failed:
    print("  FAIL", f)
sys.exit(1 if failed else 0)
