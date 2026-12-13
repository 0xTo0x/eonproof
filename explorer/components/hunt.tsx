"use client";

import Link from "next/link";
import { useState } from "react";

type Entry = { id: string; by: string; fingerprint: string; block_height: number; position: number; timestamp: number };
type Listed = { state: "idle" } | { state: "working" } | { state: "listed"; puzzle: string; entries: Entry[]; more: boolean } | { state: "problem"; text: string };

/**
 * An answer as it is fingerprinted: its letters a to z in lower case and its digits, nothing else.
 * The node writes an answer the same way (`plain` in crates/node/src/hunt.rs). Other letters are
 * taken out before the rest is lower-cased, so that none of them is turned into one of a to z.
 */
function plain(answer: string): string {
  return answer.replace(/[^A-Za-z0-9]/g, "").toLowerCase();
}

/** What every address looks like: a network's prefix, 64 hex digits, and 8 more that check them. */
const ADDRESS = /^[a-z]{1,8}[0-9a-f]{72}$/;

/**
 * Whether the node takes this for an address of its network. The last digits of an address check the
 * rest, and only the node works them out, so it is asked. Null when it could not be asked.
 */
async function isAddress(address: string): Promise<boolean | null> {
  try {
    const response = await fetch(`/api/light/names/${address}`, { cache: "no-store" });
    return response.ok ? true : response.status === 400 ? false : null;
  } catch {
    return null;
  }
}

async function fingerprint(puzzle: string, answer: string, address: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`eonproof-hunt|${puzzle}|${answer}|${address}`));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function when(timestamp: number): string {
  return new Date(timestamp * 1000).toISOString().replace("T", " ").slice(0, 19) + " UTC";
}

const field = "selectable w-full rounded-lg border border-line bg-card px-3 py-2 font-mono text-sm text-ink";
/** Pages of entries read for one puzzle before the page gives up and says there are more. */
const MOST_PAGES = 100;
const isPuzzle = (text: string) => /^[1-9][0-9]{0,2}$/.test(text);

/** Makes the memo for an entry, and lists a puzzle's entries and checks them against an answer. All of it in the browser. */
export function Hunt() {
  return (
    <div className="grid max-w-5xl gap-10 lg:grid-cols-2">
      <Enter />
      <Check />
    </div>
  );
}

function Enter() {
  const [puzzle, setPuzzle] = useState("1");
  const [answer, setAnswer] = useState("");
  const [address, setAddress] = useState("");
  const [memo, setMemo] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [unchecked, setUnchecked] = useState(false);
  const ready = isPuzzle(puzzle) && plain(answer) !== "" && address.trim() !== "";

  async function make(event: React.FormEvent) {
    event.preventDefault();
    setCopied(false);
    setMemo(null);
    setUnchecked(false);
    // An entry fingerprinted with an address that is not the sender's can never be shown to be right,
    // so a mistyped one is refused here, before anything is paid for.
    const from = address.trim();
    if (!ADDRESS.test(from)) return setProblem("That is not an address. An address is a short prefix followed by 72 digits and letters a to f, all lower case.");
    const known = await isAddress(from);
    if (known === false) return setProblem("That address is mistyped, or belongs to another network. Copy it from your wallet again.");
    setProblem(null);
    setUnchecked(known === null);
    setMemo(`hunt:${puzzle}:${await fingerprint(puzzle, plain(answer), from)}`);
  }

  return (
    <section>
      <h2 className="mb-3 font-display text-xl font-bold">Enter</h2>
      <form onSubmit={make} className="space-y-3">
        <label className="block text-sm">
          <span className="mb-1 block text-slate">Puzzle number</span>
          <input className={field} inputMode="numeric" value={puzzle} onChange={(e) => (setPuzzle(e.target.value.trim()), setMemo(null))} />
        </label>
        <label className="block text-sm">
          <span className="mb-1 block text-slate">Your answer</span>
          <input className={field} autoComplete="off" value={answer} onChange={(e) => (setAnswer(e.target.value), setMemo(null))} />
          {answer !== "" && plain(answer) !== answer && <span className="mt-1 block text-slate">Entered as: {plain(answer) || "nothing"}</span>}
        </label>
        <label className="block text-sm">
          <span className="mb-1 block text-slate">The address you will send from</span>
          <input className={field} autoComplete="off" spellCheck={false} value={address} onChange={(e) => (setAddress(e.target.value), setMemo(null), setProblem(null))} />
        </label>
        {problem && <p className="text-sm text-amber">{problem}</p>}
        <button type="submit" disabled={!ready} className="rounded-lg bg-ink px-4 py-2 font-semibold text-fog disabled:opacity-40">
          Make the memo
        </button>
      </form>
      {memo && (
        <div className="mt-4 rounded-lg border border-line bg-card px-4 py-3">
          <p className="selectable font-mono text-sm break-all">{memo}</p>
          <button type="button" className="mt-2 text-sm text-verdigris hover:underline" onClick={() => navigator.clipboard.writeText(memo).then(() => setCopied(true))}>
            {copied ? "Copied" : "Copy"}
          </button>
          {unchecked && (
            <p className="mt-3 text-sm text-amber">
              The address could not be checked just now. Compare it with the one in your wallet before you send: an entry made with a
              wrong address cannot be put right.
            </p>
          )}
          <p className="mt-3 text-sm text-slate">
            In your wallet, send the smallest amount to your own address with this as the memo. It must come from the address above:
            the same memo from any other address is not an entry. Your answer is not sent anywhere by this page.
          </p>
        </div>
      )}
    </section>
  );
}

