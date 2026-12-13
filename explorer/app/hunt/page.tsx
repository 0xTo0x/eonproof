import type { Metadata } from "next";
import { PageTitle } from "@/components/ui";
import { Hunt } from "@/components/hunt";

export const metadata: Metadata = { title: "Puzzle hunt" };

export default function HuntPage() {
  return (
    <>
      <PageTitle kind="Puzzle hunt">Enter a puzzle, or check who solved one</PageTitle>
      <p className="mb-8 max-w-2xl text-slate">
        An entry is a payment from your wallet to itself. Its memo is a fingerprint of your answer joined to your own address, so it
        shows nothing of the answer and is no use to anyone who copies it. When a puzzle closes and its answer is published,
        anyone can check every entry here and see which right one was in the earliest block. There is no prize: the record is
        the point.
      </p>
      <Hunt />
    </>
  );
}
