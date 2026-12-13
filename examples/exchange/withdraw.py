#!/usr/bin/env python3
"""Sends a withdrawal once, however many times it is asked to.

  withdraw.py --ref ID --to ADDRESS --amount COINS [--memo TEXT]
              --wallet hot.json [--dir withdrawals] [--valid-for 720]
              [--rpc 127.0.0.1:8645] [--explorer http://127.0.0.1:8646]

ID is your own name for the withdrawal (an order number). Run it again with
the same ID at any time, after a crash or a timeout included: it reports
where the payment stands and never pays twice.

  sent       it is waiting for a block
  unsent     it is signed and recorded, but the node did not take it; ask again
  confirmed  it is in a block; the line says how deep
  expired    it can never go through any more; a new one was made in its place
  unknown    the node is still reading its chain and cannot say yet; ask again
  stuck      its number was used and the explorer does not show it; needs a person

That last case is what `valid_until` is for: a payment names the last block
it may be in (--valid-for blocks from now, 720 is about a day), and once the
chain is past it, making the payment again is safe.

The wallet's password is read from EONPROOF_PASSWORD. Needs Python 3, the
`eonproof` program (EONPROOF=path if it is not on the PATH) and a node with
--rpc and --explorer.
"""
import argparse, json, os, re, subprocess, sys, time, urllib.error, urllib.request

EONPROOF = os.environ.get("EONPROOF", "eonproof")


def get(base, path):
    try:
        with urllib.request.urlopen(f"{base}{path}", timeout=15) as reply:
            return json.load(reply)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise


def run(*args):
    done = subprocess.run([EONPROOF, *args], capture_output=True, text=True)
    return done.returncode == 0, (done.stdout + done.stderr).strip()


def last_line(out):
    return out.splitlines()[-1] if out else "it gave no reason"


def field(text, name):
    found = re.search(rf"^{name}\s+([0-9A-Za-z]+)", text, re.M)
    return found.group(1) if found else None


def sender_of(wallet, rpc):
    """The wallet's address as this network writes it, and the node's status."""
    lines = [l.strip() for l in run("address", "--wallet", wallet)[1].splitlines()]
    sender = next((l for l in lines if re.fullmatch(r"t?ep[0-9a-f]{72}", l)), None)
    if not sender:
        sys.exit("could not read the wallet's address")
    status = get(f"http://{rpc}", "/status")
    if status.get("address_prefix") == "tep" and sender.startswith("ep"):
        sender = "t" + sender
    return sender, status


def save(path, record):
    with open(path + ".new", "w") as f:
        json.dump(record, f, indent=2)
        f.flush()
        os.fsync(f.fileno())
    os.replace(path + ".new", path)


def report(state, record, more=""):
    print(json.dumps({"ref": record["ref"], "state": state, "id": record["id"], "detail": more}))


