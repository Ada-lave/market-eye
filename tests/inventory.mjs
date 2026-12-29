import assert from "node:assert/strict";
import { mergeInventoryEvaluation } from "../src/lib/inventory.ts";

function makeItem(overrides) {
  return {
    query: "Item",
    item_id: "id-1",
    slug: "item_slug",
    name: "Item Name",
    russian_name: "Предмет",
    item_url: "https://warframe.market/items/item_slug",
    quantity: 1,
    platinum: 10,
    price_source: "live",
    ducats: 45,
    plat_per_100_ducats: 22.2,
    vaulted: false,
    confidence: 1,
    recommendation: "sell_plat",
    ...overrides,
  };
}

// 1. Adding new items does NOT trigger price refresh for existing items,
//    and overlapping existing live-priced items keep their live price.
{
  const existingOffscreenLive = makeItem({
    slug: "mesa_prime_systems_blueprint",
    name: "Mesa Prime Systems Blueprint",
    platinum: 42,
    price_source: "live",
    ducats: 100,
    plat_per_100_ducats: 42.0,
    quantity: 3,
  });
  const existingOffscreenHistory = makeItem({
    slug: "rare_vaulted_part",
    name: "Rare Vaulted Part",
    platinum: 15,
    price_source: "history",
    ducats: 45,
    plat_per_100_ducats: 33.3,
  });
  const existingOverlappingLive = makeItem({
    slug: "wisp_prime_chassis_blueprint",
    name: "Wisp Prime Chassis Blueprint",
    platinum: 24,
    price_source: "live",
    ducats: 45,
    plat_per_100_ducats: 53.3,
    quantity: 2,
  });

  // Incoming preliminary evaluation (liveFetch=false): overlapping item comes back with
  // stale "history" price, plus one brand-new item with "cache" price.
  const incomingOverlapPreliminary = makeItem({
    slug: "wisp_prime_chassis_blueprint",
    name: "Wisp Prime Chassis Blueprint",
    platinum: 11,
    price_source: "history",
    ducats: 45,
    plat_per_100_ducats: 24.4,
    quantity: 1,
  });
  const incomingNew = makeItem({
    slug: "lex_prime_barrel",
    name: "Lex Prime Barrel",
    platinum: 4,
    price_source: "cache",
    ducats: 15,
    plat_per_100_ducats: 26.7,
    recommendation: "ducats",
  });

  const res = mergeInventoryEvaluation({
    existingItems: [
      existingOffscreenLive,
      existingOffscreenHistory,
      existingOverlappingLive,
    ],
    incomingItems: [incomingOverlapPreliminary, incomingNew],
    merge: true,
    minPlat: 10,
    minPlatPer100: 12,
  });

  assert.deepEqual(res.refreshSlugs, ["lex_prime_barrel"]);
  const wisp = res.items.find((i) => i.slug === "wisp_prime_chassis_blueprint");
  assert.ok(wisp);
  assert.equal(wisp.platinum, 24);
  assert.equal(wisp.price_source, "live");
  assert.equal(wisp.quantity, 2);
  assert.equal(res.items.length, 4);
}

// 2. Existing unpriced item on screen is retried only if not checked recently.
{
  const existingUnpriced = makeItem({
    slug: "unknown_part",
    platinum: null,
    price_source: "none",
    plat_per_100_ducats: null,
    recommendation: "unknown",
  });
  const incomingUnpriced = makeItem({
    slug: "unknown_part",
    platinum: null,
    price_source: "none",
    plat_per_100_ducats: null,
    recommendation: "unknown",
  });

  const first = mergeInventoryEvaluation({
    existingItems: [existingUnpriced],
    incomingItems: [incomingUnpriced],
    merge: true,
    minPlat: 10,
    minPlatPer100: 12,
    recentlyCheckedSlugs: new Set(),
  });
  assert.deepEqual(first.refreshSlugs, ["unknown_part"]);

  const second = mergeInventoryEvaluation({
    existingItems: [existingUnpriced],
    incomingItems: [incomingUnpriced],
    merge: true,
    minPlat: 10,
    minPlatPer100: 12,
    recentlyCheckedSlugs: new Set(["unknown_part"]),
  });
  assert.deepEqual(second.refreshSlugs, []);
}
