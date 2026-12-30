"""Ask Anki's own scheduler what each grade would do, over random histories, and write it down
for the app's scheduler to be held against.

It uses the `anki` library (Anki's scheduler itself) on a scratch collection made here and
thrown away: the Anki on this computer and its collection are never opened.

    python3 -m venv /tmp/anki-says && /tmp/anki-says/bin/pip install anki
    /tmp/anki-says/bin/python tools/anki_says.py /tmp/anki_says.json 1000
    FORGE_ANKI_SAYS=/tmp/anki_says.json cargo test -p forge-core anki_itself -- --ignored
"""
import sys, os, json, tempfile, random, shutil
from anki.collection import Collection
from anki.scheduler.v3 import CardAnswer
RATING = {1: CardAnswer.AGAIN, 2: CardAnswer.HARD, 3: CardAnswer.GOOD, 4: CardAnswer.EASY}
def flat(s):
    n = s.normal; k = n.WhichOneof("kind")
    if k == "learning":
        l = n.learning; return {"kind": "learning", "secs": l.scheduled_secs, "left": l.remaining_steps, "s": l.memory_state.stability, "d": l.memory_state.difficulty}
    if k == "relearning":
        l = n.relearning.learning; return {"kind": "relearning", "secs": l.scheduled_secs, "left": l.remaining_steps, "days": n.relearning.review.scheduled_days, "s": l.memory_state.stability, "d": l.memory_state.difficulty}
    if k == "review":
        r = n.review; return {"kind": "review", "days": r.scheduled_days, "s": r.memory_state.stability, "d": r.memory_state.difficulty}
    return {"kind": k}
def travel(col, cid, days):
    """The same collection, `days` days later: everything that happened moves that far into the past."""
    # The card carries its memory and the time of its last answer; the answer log is not read for either.
    col.db.execute("delete from revlog where cid = ?", cid)
    if not days: return
    typ, queue, due, data = col.db.first("select type, queue, due, data from cards where id = ?", cid)
    data = json.loads(data)
    if "lrt" in data: data["lrt"] -= days * 86400
    due = due - days * 86400 if queue == 1 else due - days if queue in (2, 3) else due
    col.db.execute("update cards set due = ?, data = ? where id = ?", due, json.dumps(data, separators=(",", ":")), cid)
out = {"configs": []}
rng = random.Random(20261230)
for retention, maximum in [(0.95, 365), (0.9, 36500), (0.85, 36500)]:
    d = tempfile.mkdtemp()
    col = Collection(os.path.join(d, "c.anki2"))
    col.set_config("fsrs", True)
    conf = col.decks.get_config(1); conf["desiredRetention"] = retention; conf["rev"]["maxIvl"] = maximum; conf["new"]["perDay"] = 9999; conf["rev"]["perDay"] = 9999
    col.decks.update_config(conf)
    cases = []
    for i in range(int(sys.argv[2])):
        n = col.new_note(col.models.by_name("Basic")); n["Front"] = f"q{retention}{i}"; n["Back"] = "a"; col.add_note(n, 1)
        cid = n.cards()[0].id
        steps = []
        for _ in range(rng.randint(1, 9)):
            st = col._backend.get_scheduling_states(cid)
            grade = rng.choices([1, 2, 3, 4], [2, 2, 5, 1])[0]
            steps.append({"grade": grade, "states": {str(g): flat(getattr(st, name)) for g, name in [(1, "again"), (2, "hard"), (3, "good"), (4, "easy")]}})
            card = col.get_card(cid); card.start_timer()
            col.sched.answer_card(col.sched.build_answer(card=card, states=st, rating=RATING[grade]))
            gap = rng.choices([0, 1, 2, rng.randint(3, 20), rng.randint(21, 400)], [4, 2, 1, 3, 2])[0]
            steps[-1]["gap"] = gap
            travel(col, cid, gap)
        cases.append(steps)
    out["configs"].append({"retention": retention, "maximum": maximum, "cases": cases})
    col.close(); shutil.rmtree(d)
json.dump(out, open(sys.argv[1], "w"))
print(sum(len(c) for cfg in out["configs"] for c in cfg["cases"]), "answers written")
