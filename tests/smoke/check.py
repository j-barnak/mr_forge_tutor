#!/usr/bin/env python3
"""Reads what tests/smoke/run.sh recorded and says whether the app did its job."""
import glob, json, os, subprocess, sys

W, BIN = sys.argv[1], sys.argv[2]
MODE = sys.argv[3] if len(sys.argv) > 3 else ""
fails = 0
def check(what, ok, got=""):
    global fails
    print(("ok   " if ok else "FAIL ") + what + ("" if ok else f": {str(got)[:400]}"))
    fails += 0 if ok else 1
def steps(name):
    path = os.path.join(W, f"report-{name}.jsonl")
    return {d.get("step"): d for d in map(json.loads, open(path, encoding="utf-8"))} if os.path.exists(path) else {}
def read(*parts):
    path = os.path.join(W, "data", *parts)
    return open(path, encoding="utf-8").read() if os.path.exists(path) else ""
first, second = steps("first"), steps("second")
def at(run, step):
    r = run.get(step)
    if r is None:
        check(f"reached step {step}", False, "the run stopped before it: " + ", ".join(list(run)[-3:]))
    return r

version = subprocess.run([BIN, "--version"], capture_output=True, text=True, encoding="utf-8", errors="replace").stdout.strip()
check("the app says which version and build it is", version and "(" in version, version)
if (r := at(first, "s-start")):
    print("     running on: " + r.get("ua", "?"))
    check("it starts on empty data, on its prompt, with nothing broken", r["focus"] == "prompt" and not r["fatal"] and "Tutor" in r["shown"], (r["focus"], r["shown"], r["fatal"]))
    check("its own fonts are loaded", all(r["fonts"]), r["fonts"])
for run in (first, second):
    for step, r in run.items():
        if r.get("fatal"):
            check(f"no crash screen at {step}", False, r["fatal"])
        if any(e.startswith("error") for e in r.get("feed", [])):
            check(f"no error line at {step}", False, [e for e in r["feed"] if e.startswith("error")][-1])
if (r := at(first, "s-new")):
    check("a new chapter opens on its topics, with the keyboard in the editor", r["focus"] == "ed-mastery" and r["shown"] == ["Topics", "Tutor"] and r["app"]["chapter"] == "smoke-chapter", (r["focus"], r["shown"]))
    ed = r["editors"].get("topics", {})
    check("the editor shows that chapter's topics as one ordinary window", ed.get("file", "").replace("\\", "/").endswith("smoke-chapter/MASTERY.md") and ed.get("wins") == 1 and ed.get("buftype") == "", ed)
if at(first, "s-topics"):
    m = read("chapters", "smoke-chapter", "MASTERY.md")
    check("topics typed in the editor are on disk", "- What does a smoke test check?" in m and "- Why is it run first?" in m, m[-200:])
    clip = open(os.path.join(W, "clipboard.txt"), encoding="utf-8", errors="replace").read() if os.path.exists(os.path.join(W, "clipboard.txt")) else ""
    check("a line copied in the editor is on the system clipboard", "Why is it run first?" in clip, repr(clip[:120]))
if (r := at(first, "s-start")):
    backend = {"i3": "x11", "sway-x": "x11", "sway": "wayland"}.get(MODE)
    if backend:
        check(f"the window is drawn through {backend}, as this desktop needs", r["app"].get("backend") == backend, r["app"].get("backend"))
if (r := at(first, "s-text-open")):
    check("the chapter's text opens beside the tutor, keyboard in it", r["focus"] == "ed-excerpt" and "Excerpt" in r["shown"], (r["focus"], r["shown"]))
if at(first, "s-text"):
    check("the chapter's text is on disk", "nothing else is worth testing if it fails" in read("chapters", "smoke-chapter", "EXCERPT.md"), read("chapters", "smoke-chapter", "EXCERPT.md")[-200:])
if (r := at(first, "s-done")):
    check("finishing the chapter puts its two topics in rotation", "2 topics in rotation" in r["status"], r["status"])
if (r := at(first, "s-asked")):
    check("a question is asked and the keyboard is in the answer", r["focus"] == "ed-answer" and r["question"].startswith("smoke-chapter/D"), (r["focus"], r["question"]))
if (r := at(first, "s-grading")):
    b = r.get("buttons") or []
    check("the four grades are buttons: Again, Hard, Good, Easy, each saying when the topic returns", len(b) == 4 and all(w in x for w, x in zip(("Again", "Hard", "Good", "Easy"), b)) and all(any(u in x for u in ("min", "day", "hour")) for x in b), b)
    check("the status line names the grades the same way", "1 Again" in r["status"] and "4 Easy" in r["status"], r["status"])
if (r := at(first, "s-graded")):
    check("clicking Good grades the answer", any("Good" in e and e.startswith("grade") for e in r["feed"]), r["feed"][-2:])
if (r := at(first, "s-undone")):
    check("/undo takes the grade back and offers the grades again", "Grade taken back" in r["status"] and len(r.get("buttons") or []) == 4, r["status"])
if (r := at(first, "s-regraded")):
    check("the answer is graded again, as Easy", any("Easy" in e and e.startswith("grade") for e in r["feed"][-1:]), r["feed"][-1:])
