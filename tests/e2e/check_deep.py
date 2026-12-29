"""Checks over the deep lanes of the end-to-end suite (see run.sh):
every editor state against every operation, every pair of pane actions, and
seeded random walks. One check per case, pair or step; a failure names it."""
import glob, json, os, re, sys

EDITOR_IDS = {"ed-mastery": "topics", "ed-answer": "answer", "ed-excerpt": "text", "ed-cards": "cards", "ed-vimrc": "vimrc", "ed-todo": "todo", "ed-confusions": "confusions"}
# The element that has the keyboard, for each pane the app says is focused.
FOCUS_IDS = {
    "Mastery": {"ed-mastery"}, "Answer": {"ed-answer"}, "Tutor": {"prompt"}, "Goals": {"side-goals"}, "Today": {"side-today"},
    "Home": {"side-home", "home-filter", "home-ask"}, "Vimrc": {"ed-vimrc"}, "Todo": {"ed-todo"}, "Confusions": {"ed-confusions"}, "Cards": {"ed-cards", "cards-list", "card-suggestion"},
    "Excerpt": {"ed-excerpt", "side-excerpt"},
}
PANE_NAMES = {"Mastery": "Topics", "Answer": "Answer", "Tutor": "Tutor", "Excerpt": "Excerpt", "Cards": "Anki", "Goals": "Goals", "Today": "Today", "Home": "Chapters", "Vimrc": "Vim settings", "Todo": "To do", "Confusions": "Confusions"}


def load(path):
    rows = []
    try:
        for line in open(path, errors="replace"):
            try:
                rows.append(json.loads(line))
            except ValueError:
                pass
    except FileNotFoundError:
        pass
    return rows


def errors(r):
    return [e for e in r.get("feed", r.get("log", [])) if e.startswith("error")]


def new_errors(before, after):
    """Error lines in `after` that were not there in `before` (the feed only grows)."""
    seen = list(errors(before)) if before else []
    out = []
    for e in errors(after):
        if e in seen:
            seen.remove(e)
        else:
            out.append(e[:240].replace("\n", " "))
    return out


def whole(probe):
    """What is wrong with an editor pane, or nothing: one ordinary window on its own text."""
    if probe is None:
        return None
    if probe.get("blocking"):
        return "waiting at a prompt"
    bad = []
    if not probe.get("own"): bad.append("its text is not loaded")
    if not probe.get("current"): bad.append(f"showing {os.path.basename(probe.get('name') or '') or 'another buffer'}")
    if probe.get("buftype"): bad.append(f"buffer type {probe['buftype']}")
    if probe.get("wins") != 1: bad.append(f"{probe.get('wins')} windows")
    if probe.get("tabs") != 1: bad.append(f"{probe.get('tabs')} tabs")
    if probe.get("cmdwin"): bad.append("command-line window open")
    return ", ".join(bad) or None


def right_file(r, which="topics"):
    """The topics (or text) editor shows the open chapter's file. Returns what is wrong, or nothing."""
    chapter = r.get("app", {}).get("chapter")
    probe = r.get("editors", {}).get(which)
    if not chapter or not probe or probe.get("blocking"):
        return None
    want = f"chapters/{chapter}/{ {'topics': 'MASTERY', 'text': 'EXCERPT', 'confusions': 'CONFUSIONS'}[which] }.md"
    shown = (probe.get("file") or "").replace("\\", "/")
    if not shown.endswith(want):
        return f"the {which} editor shows {shown.split('chapters/')[-1]} while the open chapter is {chapter}"
    return None


