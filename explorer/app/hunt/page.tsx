import type { Metadata } from "next";
import { PageTitle } from "@/components/ui";
import { Hunt } from "@/components/hunt";

export const metadata: Metadata = { title: "Puzzle hunt" };

export default function HuntPage() {
  return (
    <>
      <PageTitle kind="Puzzle hunt">Enter a puzzle, or check who solved one</PageTitle>
      <p className="mb-8 max-w-2xl text-slate">
        An entry is two payments from your wallet to itself. The first seals it: its memo is a fingerprint of your answer joined to
        your own address and to a key only you hold, so it shows nothing of the answer and is no use to anyone who copies it. The
        second, a few blocks later, opens it by giving the key. The order of the seals in the chain says who had the answer first,
        and anyone can check it here. There is no prize: the record is the point.
      </p>
      <Hunt />
    </>
  );
}
