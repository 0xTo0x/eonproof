"use client";

import Link from "next/link";
import { useEffect, useState } from "react";

type Opening = { key: string; block_height: number; position: number };
type Entry = { id: string; by: string; fingerprint: string; block_height: number; position: number; timestamp: number; keys: Opening[] };
type Listed = { state: "idle" } | { state: "working" } | { state: "listed"; puzzle: string; entries: Entry[]; more: boolean } | { state: "problem"; text: string };
/** A right entry: the opening that shows it, and whether it was sealed before anyone had opened a right one. */
type Right = { entry: Entry; opened: Opening; before: boolean };
/** An entry sealed on this device. The answer is not kept, only what is needed to open the entry. */
type Mine = { puzzle: string; address: string; key: string; fingerprint: string };
type Stage = { state: "working" } | { state: "waiting" } | { state: "deepening"; block: number; deep: number } | { state: "ready"; block: number } | { state: "opened"; block: number } | { state: "problem"; text: string };

/** Blocks over a sealed entry before it is opened, so that the seal cannot be replaced once its answer shows. */
const DEEP_ENOUGH = 6;
const KEPT = "eonproof-hunt-entries";

/** An answer as it is fingerprinted: lower-case letters and digits, nothing else. */
function plain(answer: string): string {
  return answer.toLowerCase().replace(/[^a-z0-9]/g, "");
}