def focus_problems(r):
    """One pane has the keyboard, it is the one the app means, and it is on screen."""
    app = r.get("app", {})
    out = []
    if r.get("fatal"):
        out.append("fatal: " + r["fatal"][:120])
    if r.get("palette") or app.get("palette"):
        return out
    pane = app.get("focus")
    fid = r.get("focus") or ""
    if not r.get("focusVisible"):
        out.append(f"the keyboard is in something not on screen ({fid or r.get('focusTag')})")
    elif pane in FOCUS_IDS and fid not in FOCUS_IDS[pane]:
        out.append(f"the app says {pane} has the keyboard, the page has it in {fid or r.get('focusTag')}")
    shown = r.get("shown", [])
    focused = r.get("focusedPanes", [])
    if pane in PANE_NAMES and len(focused) != 1:
        out.append(f"{len(focused)} panes marked as focused: {focused}")
    side = app.get("side", "None")
    m = re.match(r"Some\((\w+)\)", side)
    if m and not app.get("zoom") and PANE_NAMES.get(m.group(1)) not in shown:
        out.append(f"the side pane {m.group(1)} is open but not on screen: {shown}")
    return out


def signature(r):
    app = r.get("app", {})
    # The full chapter page (/home) stands in for the work while it is open: part of the state.
    return (app.get("layout"), app.get("side"), app.get("editing_text"), bool(app.get("zoom")), app.get("focus") if app.get("zoom") else "", bool(app.get("chapter")), bool(app.get("home")))


def read(path):
    try:
        return open(path, errors="replace").read()
    except (FileNotFoundError, IsADirectoryError):
        return ""


def files_with(data, marker):
    """Chapter files (as chapter/NAME) that hold `marker`."""
    out = []
    for f in glob.glob(os.path.join(data, "chapters", "*", "*.md")):
        # A copy made by hand with :saveas is the learner's own file; the chapter is its topics and its text.
        if os.path.basename(f) in ("MASTERY.md", "EXCERPT.md") and marker in read(f):
            out.append("/".join(f.split(os.sep)[-2:]))
    return sorted(out)


def nothing_lost(rows, data):
    """No chapter the app ever listed is gone, and each still has its topics and its text on disk."""
    out, ever = [], set()
    for r in rows:
        app = r.get("app")
        if not app or "chapters" not in app:
            continue
        now = set(app["chapters"]) | set(app["removed"])
        gone = ever - now
        if gone:
            out.append(f"at {r['step']}: {sorted(gone)} no longer exists anywhere")
        both = set(app["chapters"]) & set(app["removed"])
        if both:
            out.append(f"at {r['step']}: {sorted(both)} is both listed and deleted")
        ever |= now
    # Every item put on the to-do list is still on it at the end.
    todo = read(os.path.join(data, "TODO.md"))
    for r in rows:
        note = (r.get("fuzz") or {}).get("note")
        if isinstance(note, dict) and note.get("todoAdded") and note["todoAdded"] not in todo:
            out.append(f"the to-do item {note['todoAdded']!r}, added at {r['step']}, is not on the list at the end")
    # Every confusion written down is, at the end, in the file of the chapter it was written
    # for, once, and in no other chapter's: whatever was switched, settled, parked or closed since.
    for r in rows:
        note = (r.get("fuzz") or {}).get("note")
        mark = isinstance(note, dict) and (note.get("confAdded") or note.get("confTyped"))
        if not mark:
            continue
        chapter = (r.get("app") or {}).get("chapter")
        found = sorted(c for c in os.listdir(os.path.join(data, "chapters")) if mark in read(os.path.join(data, "chapters", c, "CONFUSIONS.md")))
        landed = "Written down" in r.get("status", "") or "Confusions saved" in r.get("status", "")
        if landed and found != [chapter]:
            out.append(f"the confusion {mark!r}, written at {r['step']} for {chapter}, is in {found or 'no chapter'} at the end")
        elif not landed and any(c != chapter for c in found):
            out.append(f"the confusion {mark!r} ({r['step']}, {chapter}) turned up in another chapter: {found}")
        if found == [chapter] and read(os.path.join(data, "chapters", chapter, "CONFUSIONS.md")).count(mark) != 1:
            out.append(f"the confusion {mark!r} is in {chapter} more than once")
    for c in sorted(ever):
        for name in ("MASTERY.md", "EXCERPT.md"):
            if not read(os.path.join(data, "chapters", c, name)).strip():
                out.append(f"{c}/{name} is missing or empty on disk")
    return out


