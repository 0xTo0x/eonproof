# A working deposit and withdrawal example

Two small programs that do what [docs/INTEGRATION.md](../../docs/INTEGRATION.md)
describes, to read, run and adapt. They need Python 3, the `eonproof`
program and a node you run yourself; nothing else is installed.

Experimental, open-source software. Use at your own risk, and try it on the
testnet first.

```
eonproof node --network testnet --rpc 127.0.0.1:8645 --explorer 127.0.0.1:8646
```

## Deposits

```
python3 deposits.py --address YOUR_DEPOSIT_ADDRESS --confirmations 60
```

Follows the chain block by block and prints a line of JSON when a payment
to the address is first seen, and another when it is deep enough to credit.
The customer's tag is in `memo`. It remembers where it was in
`deposits.json`, and it handles the chain being reorganised: a deposit whose
block is replaced is reported as `removed`, or as `REVERSED` if it had
already been credited, which with enough confirmations should never happen.

## Withdrawals

```
export EONPROOF_PASSWORD=...
python3 withdraw.py --ref order-881 --wallet hot.json --to ADDRESS --amount 12.5 --memo "withdrawal 881"
```

Run it again with the same `--ref` whenever you are unsure: after a crash,
a timeout, or just to ask. It answers `sent`, `confirmed` or `expired`, and
it never pays the same reference twice. A payment that did not get into a
block before its last valid block is made again, safely, because the first
can no longer be mined.

If the node does not take a payment (it is not running, or it refuses it),
the answer is `unsent`, with the node's reason. The payment is signed and
recorded; running the same command again offers the same payment again.

Just after the node starts, its explorer is still indexing the chain and
cannot yet say whether an old payment was mined. Until it can, a payment
past its last valid block is reported as `unknown` and is not made again.

Before a payment is made again the account is looked at as well. If it has
already used the payment's number and the explorer does not show the
payment, the answer is `stuck` and nothing is sent: a person has to find
which transaction used that number.

For larger balances keep the key off this machine and use `prepare`, `sign`
and `submit` by hand, or a shared account; see the integration guide.

## Tests

`python3 test_deposits.py` stages a reorganisation against a pretend node.
`python3 test_withdraw.py` runs a withdrawal against a pretend node and a
pretend `eonproof`, through a restart that leaves the explorer's index behind.
The withdrawal program needs `eonproof` 0.3.6 or later, which shows a
payment's id before it is sent.
