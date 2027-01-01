export const BACKFILL_STALE_SECS = 24 * 3600;

export const QUEUE_SCOPE_LABELS: Record<string, string> = {
  portfolio: "Ордера WFM",
  relics: "Мои реликвии",
  inventory: "Инвентарь",
  sets: "Прайм-сеты",
  daily: "Доход дня",
  watch: "Желаемое",
};

export type CellPriceVisualState =
  | "loading"
  | "refreshing_stale"
  | "value"
  | "value_48h"
  | "empty_checked"
  | "empty_unloaded";

export function isPriceMissingOrStale(
  priceUpdatedAt: number | null | undefined,
  nowUnix = Math.floor(Date.now() / 1000),
): boolean {
  if (priceUpdatedAt === null || priceUpdatedAt === undefined || priceUpdatedAt <= 0) {
    return true;
  }
  return nowUnix - priceUpdatedAt > BACKFILL_STALE_SECS;
}

export function resolveCellPriceState(params: {
  hasValue: boolean;
  priceSource?: string | null;
  priceUpdatedAt?: number | null;
  isQueued: boolean;
  nowUnix?: number;
}): CellPriceVisualState {
  const now = params.nowUnix ?? Math.floor(Date.now() / 1000);
  const src = params.priceSource ?? "";

  if (params.isQueued) {
    return params.hasValue ? "refreshing_stale" : "loading";
  }

  if (params.hasValue) {
    return src === "stats_48h" ? "value_48h" : "value";
  }

  const checkedRecently =
    src === "no_sellers" ||
    src === "no_sales" ||
    (params.priceUpdatedAt !== null &&
      params.priceUpdatedAt !== undefined &&
      params.priceUpdatedAt > 0 &&
      now - params.priceUpdatedAt <= BACKFILL_STALE_SECS);

  return checkedRecently ? "empty_checked" : "empty_unloaded";
}

export function stabilizeOrderOnHover<T>(
  sortedItems: readonly T[],
  keyOf: (item: T) => string,
  frozenKeys: readonly string[] | null,
): T[] {
  if (!frozenKeys || frozenKeys.length === 0) {
    return [...sortedItems];
  }
  const byKey = new Map<string, T>();
  for (const item of sortedItems) {
    byKey.set(keyOf(item), item);
  }
  const result: T[] = [];
  const used = new Set<string>();
  for (const key of frozenKeys) {
    const found = byKey.get(key);
    if (found !== undefined) {
      result.push(found);
      used.add(key);
    }
  }
  for (const item of sortedItems) {
    const k = keyOf(item);
    if (!used.has(k)) {
      result.push(item);
    }
  }
  return result;
}

export function formatQueueEta(etaSecs: number): string {
  const s = Math.max(0, Math.round(etaSecs));
  if (s <= 0) return "0 с";
  if (s < 60) return `~${s} с`;
  const mins = Math.floor(s / 60);
  const rem = s % 60;
  return rem > 0 ? `~${mins} м ${rem} с` : `~${mins} м`;
}