def tree_problems(r):
    """Home, unfiltered: every chapter is listed once, and nothing else is."""
    app = r.get("app", {})
    items = r.get("items") or []
    if not items or r.get("homeFilter") or "chapters" not in app or r.get("homeAsk") or r.get("homeConfirm"):
        return []
    listed = [i[2:] for i in items if i.startswith("c:")]
    out = []
    # The chapter you were in is shown first as well, as "Continue".
    twice = sorted({c for c in listed if listed.count(c) > 2 or (listed.count(c) == 2 and c != app.get("chapter"))})
    if twice:
        out.append(f"listed more than once: {twice}")
    if set(listed) != set(app["chapters"]):
        out.append(f"list and app disagree: only on screen {sorted(set(listed) - set(app['chapters']))}, only in the app {sorted(set(app['chapters']) - set(listed))}")
    shelves = [i[2:] for i in items if i.startswith("s:")]
    if len(shelves) != len(set(s.lower() for s in shelves)):
        out.append(f"a book or section is listed twice: {sorted(shelves)}")
    return out


def verify_clean(rows):
    last = rows[-1] if rows else {}
    tail = last.get("feed", last.get("log", []))[-3:]
    ok = any(e.startswith("note: Everything is intact.") for e in tail)
    return None if ok else f"/verify did not come back clean: {' / '.join(tail)[-400:]}"


