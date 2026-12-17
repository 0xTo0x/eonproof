# Eonproof explorer

The public block explorer for an Eonproof network: recent blocks and their
arrival rhythm, blocks, transactions, addresses and search.

It is a Next.js application (TypeScript, Tailwind CSS) that renders on the
server. It reads from the read-only explorer API of an Eonproof node and holds
no keys and no state of its own. Browsers never contact the node directly.

## Run it

```sh
# A node with the explorer API on (from the repository root):
eonproof node --chain chain.json --data node1 --explorer 127.0.0.1:8646

# The explorer:
npm install
EXPLORER_API_URL=http://127.0.0.1:8646 npm run dev     # development, http://localhost:3000
npm run build && EXPLORER_API_URL=http://127.0.0.1:8646 npm start   # production
```

`EXPLORER_API_URL` defaults to `http://127.0.0.1:8646`.

For a network that has not started, set `EXPLORER_STARTS` to its start time in seconds since 1970. While the
node has no chain to answer from, the pages then say when the network starts, count down to it, and show the
first block by themselves once it is here.

## Deploying a public explorer

- Run it against a node that holds no funds and mines to no wallet you care
  about. The explorer API cannot move coins, but a public service attracts
  attention and load.
- Keep the node's API private to this application (same host or a private
  network). Only this application needs to be reachable from the internet.
- Serve it over HTTPS and put rate limiting in front of it. Each page costs
  the node a handful of block reads.
- The proxy in front must write `X-Forwarded-For` itself, and this application
  must not be reachable except through it. The application's own limits, and
  the faucet's rule of one payment per visitor, take the last address in that
  header to be the visitor. A proxy that adds the address it saw to the end
  (nginx: `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`;
  Caddy does it by default) or replaces the header with it is right. nginx
  without that line passes on whatever the visitor sent, and then each
  request can name a different visitor and no limit applies. With a second
  proxy in front of the first (a CDN, say), the last address is the CDN's and
  all its visitors count as one: have the inner proxy put the visitor's real
  address last instead.
- The API URL is read on the server at request time and is never sent to
  browsers.

## Layout

```
app/                  pages: overview, block, tx, address, search
components/           shared interface pieces and the block arrival chart
lib/api.ts            typed client for the node's explorer API (server only)
lib/format.ts         number, time and signature-scheme formatting
```

Amounts arrive from the API as decimal strings and are never converted to
JavaScript numbers, which cannot hold large coin amounts exactly.
