import { passthrough } from "@/lib/passthrough";

/** The confirmed entries to one puzzle of the hunt, oldest first, a page at a time. */
export async function GET(request: Request, { params }: { params: Promise<{ puzzle: string }> }) {
  const puzzle = (await params).puzzle;
  if (!/^[1-9][0-9]{0,2}$/.test(puzzle)) return new Response(JSON.stringify({ error: "a puzzle is a number from 1 to 999" }), { status: 400, headers: { "Content-Type": "application/json" } });
  // The list comes a page at a time; `after` is the place in the chain the page before ended at.
  const after = new URL(request.url).searchParams.get("after");
  if (after !== null && !/^[0-9]{1,15},[0-9]{1,9}$/.test(after)) return new Response(JSON.stringify({ error: "after is HEIGHT,POSITION" }), { status: 400, headers: { "Content-Type": "application/json" } });
  return passthrough(request, `/api/hunt/${puzzle}${after === null ? "" : `?after=${after}`}`);
}