function Check() {
  const [puzzle, setPuzzle] = useState("1");
  const [listed, setListed] = useState<Listed>({ state: "idle" });
  const [answer, setAnswer] = useState("");
  const [right, setRight] = useState<Entry[] | null>(null);

  async function list(event: React.FormEvent) {
    event.preventDefault();
    setRight(null);
    setListed({ state: "working" });
    try {
      // The list comes a page at a time. Every page is read, so that entries made late are checked like
      // the first ones; a puzzle with more entries than this many pages hold says so.
      const entries: Entry[] = [];
      let after: string | null = null;
      let more = true;
      for (let page = 0; more && page < MOST_PAGES; page++) {
        const response: Response = await fetch(`/api/hunt/${puzzle}${after === null ? "" : `?after=${after}`}`, { cache: "no-store" });
        if (!response.ok) return setListed({ state: "problem", text: response.status === 429 ? "Too many requests from here just now. Try again in a minute." : "The explorer could not list the entries just now." });
        const body = (await response.json()) as { entries: Entry[]; more: boolean; next?: string | null };
        entries.push(...body.entries);
        after = body.next ?? null;
        more = body.more && after !== null;
      }
      setListed({ state: "listed", puzzle, entries, more });
    } catch {
      setListed({ state: "problem", text: "The explorer could not be reached." });
    }
  }

  async function check(event: React.FormEvent) {
    event.preventDefault();
    if (listed.state !== "listed") return;
    const seen = new Set<string>();
    const found: Entry[] = [];
    // Oldest first, so the first right entry of each address is the one kept.
    for (const entry of listed.entries) {
      if (seen.has(entry.by)) continue;
      if ((await fingerprint(listed.puzzle, plain(answer), entry.by)) === entry.fingerprint) {
        seen.add(entry.by);
        found.push(entry);
      }
    }
    setRight(found);
  }

  return (
    <section>
      <h2 className="mb-3 font-display text-xl font-bold">Check a puzzle</h2>
      <form onSubmit={list} className="flex items-end gap-3">
        <label className="block flex-1 text-sm">
          <span className="mb-1 block text-slate">Puzzle number</span>
          <input className={field} inputMode="numeric" value={puzzle} onChange={(e) => setPuzzle(e.target.value.trim())} />
        </label>
        <button type="submit" disabled={!isPuzzle(puzzle)} className="rounded-lg border border-line px-4 py-2 font-semibold disabled:opacity-40">
          List entries
        </button>
      </form>
      {listed.state === "problem" && <p className="mt-4 text-amber">{listed.text}</p>}
      {listed.state === "listed" && (
        <div className="mt-4">
          <p>
            <strong>{listed.entries.length.toLocaleString("en-US")}</strong> {listed.entries.length === 1 ? "entry" : "entries"} to puzzle {listed.puzzle}
            {listed.more && ", and more after these"}
            {listed.entries.length > 0 && (
              <span className="text-slate">
                {" "}
                · the first in block{" "}
                <Link className="text-verdigris hover:underline" href={`/block/${listed.entries[0].block_height}`}>
                  {listed.entries[0].block_height.toLocaleString("en-US")}
                </Link>
              </span>
            )}
          </p>
          <p className="mt-1 text-sm text-slate">Until the answer is published, nobody can tell which of them are right.</p>
          {listed.entries.length > 0 && (
            <form onSubmit={check} className="mt-4 flex items-end gap-3">
              <label className="block flex-1 text-sm">
                <span className="mb-1 block text-slate">The published answer</span>
                <input className={field} autoComplete="off" value={answer} onChange={(e) => (setAnswer(e.target.value), setRight(null))} />
              </label>
              <button type="submit" disabled={plain(answer) === ""} className="rounded-lg bg-ink px-4 py-2 font-semibold text-fog disabled:opacity-40">
                Check
              </button>
            </form>
          )}
          {right && right.length === 0 && <p className="mt-4">No entry matches that answer.</p>}
          {right && right.length > 0 && (
            <ol className="mt-4 divide-y divide-line rounded-lg border border-line bg-card">
              {right.map((entry, place) => (
                <li key={entry.id} className="grid grid-cols-[2.5rem_1fr] gap-x-3 px-4 py-3">
                  <span className="font-display text-lg font-bold tabular-nums">{place + 1}</span>
                  <span className="min-w-0">
                    <Link className="block font-mono text-xs break-all text-verdigris hover:underline" href={`/address/${entry.by}`}>
                      {entry.by}
                    </Link>
                    <span className="mt-1 block text-sm text-slate">
                      Block{" "}
                      <Link className="hover:underline" href={`/block/${entry.block_height}`}>
                        {entry.block_height.toLocaleString("en-US")}
                      </Link>
                      {" · "}
                      {when(entry.timestamp)}
                      {" · "}
                      <Link className="hover:underline" href={`/tx/${entry.id}`}>
                        the entry
                      </Link>
                    </span>
                  </span>
                </li>
              ))}
            </ol>
          )}
        </div>
      )}
    </section>
  );
}
