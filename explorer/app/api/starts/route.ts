// When this explorer's network starts, for a network that has not started yet: the operator sets
// EXPLORER_STARTS (seconds since 1970). The page shown while the node has no chain to answer from
// asks here, and then says when the network starts instead of reporting a fault.
export const dynamic = "force-dynamic";

export function GET() {
  const starts = Number(process.env.EXPLORER_STARTS);
  return Response.json({ starts: Number.isFinite(starts) && starts > 0 ? starts : null });
}
