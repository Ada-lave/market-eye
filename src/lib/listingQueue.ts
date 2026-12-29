import type { InventoryItemResponse } from "./types";

interface Listing {
  item: InventoryItemResponse;
  price: number;
  quantity: number;
  done: boolean;
}

export async function publishQueue(
  rows: Listing[],
  cancelled: () => boolean,
  available: (slug: string) => number,
  publish: (row: Listing) => Promise<boolean>,
): Promise<"complete" | "stopped" | "changed" | "failed"> {
  for (const row of rows) {
    if (row.done) continue;
    if (cancelled()) return "stopped";
    if (!Number.isSafeInteger(row.price) || row.price < 1 || row.price > 900000 ||
        !Number.isSafeInteger(row.quantity) || row.quantity < 1 ||
        row.quantity > available(row.item.slug)) return "changed";
    // A failed request can still have reached WFM. Never retry automatically.
    if (!await publish(row)) return "failed";
    row.done = true;
  }
  return "complete";
}
