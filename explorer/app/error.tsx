"use client";

import { useEffect, useState } from "react";

/** How long after its start time a network is still taken to be starting: the first block needs a moment. */
const STARTING_FOR = 15 * 60;

/** What /api/starts answered, kept between tries: each try draws this page anew, and would otherwise ask
 * again and show nothing meanwhile. Undefined until it has answered. */
let known: number | null | undefined;

export default function ErrorPage({ retry }: { error: Error; retry: () => void }) {
  // When the network starts, if this explorer was told (see api/starts), and the time now.
  const [starts, setStarts] = useState<number | null>(known ?? null);
  const [now, setNow] = useState(() => (known === undefined ? 0 : Math.floor(Date.now() / 1000)));
  // Nothing is drawn until the answer is here, so that no fault is reported for a moment first.
  const [asked, setAsked] = useState(known !== undefined);
  useEffect(() => {
    let gone = false;
    fetch("/api/starts")
      .then((answer) => answer.json())
      .then((told: { starts: number | null }) => {
        known = told.starts;
        if (gone) return;
        setStarts(told.starts);
        setNow(Math.floor(Date.now() / 1000));
        setAsked(true);
      })
      .catch(() => {
        if (!gone) setAsked(true);
      });
    const timer = setInterval(() => setNow(Math.floor(Date.now() / 1000)), 1000);
    return () => {
      gone = true;
      clearInterval(timer);
    };
  }, []);
  // Once the start time has come, look again every few seconds until the node answers.
  const starting = starts !== null && now >= starts && now < starts + STARTING_FOR;
  useEffect(() => {
    if (!starting) return;
    // `retry` fetches the page again from the node; clearing the fault alone would draw the failed answer again.
    const timer = setInterval(retry, 5000);
    return () => clearInterval(timer);
  }, [starting, retry]);

  if (!asked) return null;
  if (starts !== null && now > 0 && now < starts) {
    const left = starts - now;
    const [days, hours, minutes, seconds] = [Math.floor(left / 86400), Math.floor(left / 3600) % 24, Math.floor(left / 60) % 60, left % 60];
    const when = new Date(starts * 1000);
    return (
      <div className="mx-auto max-w-xl py-16 text-center">
        <h1 className="font-display text-3xl font-bold tracking-tight">The network has not started</h1>
        <p className="mt-3 text-slate">
          Its first block can be made from{" "}
          {when.toLocaleString("en-GB", { day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", timeZone: "UTC" })} UTC.
          Until then there are no blocks to show.
        </p>
        <p className="mt-6 font-mono text-2xl tabular-nums">
          {days > 0 ? `${days}d ` : ""}
          {String(hours).padStart(2, "0")}:{String(minutes).padStart(2, "0")}:{String(seconds).padStart(2, "0")}
        </p>
      </div>
    );
  }
  if (starting) {
    return (
      <div className="mx-auto max-w-xl py-16 text-center">
        <h1 className="font-display text-3xl font-bold tracking-tight">The network is starting</h1>
        <p className="mt-3 text-slate">The first block is being made. This page shows it as soon as it is here.</p>
      </div>
    );
  }
  return (
    <div className="mx-auto max-w-xl py-16 text-center">
      <h1 className="font-display text-3xl font-bold tracking-tight">The node did not answer</h1>
      <p className="mt-3 text-slate">
        The explorer reads from a node, and that node is not reachable right now. Nothing is wrong with the chain
        itself.
      </p>
      <button onClick={retry} className="mt-6 rounded-md bg-ink px-4 py-2 text-sm font-semibold text-fog">
        Try again
      </button>
    </div>
  );
}