if (r := at(first, "s-home")):
    check("/home shows the chapters as the whole upper part", r["app"]["home"] and r["shown"] == ["Chapters", "Tutor"] and r["focus"] == "side-home", (r["shown"], r["focus"]))
    check("both chapters are listed", any("Smoke Chapter" in t for t in r["tree"]) and any("Second Chapter" in t for t in r["tree"]), r["tree"])
if (r := at(first, "s-clicked")):
    check("one click on a chapter opens its topics, keyboard in the editor", r["app"]["chapter"] == "smoke-chapter" and not r["app"]["home"] and r["shown"] == ["Topics", "Tutor"] and r["focus"] == "ed-mastery", (r["app"]["chapter"], r["shown"], r["focus"]))
    check("the editor shows the clicked chapter", r["editors"].get("topics", {}).get("file", "").replace("\\", "/").endswith("smoke-chapter/MASTERY.md"), r["editors"].get("topics"))
if at(first, "s-click-typed"):
    check("what is typed after the click lands in that chapter and no other", "Typed after one click?" in read("chapters", "smoke-chapter", "MASTERY.md") and "Typed after one click?" not in read("chapters", "second-chapter", "MASTERY.md"))
    check("the chapter left behind kept what was typed in it", "- What is the second chapter for?" in read("chapters", "second-chapter", "MASTERY.md"), read("chapters", "second-chapter", "MASTERY.md")[-120:])
if (r := at(first, "s-cha-enter")):
    check("/cha and Enter opens the chapter list", "Chapters" in r["shown"] and r["focus"] == "side-home" and r["input"] == "", (r["shown"], r["focus"], r["input"]))
if (r := at(first, "s-tab")):
    check("Tab finishes /veri as /verify", r["input"].strip() == "/verify", r["input"])
if (r := at(first, "s-verify")):
    check("/verify finds everything intact", any("Everything is intact" in e for e in r["feed"][-1:]), r["feed"][-1:])
if (r := at(first, "s-option-0")):
    check("Alt+0 goes Home even when the system turns the key into another character (macOS Option)", r["app"]["home"] and r["focus"] == "side-home", (r["app"]["home"], r["focus"]))
if (r := at(first, "s-option-3")):
    check("Alt+3 goes to the prompt the same way", r["focus"] == "prompt", r["focus"])
at(first, "s-end")

# Started again on the same data.
if (r := at(second, "r-start")):
    check("started again: it opens on Home, since there is more than one chapter", r["app"]["home"] and not r["fatal"], (r["app"]["home"], r["fatal"]))
    check("started again: the chapters are there", any("Smoke Chapter" in t for t in r["tree"]) and any("Second Chapter" in t for t in r["tree"]), r["tree"])
if (r := at(second, "r-open")):
    check("started again: /open by a word of the name shows that chapter", r["app"]["chapter"] == "second-chapter" and not r["app"]["home"], (r["app"]["chapter"], r["app"]["home"]))
if (r := at(second, "r-topics")):
    check("started again: its topics are as they were typed", "What is the second chapter for?" in r["mastery"], r["mastery"][-200:])
if (r := at(second, "r-today")):
    check("started again: today counts the one answer, graded once in the end", "1 recall" in r["side"].replace("recalls", "recall") or "recalls today · 1" in r["side"], r["side"][:300])
if (r := at(second, "r-verify")):
    check("started again: /verify finds everything intact", any("Everything is intact" in e for e in r["feed"]), r["feed"][-2:])
at(second, "r-end")

# What is on disk.
events = [json.loads(l) for f in glob.glob(os.path.join(W, "data", "log", "*.jsonl")) for l in open(f, encoding="utf-8") if l.strip()]
reviews = [e for e in events if e.get("type") == "review"]
undone = {e["amends"] for e in reviews if e.get("amends")}
kept = [e for e in reviews if not e.get("amends") and e.get("id") not in undone]
check("history holds the grade, its taking back, and the grade given instead", len(reviews) == 3 and len(undone) == 1 and len(kept) == 1 and kept[0].get("grade") == "easy", [(e.get("grade"), e.get("amends")) for e in reviews])
check("the answer's study time is recorded once", len([e for e in events if e.get("type") == "time"]) == 1, [e for e in events if e.get("type") == "time"])
check("the answer that was typed is kept with its review", any("It checks that the thing starts." in (e.get("answer") or "") for e in reviews), [e.get("answer") for e in reviews])
check("every line of history is sealed and reads back", all("id" in e and "at" in e for e in events) and len(events) > 5, len(events))
check("the web view's own files are not in the study folder", not any(os.path.exists(os.path.join(W, "data", n)) for n in ("storage", "mediakeys", "WebKitCache", "localstorage")), os.listdir(os.path.join(W, "data")))
out = subprocess.run([BIN, "path"], capture_output=True, text=True, encoding="utf-8", errors="replace", env={**os.environ, "FORGE_DATA": os.path.join(W, "data"), "XDG_CONFIG_HOME": os.path.join(W, "config")}).stdout.strip()
check("the app was working on the throwaway data only", os.path.realpath(out) == os.path.realpath(os.path.join(W, "data")), out)
print(f"\nsmoke: {'passed' if fails == 0 else str(fails) + ' FAILED'}")
sys.exit(1 if fails else 0)
