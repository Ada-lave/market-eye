import type { InventoryItemResponse } from "./types";

export interface MergeInventoryResult {
  items: InventoryItemResponse[];
  refreshSlugs: string[];
}

export function computeInventoryRecommendation(
  platinum: number | null,
  platPer100Ducats: number | null,
  minPlat: number,
  minPlatPer100: number,
): "sell_plat" | "ducats" | "unknown" {
  if (platinum === null) return "unknown";
  if (
    platinum >= minPlat ||
    (platPer100Ducats !== null && platPer100Ducats >= minPlatPer100)
  ) {
    return "sell_plat";
  }
  return "ducats";
}

export function mergeInventoryEvaluation(params: {
  existingItems: InventoryItemResponse[];
  incomingItems: InventoryItemResponse[];
  merge: boolean;
  minPlat: number;
  minPlatPer100: number;
  recentlyCheckedSlugs?: ReadonlySet<string>;
}): MergeInventoryResult {
  const {
    existingItems,
    incomingItems,
    merge,
    minPlat,
    minPlatPer100,
    recentlyCheckedSlugs,
  } = params;

  if (!merge) {
    const refreshSlugs = incomingItems
      .filter((it) => it.platinum === null || it.price_source !== "live")
      .map((it) => it.slug);
    return { items: incomingItems, refreshSlugs };
  }

  const prevBySlug = new Map<string, InventoryItemResponse>();
  const bySlug = new Map<string, InventoryItemResponse>();
  for (const existing of existingItems) {
    prevBySlug.set(existing.slug, existing);
    bySlug.set(existing.slug, existing);
  }

  const refreshSlugs: string[] = [];
  for (const item of incomingItems) {
    const existing = prevBySlug.get(item.slug);
    const mergedQty =
      existing && item.quantity === 1 && existing.quantity > 1
        ? existing.quantity
        : item.quantity;

    const keepExistingPrice = Boolean(
      existing &&
        existing.platinum !== null &&
        (item.platinum === null ||
          (existing.price_source === "live" && item.price_source !== "live")),
    );

    let mergedItem: InventoryItemResponse;
    if (keepExistingPrice && existing && existing.platinum !== null) {
      const platPer100 =
        item.ducats > 0
          ? Math.round(((existing.platinum * 100) / item.ducats) * 10) / 10
          : existing.plat_per_100_ducats;
      mergedItem = {
        ...item,
        quantity: mergedQty,
        platinum: existing.platinum,
        price_source: existing.price_source,
        plat_per_100_ducats: platPer100,
        recommendation: computeInventoryRecommendation(
          existing.platinum,
          platPer100,
          minPlat,
          minPlatPer100,
        ),
      };
    } else {
      mergedItem = { ...item, quantity: mergedQty };
    }

    bySlug.set(item.slug, mergedItem);

    const isNewItem = !existing;
    const needsLivePrice =
      mergedItem.platinum === null || mergedItem.price_source !== "live";
    if (isNewItem && needsLivePrice) {
      refreshSlugs.push(item.slug);
    } else if (
      !isNewItem &&
      mergedItem.platinum === null &&
      !recentlyCheckedSlugs?.has(item.slug)
    ) {
      refreshSlugs.push(item.slug);
    }
  }

  return {
    items: Array.from(bySlug.values()),
    refreshSlugs,
  };
}
