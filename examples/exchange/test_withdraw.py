#!/usr/bin/env python3
"""Checks withdraw.py against a pretend node and a pretend `eonproof`.

  python3 test_withdraw.py

The case that matters: a payment is mined, the chain passes its last valid
block, and the node restarts. The explorer then indexes the chain again from
the first block, and until it is done it does not know the payment. Asked
about it in that time, withdraw.py must not make the payment a second time.
"""
import contextlib, io, json, os, stat, sys, tempfile, threading
from http.server import BaseHTTPRequestHandler, HTTPServer

ME = "ep" + "11" * 36
TO = "ep" + "22" * 36
node = {"height": 10, "indexed_blocks": 11, "nonce": 7, "txs": {}}


class Node(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path in ("/status", "/api/status"):
            found = {"height": node["height"], "indexed_blocks": node["indexed_blocks"], "expiry_height": 1, "address_prefix": "ep"}
        elif self.path.startswith("/account/"):
            found = {"nonce": node["nonce"], "next_nonce": node["nonce"], "key_known": True}
        else:
            found = node["txs"].get(self.path.rsplit("/", 1)[1])
        self.send_response(200 if found else 404)
        self.end_headers()
        self.wfile.write(json.dumps(found or {"error": "not found"}).encode())

    def log_message(self, *_):
        pass


work = tempfile.mkdtemp()
calls = os.path.join(work, "calls")
refuse = os.path.join(work, "refuse")  # while this file exists, the pretend program's `submit` fails
# A stand-in for the `eonproof` program: it notes what it was asked and answers as the real one does.
program = os.path.join(work, "eonproof")
with open(program, "w") as f:
    f.write(f"""#!{sys.executable}
import sys
args = sys.argv[1:]
made = sum(1 for line in open({calls!r}) if line.startswith("prepare")) if __import__("os").path.exists({calls!r}) else 0
open({calls!r}, "a").write(" ".join(args) + "\\n")
if args[0] == "address":
    print({ME!r})
elif args[0] == "submit" and __import__("os").path.exists({refuse!r}):
    print("error: the node refused it")
    sys.exit(1)
elif args[0] == "prepare":
    open(args[args.index("--out") + 1], "w").write("tx")
    print("id            " + "%064x" % (made + 1))
    print("number        7")
    print("valid until  block 100")
""")
os.chmod(program, os.stat(program).st_mode | stat.S_IXUSR)
os.environ["EONPROOF"] = program

import withdraw

server = HTTPServer(("127.0.0.1", 0), Node)
threading.Thread(target=server.serve_forever, daemon=True).start()
rpc = f"127.0.0.1:{server.server_port}"


def ask():
    out = io.StringIO()
    sys.argv = ["withdraw.py", "--ref", "order-1", "--to", TO, "--amount", "12.5", "--wallet", "hot.json",
                "--dir", os.path.join(work, "withdrawals"), "--rpc", rpc, "--explorer", f"http://{rpc}"]
    with contextlib.redirect_stdout(out):
        withdraw.main()
    return [json.loads(line)["state"] for line in out.getvalue().splitlines()]


def prepared():
    return sum(1 for line in open(calls) if line.startswith("prepare"))


first = "%064x" % 1
# The node does not take the payment. It is made and recorded, and it is not called sent.
open(refuse, "w").close()
assert ask() == ["unsent"] and prepared() == 1, "a payment the node did not take is not reported as sent"
assert ask() == ["unsent"] and prepared() == 1, "asked again, the same payment is offered again, and still not called sent"
os.remove(refuse)
assert ask() == ["sent"] and prepared() == 1, "once the node takes it, it is sent, and it was made only once"
node["txs"][first] = {"pending": True}
assert ask() == ["sent"] and prepared() == 1, "asked again while it waits, it is not made again"

# It is mined in block 50, and the chain goes on past block 100, its last valid block.
node.update(height=150, indexed_blocks=151)
node["txs"][first] = {"pending": False, "confirmations": 101, "block_height": 50}
assert ask() == ["confirmed"] and prepared() == 1

# The node restarts. The explorer has indexed 40 blocks so far, not yet the one that holds the payment.
node["indexed_blocks"] = 40
del node["txs"][first]
assert ask() == ["unknown"], "an explorer that is still indexing cannot say a payment was not mined"
assert prepared() == 1, "and the payment is not made a second time"

# The index catches up and finds it.
node["indexed_blocks"] = 151
node["txs"][first] = {"pending": False, "confirmations": 101, "block_height": 50}
assert ask() == ["confirmed"] and prepared() == 1

# A payment that the whole index does not hold, past its last block, is made again, once.
del node["txs"][first]
assert ask() == ["expired", "sent"] and prepared() == 2, "a payment that truly expired is made again"
node["txs"]["%064x" % 2] = {"pending": True}
assert ask() == ["sent"] and prepared() == 2

# The second payment passes its last block too, and the explorer does not show it. But the account
# has used its number, 7: this payment or another was mined with it. It is not made a third time.
del node["txs"]["%064x" % 2]
node["nonce"] = 8
assert ask() == ["stuck"] and prepared() == 2, "a payment whose number is used is never made again"
# With the number still unused, the same payment would have been made again.
node["nonce"] = 7
assert ask() == ["expired", "sent"] and prepared() == 3

server.shutdown()
print("ok")
