#!/usr/bin/env python3
"""Writes the made-up study folder the suite starts from where the real one is not at hand
(CI, and every system but the author's). It has the shape of a long-used BookDojo folder:
two dozen chapters of very different sizes with their text, the old tool's rows and review
history, drill goals and a file of Anki cards. Every word in it is invented for the tests.
  python3 tests/e2e/fixture/make.py     rewrites tests/e2e/fixture/BookDojo (same output every time)
"""
import json, os, random, shutil

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "BookDojo")
R = random.Random(20261228)

HEAD = """# Mastery goals

<!-- Optional overrides: uncomment and set. Otherwise the tutor detects them.
Modes: theory, code, challenge
Domain: general | compilers | concurrency | re | crypto | dsa | math
Language: C
Tags: OS::Concurrency, Crypto
-->

Modes: {modes}
Domain: {domain}
{tags}
## Goals

<!-- Outcomes: what you must be able to DO after this excerpt, and under what
     condition. One per bullet, start with "I can ...". -->

{goals}

## Topics

<!-- Questions and topics to master, one per bullet. The tutor will never ask
     these verbatim. -->

{topics}
"""

# slug, title, tags, how many topics, the things it is about (one chapter is filed nowhere: never tagged)
CHAPTERS = [
    ("crypto-block-ciphers", "Crypto basics: block ciphers, confusion and diffusion", "Crypto::BlockCiphers", 60, ["round", "key schedule", "substitution box", "permutation layer", "block", "mode of operation", "padding", "round key"]),
    ("crypto-stream-ciphers", "Crypto basics: stream ciphers", "Crypto::StreamCiphers", 57, ["keystream", "nonce", "counter", "shift register", "state", "period"]),
    ("made-up-traits", "Traits and generics", "Rust::Traits", 56, ["trait", "bound", "associated type", "impl block", "trait object", "blanket implementation"]),
    ("made-up-tides", "Tides", "Sea::Tides", 28, ["spring tide", "neap tide", "tidal range", "bulge", "harbour", "moon"]),
    ("made-up-bread", "Bread", "Kitchen::Baking", 24, ["starter", "crumb", "crust", "proof", "gluten", "oven spring"]),
    ("made-up-bridges", "Bridges", "Building::Bridges", 46, ["arch", "truss", "cable", "pier", "deck", "abutment"]),
    ("made-up-clocks", "Clocks", "Machines::Clocks", 41, ["escapement", "pendulum", "mainspring", "gear train", "balance wheel"]),
    ("made-up-bees", "Bees", "Garden::Bees", 11, ["hive", "queen", "comb", "swarm", "forager"]),
    ("made-up-maps", "Maps", "Travel::Maps", 60, ["projection", "scale", "contour", "legend", "grid", "bearing"]),
    ("made-up-sails", "Sails", "Sea::Sailing", 21, ["jib", "mainsail", "tack", "reef", "keel"]),
    ("made-up-glass", "Glass", "Materials::Glass", 19, ["melt", "anneal", "float bath", "temper", "batch"]),
    ("made-up-tea", "Tea", "Kitchen::Tea", 38, ["leaf", "oxidation", "steep", "kettle", "tannin"]),
    ("made-up-volcanoes", "Volcanoes", "Earth::Volcanoes", 60, ["magma", "vent", "ash", "caldera", "lava dome", "plate"]),
    ("msp430-hardware-overview", "MSP430 Hardware Overview", "Embedded::MSP430::Overview", 12, ["warp", "weft", "shuttle", "heddle", "reed"]),
    ("made-up-port-io", "03 Input Output: port IO", "Firmware::Intel::PortIO", 12, ["lock", "towpath", "summit level", "weir", "aqueduct"]),
    ("made-up-firmware-map", "The firmware memory map", "Firmware::Intel::MMIO", 5, ["bridle", "spar", "tail", "line"]),
    ("ret2-browser-js-fundamentals", "Browser JS fundamentals", "Ret2::Browser", 62, ["hammer", "damper", "soundboard", "string", "pedal", "key", "pin block", "action"]),
    ("made-up-bicycles", "Bicycles", "Machines::Bicycles", 68, ["chain", "sprocket", "spoke", "brake", "frame", "bearing"]),
    ("made-up-lighthouses", "Lighthouses", "Sea::Lighthouses", 98, ["lens", "lamp", "keeper", "fog signal", "tower", "beam", "flash pattern"]),
    ("made-up-paper", "Paper", "Materials::Paper", 68, ["pulp", "fibre", "press", "sizing", "sheet", "watermark"]),
    ("made-up-wool", "Wool", "Materials::Wool", 17, ["fleece", "carding", "spindle", "ply", "felt"]),
    ("made-up-salt", "Salt", "", 16, ["brine", "pan", "crystal", "cure"]),
]
STEMS = [
    "What does the {a} do, and what goes wrong without it?",
    "Why does the {a} come before the {b}?",
    "How would you explain the {a} to someone who has only seen the {b}?",
    "What is the difference between the {a} and the {b}?",
    "When is the {a} the wrong choice?",
    "What limits how far the {a} can be pushed?",
    "How does the {a} change when the {b} is doubled?",
    "Which mistake with the {a} is easiest to make, and how is it noticed?",
    "What would you measure to tell whether the {a} is working?",
    "Why is the {a} shaped the way it is?",
]


