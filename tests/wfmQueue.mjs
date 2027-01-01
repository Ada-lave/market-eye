import assert from "node:assert/strict";
import {
  BACKFILL_STALE_SECS,
  formatQueueEta,
  isPriceMissingOrStale,
  resolveCellPriceState,
  stabilizeOrderOnHover,
} from "../src/lib/wfmQueue.ts";

// 1. Stale check respects 24h backfill threshold
{
  const now = 200_000;
  assert.equal(isPriceMissingOrStale(null, now), true);
  assert.equal(isPriceMissingOrStale(undefined, now), true);
  assert.equal(isPriceMissingOrStale(0, now), true);
  assert.equal(isPriceMissingOrStale(now - BACKFILL_STALE_SECS, now), false);
  assert.equal(isPriceMissingOrStale(now - BACKFILL_STALE_SECS - 1, now), true);
}

// 2. Cell visual state distinguishes loading, refreshing stale, 48h fallback, and checked-empty
{
  const now = 200_000;

  assert.equal(
    resolveCellPriceState({
      hasValue: false,
      priceSource: "none",
      priceUpdatedAt: null,
      isQueued: true,
      nowUnix: now,
    }),
    "loading",
  );

  assert.equal(
    resolveCellPriceState({
      hasValue: true,
      priceSource: "cache",
      priceUpdatedAt: now - 100_000,
      isQueued: true,
      nowUnix: now,
    }),
    "refreshing_stale",
  );

  assert.equal(
    resolveCellPriceState({
      hasValue: true,
      priceSource: "stats_48h",
      priceUpdatedAt: now - 60,
      isQueued: false,
      nowUnix: now,
    }),
    "value_48h",
  );

  assert.equal(
    resolveCellPriceState({
      hasValue: true,
      priceSource: "live",
      priceUpdatedAt: now - 30,
      isQueued: false,
      nowUnix: now,
    }),
    "value",
  );

  assert.equal(
    resolveCellPriceState({
      hasValue: false,
      priceSource: "no_sellers",
      priceUpdatedAt: now - 120,
      isQueued: false,
      nowUnix: now,
    }),
    "empty_checked",
  );

  assert.equal(
    resolveCellPriceState({
      hasValue: false,
      priceSource: "none",
      priceUpdatedAt: null,
      isQueued: false,
      nowUnix: now,
    }),
    "empty_unloaded",
  );
}

// 3. Hover sort freeze keeps existing row positions while updating values and appending newcomers
{
  const newlySorted = [
    { slug: "c", plat: 90 },
    { slug: "a", plat: 50 },
    { slug: "d", plat: 25 },
  ];
  const frozen = ["a", "b", "c"];
  const stabilized = stabilizeOrderOnHover(newlySorted, (i) => i.slug, frozen);
  assert.deepEqual(
    stabilized.map((i) => i.slug),
    ["a", "c", "d"],
  );
  assert.equal(stabilized[0].plat, 50);
  assert.equal(stabilized[1].plat, 90);
}

// 4. ETA formatting
{
  assert.equal(formatQueueEta(0), "0 с");
  assert.equal(formatQueueEta(19), "~19 с");
  assert.equal(formatQueueEta(60), "~1 м");
  assert.equal(formatQueueEta(85), "~1 м 25 с");
}