def run(root, check):
    lanes = sorted(glob.glob(os.path.join(root, "deep-*")))
    views = {}

    def view_check(lane, r):
        """The panes on screen depend on the state alone, never on how it was reached."""
        if r.get("palette") or "app" not in r:
            return None
        sig, seen = signature(r), tuple(r.get("shown", []))
        first = views.setdefault(sig, (seen, lane, r["step"]))
        if first[0] != seen:
            return f"panes {list(seen)} here, but {list(first[0])} at {first[1]}/{first[2]} in the same state {sig}"
        return None

    for lane_dir in lanes:
        lane = os.path.basename(lane_dir)
        rows = [r for r in load(os.path.join(lane_dir, "report.jsonl")) if r.get("step") != "done"]
        steps = {r["step"]: r for r in rows}
        data = os.path.join(lane_dir, "data")
        finished = any(r["step"].endswith("-end") for r in rows)
        check(f"{lane}: the lane ran to its end", finished, f"last step on record: {rows[-1]['step'] if rows else 'none'}")
        for problem in nothing_lost(rows, data)[:5]:
            check(f"{lane}: nothing is ever lost", False, problem)
        check(f"{lane}: nothing is ever lost", True)
        if finished and not lane.startswith("deep-p"):
            bad = verify_clean(rows)
            check(f"{lane}: /verify is clean at the end", bad is None, bad)

        if lane.startswith("deep-e"):
            shard = lane[len("deep-e"):]
            cases = sorted({r["case"]["n"] for r in rows if "case" in r})
            for n in cases:
                a, b, c = steps.get(f"e{n}-state"), steps.get(f"e{n}-after"), steps.get(f"e{n}-post")
                tag = (a or b or c)["case"]
                label = f"{lane}: {tag['area']} editor, {tag['state']}, then {tag['op']}"
                if not (a and b and c):
                    check(label, False, "the case did not finish")
                    continue
                bad = []
                bad += [f"error: {e}" for e in new_errors(a, c)]
                bad += [f"keyboard: {m}" for m in (a.get("misses") or []) + (c.get("misses") or [])]
                for r in (b, c):
                    bad += [f"{r['step']}: {p}" for p in focus_problems(r)]
                    for which in ("topics", "text", "confusions"):
                        if which == "text" and not (r["app"].get("editing_text") and r["app"].get("side") == "Some(Excerpt)"):
                            continue
                        if which == "confusions" and r["app"].get("side") != "Some(Confusions)":
                            continue
                        if (p := right_file(r, which)):
                            bad.append(f"{r['step']}: {p}")
                    if (p := view_check(lane, r)):
                        bad.append(f"{r['step']}: {p}")
                for which, probe in c.get("editors", {}).items():
                    if which == "text" or (which in ("cards", "vimrc")):
                        continue
                    # Typed in last, the topics editor must be whole; one nobody went back to may still show its prompt.
                    if (p := whole(probe)) and not (which != "topics" and p == "waiting at a prompt"):
                        bad.append(f"after it all, the {which} editor is not whole: {p}")
                # What was typed before the operation is in the chapter it was typed in, and nowhere else.
                work = f"zeta-work-{shard}"
                want = {"topics": [f"{work}/MASTERY.md"], "text": [f"{work}/EXCERPT.md"], "answer": []}[tag["area"]]
                got = files_with(data, tag["marker"])
                if got != want:
                    bad.append(f"typed before ({tag['marker']}): expected in {want or 'no chapter file'}, found in {got or 'none'}")
                # What was typed afterwards is in the chapter that was open then.
                now = c["app"].get("chapter")
                for mk, name in ((f"pk{n}q", "MASTERY.md"), (f"pt{n}q", "EXCERPT.md")):
                    got = files_with(data, mk)
                    if got != [f"{now}/{name}"]:
                        bad.append(f"typed afterwards ({mk}): expected in {now}/{name}, found in {got or 'none'}")
                if f"pk{n}q" not in (c.get("editors", {}).get("topics", {}).get("text") or ""):
                    bad.append("typed afterwards: not in the topics editor")
                check(label, not bad, " | ".join(bad))

        elif lane.startswith("deep-p"):
            pairs = sorted({r["pair"]["n"] for r in rows if "pair" in r})
            for n in pairs:
                a, b, t = steps.get(f"p{n}-a"), steps.get(f"p{n}-b"), steps.get(f"p{n}-typed")
                tag = (a or b)["pair"]
                label = f"{lane}: {tag['a']} then {tag['b']}"
                if not (a and b):
                    check(label, False, "the pair did not finish")
                    continue
                bad = [f"error: {e}" for e in new_errors(steps.get("p-start"), b)]
                for r in (a, b):
                    bad += [f"{r['step']}: {p}" for p in focus_problems(r)]
                    if (p := right_file(r)):
                        bad.append(f"{r['step']}: {p}")
                    # The confusions pane, when it is up, holds the open chapter's confusions and no other's.
                    if r["app"].get("side") == "Some(Confusions)" and (p := right_file(r, "confusions")):
                        bad.append(f"{r['step']}: {p}")
                    if (p := view_check(lane, r)):
                        bad.append(f"{r['step']}: {p}")
                if t:
                    typed = t["typed"]
                    probe = t.get("editors", {}).get(typed["editor"], {})
                    if typed["marker"] not in (probe.get("text") or ""):
                        bad.append(f"typing did not reach the {typed['editor']} editor that had the keyboard")
                    if (p := whole(probe)):
                        bad.append(f"the {typed['editor']} editor is not whole: {p}")
                    if typed["editor"] in ("topics", "text"):
                        name = "MASTERY.md" if typed["editor"] == "topics" else "EXCERPT.md"
                        got, want = files_with(data, typed["marker"]), [f"{t['app'].get('chapter')}/{name}"]
                        if got != want:
                            bad.append(f"typed ({typed['marker']}): expected in {want}, found in {got or 'none'}")
                check(label, not bad, " | ".join(bad))

        elif lane.startswith("deep-f"):
            walk = [r for r in rows if "fuzz" in r]
            start = steps.get("f-start", {})
            trail = lambda i: " > ".join(f"{r['fuzz']['i']}:{r['fuzz']['action']}" for r in walk[max(0, i - 6):i + 1])
            prev = start
            for i, r in enumerate(walk):
                f = r["fuzz"]
                label = f"{lane}: seed {start.get('seed')}, step {f['i']} ({f['action']})"
                bad = [f"error: {e}" for e in new_errors(prev, r)]
                note = f.get("note")
                if isinstance(note, dict) and note.get("threw"):
                    bad.append(f"the step itself failed: {note['threw']}")
                if isinstance(note, dict) and "homeMiss" in note:
                    bad.append(f"Alt+0 did not put the keyboard in the chapter list (it was in {note['homeMiss']})")
                bad += focus_problems(r)
                for which in ("topics", "text", "confusions"):
                    if which == "text" and not (r["app"].get("editing_text") and r["app"].get("side") == "Some(Excerpt)"):
                        continue
                    if which == "confusions" and r["app"].get("side") != "Some(Confusions)":
                        continue
                    if (p := right_file(r, which)):
                        bad.append(p)
                # The mark on the chapter list is the number of confusions open on disk, for every chapter, at every step.
                if "confused" in r["app"]:
                    for c, n in sorted(r["app"]["confused"].items()):
                        if n < 1:
                            bad.append(f"{c} is marked as confused with {n} open")
                    if isinstance(note, dict) and note.get("confAdded") and "Written down" in r.get("status", ""):
                        if not r["app"]["confused"].get(r["app"].get("chapter") or "", 0):
                            bad.append(f"a confusion was written down for {r['app'].get('chapter')} and the chapter is not marked")
                if (p := view_check(lane, r)):
                    bad.append(p)
                bad += tree_problems(r)
                # An answer that was written is never dropped by asking for the next question, by any route.
                if isinstance(note, dict) and "answered" in note:
                    at = (r["app"].get("phase"), r["app"].get("asked"))
                    if at[0] not in ("sure", "busy", "grading") or (at[0] != "busy" and at[1] != note["asked"]):
                        bad.append(f"the answer written for {note['asked']} was not handed in by {note['by']}: the app is at {at}")
                for e in r.get("log", [])[len(prev.get("log", [])):]:
                    if "What you had written" in e:
                        bad.append(f"something written was set aside ungraded: {e[:160]}")
                if isinstance(note, dict) and "typed" in note:
                    typed = note["typed"]
                    probe = r.get("editors", {}).get(typed["editor"], {})
                    if typed["marker"] not in (probe.get("text") or ""):
                        bad.append(f"typing did not reach the {typed['editor']} editor that had the keyboard")
                    if (p := whole(probe)):
                        bad.append(f"the {typed['editor']} editor is not whole after typing: {p}")
                    if typed["editor"] in ("topics", "text"):
                        name = "MASTERY.md" if typed["editor"] == "topics" else "EXCERPT.md"
                        got, want = files_with(data, typed["marker"]), [f"{r['app'].get('chapter')}/{name}"]
                        if got != want:
                            bad.append(f"typed ({typed['marker']}): expected in {want}, found in {got or 'none'}")
                check(label, not bad, " | ".join(bad) + (f" || the steps before: {trail(i)}" if bad else ""))
                prev = r


if __name__ == "__main__":
    failed, count = [], 0

    def check(name, ok, detail=""):
        global count
        count += 1
        if not ok:
            failed.append(f"{name}: {str(detail)[:900]}")

    run(sys.argv[1], check)
    print(f"{count - len(failed)} of {count} deep checks passed")
    for f in failed[:int(os.environ.get("SHOW", "60"))]:
        print("  FAIL", f)
    if len(failed) > 60:
        print(f"  ... and {len(failed) - 60} more")
    sys.exit(1 if failed else 0)