def topics(things, n):
    out, seen, k = [], set(), 0
    while len(out) < n:
        a, b = things[k % len(things)], things[(k * 7 + 3) % len(things)]
        q = STEMS[(k * 3 + k // len(things)) % len(STEMS)].format(a=a, b=b if b != a else "rest of it")
        k += 1
        if q in seen:
            q = q[:-1] + f", case {k}?"
        seen.add(q)
        out.append(q)
    return out


def text(title, things, paragraphs):
    lines = [f"# {title}", ""]
    for p in range(paragraphs):
        a, b, c = (things[(p + i) % len(things)] for i in range(3))
        lines += [
            f"The {a} is the part most people meet first. It works with the {b}: when one moves, the other answers,",
            f"and the {c} keeps the two from getting ahead of each other. Take the {a} away and the {b} still moves,",
            f"but nothing holds it to time, which is why the {c} is checked before anything else is blamed.",
            "",
        ]
    return "\n".join(lines)


def write(path, body):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(body)


def stamp(day, hour=10, minute=0):
    month = 9 + (day - 1) // 30
    return f"2026-{month:02d}-{(day - 1) % 30 + 1:02d}T{hour:02d}:{minute:02d}:00+00:00"


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    cards, reviews, card_id = {}, [], 0

    def rows(slug, kind_letter, kind, items, tags, reviewed):
        nonlocal card_id
        for i, item in enumerate(items, 1):
            card_id += 1
            row = {"card_id": card_id, "excerpt": slug, "item_id": f"{kind_letter}{i}", "kind": kind, "item": item, "tags": tags, "state": 1, "step": 0,
                   "stability": None, "difficulty": None, "last_review": None, "due": stamp(R.randint(1, 100), R.randint(0, 23))}
            if R.random() < reviewed:
                day = R.randint(1, 95)
                row.update(stability=round(R.uniform(0.4, 30), 2), difficulty=round(R.uniform(2, 9), 2), state=2, last_review=stamp(day), due=stamp(min(day + R.randint(1, 25), 120)))
            cards[f"{slug}/{kind_letter}{i}"] = row

    # The chapter the checks know by name. Its wording is fixed: they look for these phrases.
    slug = "comparch-14-2-transistors"
    transistor_topics = [
        "Why is it called a semi conductor?",
        "What does the gate of a transistor control?",
        "Why does a switch built from transistors need both an n-type and a p-type device?",
        "How does a transistor turn a small signal into a large one?",
        "What does CMOS stand for, and why does it draw so little power at rest?",
        "What are the 3 terminals for MOS transistors, and what is each one for?",
        "When does an n-channel device conduct, and when does a p-channel one?",
        "How is a NOT gate built from one n-type and one p-type device?",
        "How is a NAND gate built, and what is its truth table?",
        "Why is NAND called universal?",
        "What goes wrong if power is ever shorted to ground through two devices?",
        "Why must an output never be left connected to nothing?",
    ] + topics(["gate", "source", "drain", "channel", "threshold voltage", "truth table"], 12)
    transistor_goals = [
        "I can explain what a transistor is and what CMOS stands for, from memory.",
        "I can explain a MOS device as a switch controlled by a voltage, without notes.",
        "I can build a NOT gate and a NAND gate from n and p devices and give each truth table, on paper.",
        "I can explain why NAND is universal, from memory.",
    ]
    chapters = [(slug, "Lecture 14.2 Computer Architecture: Synchronous digital Systems: Transistors", "CS61C, CS61C::DigitalLogic::Transistors", transistor_topics, transistor_goals,
                 ["gate", "source", "drain", "channel", "switch"])]
    for slug, title, tags, n, things in CHAPTERS:
        goals = [f"I can explain what the {t} is for, from memory." for t in things[:4]]
        chapters.append((slug, title, tags, topics(things, n), goals, things))

    for slug, title, tags, qs, goals, things in chapters:
        domain = "crypto" if "Crypto" in tags else "general"
        write(os.path.join(OUT, "archive", slug, "MASTERY.md"),
              HEAD.format(modes="theory", domain=domain, tags=f"Tags: {tags}\n" if tags else "", goals="\n".join(f"- {g}" for g in goals), topics="\n".join(f"- {q}" for q in qs)))
        write(os.path.join(OUT, "archive", slug, "EXCERPT.md"), text(title, things, 2 + len(qs) // 6))
        write(os.path.join(OUT, "archive", slug, "summary.md"), f"# {title}\n\nNotes kept beside the chapter by the old tool.\n")
        tag_list = [t.strip().lower() for t in tags.split(",") if t.strip()]
        # The named chapter came over never studied: its first answer is a first answer.
        seen = 0 if slug == "comparch-14-2-transistors" else 1
        rows(slug, "D", "drill", qs, tag_list, 0.25 * seen)
        rows(slug, "G", "goal", [f"tracker: {g}" for g in goals], [], 0.5 * seen)
        rows(slug, "O", "outcome", [f"reworded: {g}" for g in goals[:2]], [], 0)
        rows(slug, "T", "theory", [f"theory: the {t}" for t in things[:3]], [], 0.3 * seen)
        rows(slug, "P", "probe", [f"probe: the {t}" for t in things[:2]], [], 0.3 * seen)
        rows(slug, "E", "exercise", [f"exercise: the {t}" for t in things[:2]], [], 0.2 * seen)
    # Rows of study tracks that never had a chapter of their own.
    for slug in ("track-made-up-knots", "track-made-up-stars"):
        rows(slug, "D", "drill", topics(["knot", "bend", "hitch", "loop"], 9), ["Tracks"], 0.2)
    # The first topic of the named chapter has no history: the first session asks it first.
    for key in ("comparch-14-2-transistors/D1", "comparch-14-2-transistors/D2", "comparch-14-2-transistors/D3", "comparch-14-2-transistors/D6"):
        cards[key].update(stability=None, difficulty=None, last_review=None, state=1)
    write(os.path.join(OUT, "state", "fsrs", "cards.json"), json.dumps(cards, indent=1, ensure_ascii=False) + "\n")

    # Review history: mostly misses and part-answers, a few passes, over seven chapters.
    reviewed = ["crypto-block-ciphers"] * 15 + ["made-up-tides", "made-up-tides", "crypto-stream-ciphers", "crypto-stream-ciphers", "made-up-traits", "made-up-traits",
                                               "made-up-bread", "made-up-bread", "made-up-maps", "made-up-maps", "ret2-browser-js-fundamentals", "ret2-browser-js-fundamentals", "made-up-clocks", "made-up-clocks"]
    for i, slug in enumerate(reviewed):
        item = f"D{i + 1}"  # each card once: history, but nothing yet to compare a forecast with
        grade = "fail" if i % 3 else ("pass" if i % 9 == 0 else "partial")
        reviews.append({"card_id": cards[f"{slug}/{item}"]["card_id"], "rating": {"fail": 1, "partial": 2, "pass": 3}[grade], "review_datetime": stamp(20 + i * 3, 9 + i % 8, i),
                        "review_duration": None, "excerpt": slug, "id": item, "grade": grade})
    write(os.path.join(OUT, "state", "fsrs", "reviews.jsonl"), "".join(json.dumps(r) + "\n" for r in reviews))

    goals = ["# Drill goals", "", "<!-- Format:", "## Goal g1 · <short title> — status: active", "Outcome: I can <do the thing>", "Cards:", "- <excerpt-slug>/<D-id>  \"<item>\"   [pass-days 0]", "-->", ""]
    for n, (slug, what) in enumerate([("crypto-block-ciphers", "all block-cipher cards"), ("made-up-traits", "all forms of generics"), ("ret2-browser-js-fundamentals", "all ret2 cards"), ("made-up-tides", "the tides")], 1):
        goals += [f"## Goal g{n} · {what} — status: active", f"Outcome: I have mastery over {what}.", "Cards:"]
        count = 62 if slug.startswith("ret2") else 5
        goals += [f"- {slug}/D{i}  \"{cards[f'{slug}/D{i}']['item']}\"   [pass-days 0]" for i in range(1, count + 1)]
        goals += ["Log:", f"- 2026-12-19 — rotation start · 0/5 clean", ""]
    write(os.path.join(OUT, "DRILL_GOALS.md"), "\n".join(goals))

    deck = ["TARGET DECK: BookDojo::Crypto::BlockCiphers", "SLUG: crypto-block-ciphers", "<!-- Vet every card: set STATUS to approved or rejected. -->",
            "# Session Cards — Confusion and diffusion — 2026-11-29", "<!-- Fronts are the learner's own questions. -->"]
    made = [("What is confusion in cryptography?", "Making the link between key and output too tangled to follow.", "D27"), ("What does confusion hide?", "How the key relates to the output.", "D27"), ("What does diffusion spread?", "Each input bit over many output bits.", "D27"),
            ("Why are rounds repeated?", "One round mixes too little; repeating it compounds the mixing.", "D3"),
            ("What does a round key come from?", "The key schedule, which stretches the one key into one per round.\n\n```c\nfor (int r = 0; r < rounds; r++)\n    state = round(state, key[r]);\n```", "D8"),
            ("What is a block?", "The fixed number of bits the cipher turns at a time.", "D5"), ("Why is padding needed?", "A message is rarely a whole number of blocks.", "D7"),
            ("What does a mode of operation add?", "A rule for chaining blocks, so equal blocks do not give equal output.", "D6"), ("What makes a substitution box strong?", "No simple pattern between what goes in and what comes out.", "D3")]
    for i, (front, back, row) in enumerate(made):
        deck += ["START", "Basic", f"Front: {front}", f"Back: {back}", "Tags: crypto block-ciphers concept", f"Rows: {row}", "END", "<!-- STATUS: approved -->", f"<!--ID: {1796001328500 + i * 47}-->", ""]
    write(os.path.join(OUT, "cards", "anki-crypto-block-ciphers-2026-11-29.md"), "\n".join(deck))
    print(f"{len(chapters)} chapters, {len(cards)} rows, {len(reviews)} reviews")


if __name__ == "__main__":
    main()
