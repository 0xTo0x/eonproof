import { passthrough } from "@/lib/passthrough";

/** The confirmed entries to one puzzle of the hunt, oldest first. */
export async function GET(request: Request, { params }: { params: Promise<{ puzzle: string }> }) {
  const puzzle = (await params).puzzle;
  if (!/^[1-9][0-9]{0,2}$/.test(puzzle)) return new Response(JSON.stringify({ error: "a puzzle is a number from 1 to 999" }), { status: 400, headers: { "Content-Type": "application/json" } });
  return passthrough(request, `/api/hunt/${puzzle}`);
}
