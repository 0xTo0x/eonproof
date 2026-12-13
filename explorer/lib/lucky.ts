import type { Block } from "@/lib/api";

/**
 * The lucky address of a block: one of the addresses that sent a transaction
 * in it, picked by the block's own hash. Nothing is paid to it and no rule of
 * the chain knows about it; it is a record anyone can work out again from the
 * block alone:
 *
 *   1. take the distinct sending addresses of the block's transactions;
 *   2. sort them as text;
 *   3. read the block hash as a number and take its remainder by how many there are.
 *
 * A block with no transactions has none.
 */
export function luckyAddress(block: Pick<Block, "hash" | "transactions">): { address: string; among: number } | null {
  const senders = [...new Set(block.transactions.map((tx) => tx.from))].sort();
  if (senders.length === 0 || !/^[0-9a-f]+$/i.test(block.hash)) return null;
  const pick = Number(BigInt(`0x${block.hash}`) % BigInt(senders.length));
  return { address: senders[pick], among: senders.length };
}