async function fingerprint(puzzle: string, answer: string, address: string, key: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`eonproof-hunt|${puzzle}|${answer}|${address}|${key}`));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function newKey(): string {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function when(timestamp: number): string {
  return new Date(timestamp * 1000).toISOString().replace("T", " ").slice(0, 19) + " UTC";
}

const later = (a: { block_height: number; position: number }, b: { block_height: number; position: number }) =>
  a.block_height > b.block_height || (a.block_height === b.block_height && a.position > b.position);

const field = "selectable w-full rounded-lg border border-line bg-card px-3 py-2 font-mono text-sm text-ink";
/** Pages of entries read for one puzzle before the page gives up and says there are more. */
const MOST_PAGES = 100;
const isPuzzle = (text: string) => /^[1-9][0-9]{0,2}$/.test(text);
/** The shape of an address: a short prefix, then 72 hex digits. */
const isAddress = (text: string) => /^[a-z]{1,8}[0-9a-f]{72}$/.test(text);

/** Every entry to a puzzle, read a page at a time, or the reason they could not be read. */
async function entriesOf(puzzle: string): Promise<{ entries: Entry[]; more: boolean } | { problem: string }> {
  const entries: Entry[] = [];
  let after: string | null = null;
  let more = true;
  for (let page = 0; more && page < MOST_PAGES; page++) {
    const response: Response = await fetch(`/api/hunt/${puzzle}${after === null ? "" : `?after=${after}`}`, { cache: "no-store" });
    if (!response.ok) return { problem: response.status === 429 ? "Too many requests from here just now. Try again in a minute." : "The explorer could not list the entries just now." };
    const body = (await response.json()) as { entries: Entry[]; more: boolean; next?: string | null };
    entries.push(...body.entries.map((entry) => ({ ...entry, keys: entry.keys ?? [] })));
    after = body.next ?? null;
    more = body.more && after !== null;
  }
  return { entries, more };
}

function Memo({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="rounded-lg border border-line bg-card px-4 py-3">
      <p className="selectable font-mono text-sm break-all">{text}</p>
      <button type="button" className="mt-2 text-sm text-verdigris hover:underline" onClick={() => navigator.clipboard.writeText(text).then(() => setCopied(true))}>
        {copied ? "Copied" : "Copy"}
      </button>
    </div>
  );
}

/** Seals and opens an entry, and lists a puzzle's entries and checks them against an answer. All of it in the browser. */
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
  const [mine, setMine] = useState<Mine[] | null>(null);
  const typed = address.trim();
  const ready = isPuzzle(puzzle) && plain(answer) !== "" && isAddress(typed);

  // What was sealed here before is read once the page is in the browser.
  useEffect(() => {
    let kept: Mine[] = [];
    try {
      const read: unknown = JSON.parse(localStorage.getItem(KEPT) ?? "[]");
      if (Array.isArray(read)) kept = read.filter((e) => e && isPuzzle(e.puzzle) && isAddress(e.address) && /^[0-9a-f]{32}$/.test(e.key) && /^[0-9a-f]{64}$/.test(e.fingerprint));
    } catch {}
    queueMicrotask(() => setMine(kept));
  }, []);

  function keep(all: Mine[]) {
    setMine(all);
    try {
      localStorage.setItem(KEPT, JSON.stringify(all));
    } catch {}
  }

  async function seal(event: React.FormEvent) {
    event.preventDefault();
    const key = newKey();
    keep([{ puzzle, address: typed, key, fingerprint: await fingerprint(puzzle, plain(answer), typed, key) }, ...(mine ?? [])]);
    setAnswer("");
  }

  return (
    <section>
      <h2 className="mb-3 font-display text-xl font-bold">Enter</h2>
      <form onSubmit={seal} className="space-y-3">
        <label className="block text-sm">
          <span className="mb-1 block text-slate">Puzzle number</span>
          <input className={field} inputMode="numeric" value={puzzle} onChange={(e) => setPuzzle(e.target.value.trim())} />
        </label>
        <label className="block text-sm">
          <span className="mb-1 block text-slate">Your answer</span>
          <input className={field} autoComplete="off" value={answer} onChange={(e) => setAnswer(e.target.value)} />
          {answer !== "" && plain(answer) !== answer && <span className="mt-1 block text-slate">Entered as: {plain(answer) || "nothing"}</span>}
        </label>
        <label className="block text-sm">
          <span className="mb-1 block text-slate">The address you will send from</span>
          <input className={field} autoComplete="off" spellCheck={false} value={address} onChange={(e) => setAddress(e.target.value)} />
          {typed !== "" && !isAddress(typed) && <span className="mt-1 block text-amber">That is not a whole address. Copy it from your wallet.</span>}
        </label>
        <button type="submit" disabled={!ready || mine === null} className="rounded-lg bg-ink px-4 py-2 font-semibold text-fog disabled:opacity-40">
          Seal my entry
        </button>
      </form>
      {mine !== null && mine.length > 0 && (
        <div className="mt-6">
          <h3 className="mb-1 font-display text-lg font-bold">Your entries</h3>
          <p className="mb-3 text-sm text-slate">
            Kept in this browser only. An entry takes two payments from the same address: one to seal it, and one to open it once the
            seal is {DEEP_ENOUGH} blocks deep. Until you open it, nobody can tell what you answered. Your answer is not sent anywhere by this page.
          </p>
          <ul className="space-y-4">
            {mine.map((entry) => (
              <Sealed key={entry.key} entry={entry} forget={() => keep(mine.filter((other) => other.key !== entry.key))} />
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}

/** One entry sealed on this device: the memo that seals it, where it stands, and the memo that opens it when it is time. */
function Sealed({ entry, forget }: { entry: Mine; forget: () => void }) {
  const [stage, setStage] = useState<Stage | null>(null);

  async function look() {
    setStage({ state: "working" });
    try {
      const [listed, status] = await Promise.all([entriesOf(entry.puzzle), fetch("/api/status", { cache: "no-store" })]);
      if ("problem" in listed) return setStage({ state: "problem", text: listed.problem });
      if (!status.ok) return setStage({ state: "problem", text: "The explorer could not say where the chain is just now." });
      const height = ((await status.json()) as { height: number }).height;
      const found = listed.entries.find((e) => e.fingerprint === entry.fingerprint && e.by === entry.address);
      if (!found) return setStage({ state: "waiting" });
      if (found.keys.some((opening) => opening.key === entry.key)) return setStage({ state: "opened", block: found.block_height });
      const deep = height - found.block_height + 1;
      setStage(deep >= DEEP_ENOUGH ? { state: "ready", block: found.block_height } : { state: "deepening", block: found.block_height, deep });
    } catch {
      setStage({ state: "problem", text: "The explorer could not be reached." });
    }
  }

  return (
    <li className="rounded-lg border border-line px-4 py-3">
      <p className="text-sm">
        <strong>Puzzle {entry.puzzle}</strong> <span className="font-mono text-xs break-all text-slate">from {entry.address}</span>
      </p>
      {stage?.state !== "ready" && stage?.state !== "opened" && (
        <div className="mt-3">
          <p className="mb-2 text-sm text-slate">1. Seal it: in your wallet, send the smallest amount to your own address with this as the memo.</p>
          <Memo text={`hunt:${entry.puzzle}:${entry.fingerprint}`} />
        </div>
      )}
      {stage?.state === "ready" && (
        <div className="mt-3">
          <p className="mb-2 text-sm text-slate">
            2. Open it: your seal is in block {stage.block.toLocaleString("en-US")} and deep enough. Send the smallest amount to your own address again, from the same address, with this as the memo.
          </p>
          <Memo text={`hunt-key:${entry.puzzle}:${entry.key}`} />
        </div>
      )}
      <p className="mt-3 text-sm">
        {stage === null && <span className="text-slate">Sent the seal? See where it stands.</span>}
        {stage?.state === "working" && <span className="text-slate">Looking…</span>}
        {stage?.state === "waiting" && <span>The seal is not in a block yet. Send it if you have not, and look again in a few minutes.</span>}
        {stage?.state === "deepening" && (
          <span>
            Sealed in block {stage.block.toLocaleString("en-US")}, {stage.deep} of {DEEP_ENOUGH} blocks deep. Do not open it yet.
          </span>
        )}
        {stage?.state === "ready" && <span className="text-slate">Sent it? Look again once it is in a block.</span>}
        {stage?.state === "opened" && <span>Opened. Your entry stands in block {stage.block.toLocaleString("en-US")}, and anyone can now check it.</span>}
        {stage?.state === "problem" && <span className="text-amber">{stage.text}</span>}
      </p>
      <p className="mt-2 flex gap-4 text-sm">
        <button type="button" className="text-verdigris hover:underline" onClick={look}>
          {stage === null ? "See where it stands" : "Look again"}
        </button>
        {(stage?.state === "opened" || stage?.state === "waiting") && (
          <button type="button" className="text-slate hover:underline" onClick={forget}>
            {stage.state === "opened" ? "Remove from this list" : "Discard, I never sent it"}
          </button>
        )}
      </p>
      {stage?.state !== "opened" && (
        <p className="mt-2 text-xs text-slate">
          The key that opens it, if you want your own copy: <span className="selectable font-mono break-all">{entry.key}</span>. Without it the entry can never be opened.
        </p>
      )}
    </li>
  );
}

function Check() {
  const [puzzle, setPuzzle] = useState("1");
  const [listed, setListed] = useState<Listed>({ state: "idle" });
  const [answer, setAnswer] = useState("");
  const [right, setRight] = useState<Right[] | null>(null);

  async function list(event: React.FormEvent) {
    event.preventDefault();
    setRight(null);
    setListed({ state: "working" });
    try {
      const read = await entriesOf(puzzle);
      setListed("problem" in read ? { state: "problem", text: read.problem } : { state: "listed", puzzle, ...read });
    } catch {
      setListed({ state: "problem", text: "The explorer could not be reached." });
    }
  }

  async function check(event: React.FormEvent) {
    event.preventDefault();
    if (listed.state !== "listed") return;
    const seen = new Set<string>();
    const found: { entry: Entry; opened: Opening }[] = [];
    // Oldest seal first, so the first right entry of each address is the one kept.
    for (const entry of listed.entries) {
      if (seen.has(entry.by)) continue;
      for (const opened of entry.keys) {
        if ((await fingerprint(listed.puzzle, plain(answer), entry.by, opened.key)) === entry.fingerprint) {
          seen.add(entry.by);
          found.push({ entry, opened });
          break;
        }
      }
    }
    // Once one right entry is opened its answer can be worked out, so a seal made after that shows less.
    const first = found.map((f) => f.opened).reduce<Opening | null>((a, b) => (a === null || later(a, b) ? b : a), null);
    setRight(found.map((f) => ({ ...f, before: first !== null && !later(f.entry, first) })));
  }

  const sealed = listed.state === "listed" ? listed.entries.filter((entry) => entry.keys.length === 0).length : 0;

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
          <p className="mt-1 text-sm text-slate">
            {sealed === listed.entries.length
              ? "All still sealed. Nobody can tell what a sealed entry answers until the address that made it opens it."
              : `${sealed.toLocaleString("en-US")} still sealed. An opened entry can be checked against an answer; a sealed one cannot, by anyone.`}
          </p>
          {listed.entries.length > 0 && (
            <form onSubmit={check} className="mt-4 flex items-end gap-3">
              <label className="block flex-1 text-sm">
                <span className="mb-1 block text-slate">The answer</span>
                <input className={field} autoComplete="off" value={answer} onChange={(e) => (setAnswer(e.target.value), setRight(null))} />
              </label>
              <button type="submit" disabled={plain(answer) === ""} className="rounded-lg bg-ink px-4 py-2 font-semibold text-fog disabled:opacity-40">
                Check
              </button>
            </form>
          )}
          {right && right.length === 0 && <p className="mt-4">No opened entry matches that answer.</p>}
          {right && right.length > 0 && (
            <ol className="mt-4 divide-y divide-line rounded-lg border border-line bg-card">
              {right.map(({ entry, before }, place) => (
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
                    {!before && <span className="mt-1 block text-sm text-amber">Sealed after the first right entry was opened, when the answer could already be worked out.</span>}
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
