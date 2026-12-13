#!/usr/bin/env python3
"""Checks deposits.py against a pretend node whose chain is replaced part-way.

  python3 test_deposits.py

A real reorganisation is hard to arrange on purpose, so this one is staged:
blocks 3 to 5 are swapped for other blocks, taking one credited and one
uncredited deposit with them.
"""
import contextlib, io, json, threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import deposits

ME = "ep" + "11" * 36
chain = []


def block(height, prev, name, payments=()):
    txs = [{"id": id, "from": "ep" + "22" * 36, "action": {"type": "transfer", "to": to, "amount": amount, "amount_coins": str(amount / 1e8), "memo": memo, "memo_hex": memo.encode().hex()}} for id, to, amount, memo in payments]
    return {"height": height, "hash": name, "prev_hash": prev, "transactions": txs}


class Node(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/status":
            found = {"height": len(chain) - 1}
        else:
            n = int(self.path.rsplit("/", 1)[1])
            found = chain[n] if n < len(chain) else None
        self.send_response(200 if found else 404)
        self.end_headers()
        self.wfile.write(json.dumps(found or {"error": "no such block"}).encode())

    def log_message(self, *_):
        pass


def events(rpc, state, confirmations=2):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        deposits.step(rpc, ME, confirmations, state)
    return [(e["event"], e["id"]) for e in map(json.loads, out.getvalue().splitlines())]


server = HTTPServer(("127.0.0.1", 0), Node)
threading.Thread(target=server.serve_forever, daemon=True).start()
rpc = f"127.0.0.1:{server.server_port}"

chain[:] = [block(0, None, "g"), block(1, "g", "a1"), block(2, "a1", "a2")]
state = {"address": ME, "blocks": [[0, "g"]], "deposits": {}}
assert events(rpc, state) == []

chain += [block(3, "a2", "a3", [("d1", ME, 500, "tag-1"), ("other", "ep" + "33" * 36, 9, "")]), block(4, "a3", "a4")]
assert events(rpc, state) == [("seen", "d1"), ("credited", "d1")], "a deposit is seen, and credited at two confirmations"
chain += [block(5, "a4", "a5", [("d2", ME, 700, "tag-2")])]
assert events(rpc, state) == [("seen", "d2")], "one confirmation is not enough"
assert events(rpc, state) == [], "nothing is said twice"

# Blocks 3 to 5 are replaced by a longer branch that holds d2 but not d1.
chain[3:] = [block(3, "a2", "b3"), block(4, "b3", "b4", [("d2", ME, 700, "tag-2")]), block(5, "b4", "b5"), block(6, "b5", "b6")]
got = events(rpc, state)
assert got == [("removed", "d2"), ("REVERSED", "d1"), ("seen", "d2"), ("credited", "d2")], got
assert [b[1] for b in state["blocks"]] == ["g", "a1", "a2", "b3", "b4", "b5", "b6"]
assert list(state["deposits"]) == ["d2"]

# A first run starts on the newest block, which is the one most likely to be replaced. It remembers
# the blocks just under it, so it steps back over them and goes on instead of stopping for good.
chain[:] = [block(0, None, "g"), block(1, "g", "a1"), block(2, "a1", "a2"), block(3, "a2", "a3")]
state = deposits.first_state(rpc, ME, 3, 2)
assert state["blocks"] == [[1, "a1"], [2, "a2"], [3, "a3"]] and state["from"] == 3
chain[3:] = [block(3, "a2", "b3", [("early", ME, 5, "")]), block(4, "b3", "b4", [("d3", ME, 900, "tag-3")]), block(5, "b4", "b5")]
got = events(rpc, state)
assert got == [("seen", "d3"), ("credited", "d3")], got
assert [b[1] for b in state["blocks"]] == ["a1", "a2", "b3", "b4", "b5"]
# "early" is in the block that took the place of the one the run started on: before its time, as that block was.
assert list(state["deposits"]) == ["d3"]

# Replaced further back than it remembers, it still stops and asks for a person.
chain[:] = [block(0, None, "g"), block(1, "g", "c1"), block(2, "c1", "c2"), block(3, "c2", "c3"), block(4, "c3", "c4"), block(5, "c4", "c5"), block(6, "c5", "c6")]
try:
    events(rpc, state)
    raise AssertionError("a chain replaced below everything remembered was followed")
except SystemExit as stop:
    assert "needs a person" in str(stop)
print("ok: deposits are followed through a replaced chain")