def main():
    p = argparse.ArgumentParser(description="Send an Eonproof withdrawal exactly once.")
    p.add_argument("--ref", required=True)
    p.add_argument("--to", required=True)
    p.add_argument("--amount", required=True)
    p.add_argument("--memo", default="")
    p.add_argument("--wallet", required=True)
    p.add_argument("--dir", default="withdrawals")
    p.add_argument("--valid-for", type=int, default=720)
    p.add_argument("--rpc", default="127.0.0.1:8645")
    p.add_argument("--explorer", default="http://127.0.0.1:8646")
    p.add_argument("--stop-before-sending", action="store_true", help="for testing recovery: sign, record, and stop as a crash would")
    a = p.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,64}", a.ref):
        sys.exit("--ref: letters, digits, dot, dash and underscore only")
    os.makedirs(a.dir, exist_ok=True)
    record_path, tx_path = os.path.join(a.dir, a.ref + ".json"), os.path.join(a.dir, a.ref + ".tx")
    explorer = a.explorer.rstrip("/")

    if os.path.exists(record_path):
        with open(record_path) as f:
            record = json.load(f)
        if (record["to"], record["amount"], record["memo"]) != (a.to, a.amount, a.memo):
            sys.exit(f"{a.ref} was already used for a different payment; it is not sent again")
        # The height is read before the transaction is looked for: a block that
        # arrives between the two must not make a payment it holds look lost.
        status = get(explorer, "/api/status")
        height = status["height"]
        seen = get(explorer, f"/api/tx/{record['id']}")
        if seen and not seen.get("pending"):
            return report("confirmed", record, f"{seen['confirmations']} confirmations, block {seen['block_height']}")
        indexed = status.get("indexed_blocks", 0)
        if not seen and record["valid_until"] is not None and height > record["valid_until"] and indexed <= height:
            # The explorer finds a confirmed transaction through an index it builds in the
            # background, from the first block again each time the node starts. Until that
            # index holds every block, "not found" does not mean "not mined", and making
            # the payment again could pay it twice.
            return report("unknown", record, f"the explorer has indexed {indexed} of {height + 1} blocks and cannot yet say whether this was mined; run this again")
        if not seen and record["valid_until"] is not None and height > record["valid_until"]:
            # A second look, as the integration guide asks, before anything is paid again. The
            # account's count of confirmed transactions says whether this payment's number has
            # been used. If it has, and the explorer does not show this payment, then either
            # another payment took the number or the explorer is wrong. This program cannot
            # tell which, and only one of the two makes paying again safe.
            account = get(f"http://{a.rpc}", f"/account/{record.get('from') or sender_of(a.wallet, a.rpc)[0]}")
            if account and int(account["nonce"]) > record["nonce"]:
                return report("stuck", record, f"the account has already used number {record['nonce']}, and the explorer does not show this payment; it is not made again. Find which transaction used that number before doing anything")
            # Past its last block and in none: it can never be mined. Keep the old record and make a new payment.
            stamp = int(time.time())
            os.replace(record_path, os.path.join(a.dir, f"{a.ref}.expired-{stamp}.json"))
            os.replace(tx_path, os.path.join(a.dir, f"{a.ref}.expired-{stamp}.tx"))
            print(json.dumps({"ref": a.ref, "state": "expired", "id": record["id"], "detail": f"valid until block {record['valid_until']}, chain at {height}; making it again"}))
        else:
            # Waiting, or never reached the node. Sending the same signed transaction again is harmless.
            ok, out = run("submit", "--file", tx_path, "--rpc", a.rpc)
            if ok or seen:
                return report("sent", record, "waiting for a block")
            return report("unsent", record, f"the node did not take it: {last_line(out)}; run this again")

    sender, status = sender_of(a.wallet, a.rpc)
    args = ["prepare", "--from", sender, "--to", a.to, "--amount", a.amount, "--out", tx_path, "--rpc", a.rpc]
    if a.memo:
        args += ["--memo", a.memo]
    if status.get("expiry_height") is not None and status["height"] + 1 >= status["expiry_height"]:
        args += ["--valid-for", str(a.valid_for)]
    account = get(f"http://{a.rpc}", f"/account/{sender}")
    if not account or not account.get("key_known"):
        args += ["--signer", a.wallet]  # the account's first payment carries its key
    if os.path.exists(tx_path):
        os.remove(tx_path)
    ok, out = run(*args)
    if not ok:
        sys.exit(f"could not prepare the payment: {out.splitlines()[-1]}")
    last = field(out, "valid until  block")
    record = {"ref": a.ref, "from": sender, "to": a.to, "amount": a.amount, "memo": a.memo, "id": field(out, "id"),
              "nonce": int(field(out, "number")), "valid_until": int(last) if last else None, "made": int(time.time())}
    if not record["id"]:
        sys.exit("this eonproof program is too old to say a payment's id before sending it")
    ok, out = run("sign", "--wallet", a.wallet, "--file", tx_path)
    if not ok:
        os.remove(tx_path)
        sys.exit(f"could not sign: {out.splitlines()[-1]}")
    # The record is written before anything is sent, so a crash from here on is found by the next run.
    save(record_path, record)
    if a.stop_before_sending:
        return report("signed", record, "stopped before sending, as asked")
    ok, out = run("submit", "--file", tx_path, "--rpc", a.rpc)
    if ok:
        return report("sent", record, "waiting for a block")
    report("unsent", record, f"the node did not take it: {last_line(out)}; run this again")


if __name__ == "__main__":
    main()
