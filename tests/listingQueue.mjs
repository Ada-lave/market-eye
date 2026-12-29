import assert from "node:assert/strict";
import { publishQueue } from "../src/lib/listingQueue.ts";

function rows() {
  return ["a", "b", "c"].map(slug => ({ item: { slug }, price: 5, quantity: 1, done: false }));
}

for (const reason of ["complete", "failed", "stopped", "changed"]) {
  let pending = false;
  const sent = [];
  const batch = rows();
  const result = await publishQueue(batch, () => reason === "stopped" && sent.length === 1,
    slug => reason === "changed" && slug === "b" ? 0 : 1,
    async row => {
      assert.equal(pending, false);
      pending = true;
      await Promise.resolve();
      pending = false;
      sent.push(row.item.slug);
      return reason !== "failed" || row.item.slug !== "b";
    });
  assert.equal(result, reason);
  assert.equal(batch.filter(r => r.done).length, reason === "complete" ? 3 : 1);
  assert.equal(sent.length, reason === "complete" ? 3 : reason === "failed" ? 2 : 1);
}

// Quantity > 1 should publish cleanly up to the available limit (e.g. 999).
{
  const batch = [{ item: { slug: "multi" }, price: 15, quantity: 5, done: false }];
  const sent = [];
  const result = await publishQueue(
    batch,
    () => false,
    () => 999,
    async row => {
      sent.push({ slug: row.item.slug, quantity: row.quantity });
      return true;
    },
  );
  assert.equal(result, "complete");
  assert.deepEqual(sent, [{ slug: "multi", quantity: 5 }]);
  assert.equal(batch[0].done, true);
}
