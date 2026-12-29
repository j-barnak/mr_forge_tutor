"""Stand-ins for the two outside services, for the end-to-end check only.

POST /v1/messages  -> a streamed Messages API reply chosen by what was asked
POST /             -> AnkiConnect
Every request is appended to <log> as one JSON line.
"""
import json, re, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LOG = sys.argv[2]
notes = {}       # id -> note
next_note = [1001]


def record(kind, body, headers=None, path=""):
    with open(LOG, "a") as f:
        f.write(json.dumps({"kind": kind, "body": body, "headers": headers or {}, "path": path}) + "\n")


def api_reply(body):
    """(text, tool_name, tool_input) for a request."""
    user = body["messages"][-1]["content"]
    if isinstance(user, list):
        user = " ".join(b.get("text", "") for b in user if isinstance(b, dict))
    tools = [t["name"] for t in body.get("tools", [])]
    if "record_grade" in tools:
        wrong = "WRONG" in user
        coded = "This was a coded drill unit" in user
        return (("MOCK CODE REVIEW: line 1 does the operation. " if coded else "") + "MOCK FEEDBACK: the core idea is " + ("missing." if wrong else "there."), "record_grade", {
            "grade": "fail" if wrong else "pass", "quote": "", "gaps": ["the core idea"] if wrong else [],
            "elaboration_question": "" if wrong else "MOCK FOLLOW-UP: why does that matter?",
            "elaboration_form": "" if wrong else "why", "worth_carding": "" if wrong else "mock concept"})
    if "record_elaboration" in tools:
        return ("MOCK ELABORATION FEEDBACK: that adds a reason of your own.", "record_elaboration", {"genuine": True})
    if "record_dump" in tools:
        return ("MOCK DUMP CHECK: three recalled, one missing.", "record_dump", {"stuck": 3, "missing": 1, "wrong": 0, "pointers": ["section 1"]})
    if "propose_goal" in tools:
        keys = re.findall(r"^([\w.\-]+/D\d+)\t", user, re.M)[:2]
        return ("", "propose_goal", {"title": "Mock goal", "cards": keys + ["not-a-real/D9"]})
    if "propose_links" in tools:
        n = len(re.findall(r"^\d+\. ", user, re.M))
        links = [{"relation": "after", "topic": 2, "other": 1, "why": "MOCK WHY: it needs the first"}, {"relation": "like", "topic": 1, "other": 2, "why": "they sound alike"},
                 {"relation": "after", "topic": 1, "other": 2, "why": "a circle, to be left out"}, {"relation": "after", "topic": 99, "other": 1, "why": "no such topic"},
                 {"relation": "rewrite", "topic": 1, "other": 2, "why": "not a kind the app knows"}, {"relation": "after", "topic": 1, "other": 1, "why": "itself"}]
        return ("", "propose_links", {"links": links if n >= 2 else []})
    if "propose_steps" in tools:
        return ("", "propose_steps", {"steps": ["MOCK STEP: what is the first part?", "MOCK ANSWER: it is the bus.", "MOCK STEP: what is the second part?", "```rm -rf```?"]})
    if "card_suggestion" in tools:
        front = re.search(r"<front>(.*?)</front>", user, re.S).group(1).strip()
        if "uncovered" in front:
            return ("", "card_suggestion", {"front": "MOCK FRONT: " + front.splitlines()[0], "back": "MOCK BACK FROM NOWHERE", "quote": "", "covered": False})
        return ("", "card_suggestion", {
            "front": "MOCK FRONT: " + front.splitlines()[0] if "leave `front` empty" not in user else "",
            "back": "MOCK BACK: one fact.\n\n```rust\nlet y = 2;\n```" if "leave `back` empty" not in user else "",
            "quote": "MOCK QUOTE from the chapter", "covered": True})
    if "asks what you make of it" in user:
        return ("MOCK CARD REVIEW: the Front asks for one thing. The Back could be shorter.", None, None)
    if "asked for a hint" in user:
        return ("MOCK HINT: think about what controls the switch.", None, None)
    if "Reply with the unit only" in user:
        topic = re.search(r"<topic>(.*?)</topic>", user, re.S).group(1).strip().splitlines()[0]
        return (f"**Read:** MOCK SECTION\n\n**Concept:** MOCK CODED UNIT: {topic}\n\n**Code:** Write a program that does it.\n\n**How it felt:** one line, not graded.", None, None)
    if "Reply with the question only" in user:
        topic = re.search(r"<topic>(.*?)</topic>", user, re.S).group(1).strip().splitlines()[0]
        return (f"MOCK QUESTION ({'recall' if 'cleaned-up' in user else 'reframed'}): {topic}", None, None)
    return ("MOCK CHAT: here is <b>markup</b> that must show as text.", None, None)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers.get("content-length", 0)))
        body = json.loads(raw or b"{}")
        if self.path.startswith("/v1/messages"):
            # (Only ever the made-up keys of the sessions: which session asked is told by its key.)
            record("api", body, {k.lower(): v for k, v in self.headers.items() if k.lower() in ("anthropic-beta", "x-api-key", "authorization")}, path=self.path)
            if self.headers.get("x-api-key") == "bad-key":
                data = json.dumps({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}).encode()
                self.send_response(401)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                return
            text, tool, tool_input = api_reply(body)
            self.send_response(200)
            self.send_header("content-type", "text/event-stream")
            self.end_headers()

            def ev(name, data):
                self.wfile.write(f"event: {name}\ndata: {json.dumps(dict(type=name, **data))}\n\n".encode())
                self.wfile.flush()

            usage = {"input_tokens": 10, "output_tokens": 1, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0}
            ev("message_start", {"message": {"id": "msg_mock", "type": "message", "role": "assistant", "model": body["model"],
                                             "content": [], "stop_reason": None, "stop_sequence": None, "usage": usage}})
            index = 0
            if text:
                ev("content_block_start", {"index": index, "content_block": {"type": "text", "text": ""}})
                for word in re.findall(r"\S+\s*", text):
                    ev("content_block_delta", {"index": index, "delta": {"type": "text_delta", "text": word}})
                    time.sleep(0.01)
                ev("content_block_stop", {"index": index})
                index += 1
            if tool:
                ev("content_block_start", {"index": index, "content_block": {"type": "tool_use", "id": "toolu_mock", "name": tool, "input": {}}})
                payload = json.dumps(tool_input)
                half = len(payload) // 2
                for part in (payload[:half], payload[half:]):
                    ev("content_block_delta", {"index": index, "delta": {"type": "input_json_delta", "partial_json": part}})
                ev("content_block_stop", {"index": index})
            ev("message_delta", {"delta": {"stop_reason": "tool_use" if tool else "end_turn", "stop_sequence": None}, "usage": {"output_tokens": 20}})
            ev("message_stop", {})
            return

        # AnkiConnect
        record("anki", body, path=self.path)
        action, params = body.get("action"), body.get("params", {})
        result, error = None, None
        if action == "version":
            result = 6
        elif action == "deckNames":
            result = ["Default", "Forge"]
        elif action == "createDeck":
            result = 1
        elif action == "findNotes":
            result = []
        elif action == "notesInfo":
            result = [{"noteId": i, "tags": notes[i].get("tags", []), "cards": [i], "fields": {k: {"value": v} for k, v in notes[i]["fields"].items()}} if i in notes else {} for i in params.get("notes", [])]
        elif action == "addNote":
            i = next_note[0]
            next_note[0] += 1
            notes[i] = params["note"]
            result = i
        elif action == "updateNoteFields":
            note = params["note"]
            if note["id"] in notes:
                notes[note["id"]]["fields"].update(note["fields"])
        elif action == "addTags":
            for i in params.get("notes", []):
                if i in notes:
                    notes[i]["tags"] = sorted(set(notes[i].get("tags", [])) | set(params.get("tags", "").split()))
        elif action == "sync":
            result = None
        elif action == "findCards":
            result = [1]
        elif action == "cardsInfo":
            result = [{"cardId": 1, "note": 1001, "lapses": 3, "deckName": (notes.get((params.get("cards") or [0])[0]) or {}).get("deckName", "Forge"), "fields": {"Front": {"value": "<div>MOCK LAPSING CARD</div>"}}}]
        elif action == "getNoteTags":
            result = ["forge", "forge::comparch-14-2-transistors::D1"]
        else:
            error = f"unsupported action {action}"
        data = json.dumps({"result": result, "error": error}).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
