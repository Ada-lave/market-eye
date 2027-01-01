import { invoke } from "@tauri-apps/api/core";
import pkg from "../../package.json";
import type {
  CatalogLookupResponse,
  CatalogSearchItem,
  CatalogSyncResult,
  DailyResponse,
  InventoryClearResponse,
  InventoryEvaluateResponse,
  InventoryListResponse,
  MarketCatalogItem,
  MarketOrderbook,
  MarketPoint,
  PrimeSetResponse,
  QueueItemSpec,
  RelicEvaluateResponse,
  RelicSearchItemResponse,
  UserRelicEvaluateResponse,
  UserRelicListResponse,
  UserRelicSearchItemResponse,
  WatchItem,
  WatchResponse,
  WfmQueueStatusPayload,
} from "./types";

export function formatErrorDetails(error: unknown, context = ""): string {
  const lines = [
    `App: Warframe Eye v${pkg.version}`,
    `Time: ${new Date().toISOString()}`,
  ];
  if (context) lines.push(`Context: ${context}`);
  if (error instanceof Error) {
    lines.push(`Error: ${error.name}: ${error.message}`);
    if (error.stack) {
      lines.push(`Stack: ${error.stack.split("\n").slice(0, 4).join(" | ")}`);
    }
  } else {
    lines.push(`Error: ${String(error)}`);
  }
  return lines.join("\n");
}

export class LocalBackend {
  catalogSync(force = false): Promise<CatalogSyncResult> {
    return invoke<CatalogSyncResult>("catalog_sync", { force });
  }

  catalogSearch(query: string, limit = 15): Promise<CatalogSearchItem[]> {
    return invoke<CatalogSearchItem[]>("catalog_search", { query, limit });
  }

  catalogLookup(params: {
    itemIds?: string[];
    slugs?: string[];
  }): Promise<CatalogLookupResponse> {
    return invoke<CatalogLookupResponse>("catalog_lookup", {
      itemIds: params.itemIds ?? [],
      slugs: params.slugs ?? [],
    });
  }

  evaluateRelics(queries: string[], liveFetch = true): Promise<RelicEvaluateResponse> {
    return invoke<RelicEvaluateResponse>("relics_evaluate", {
      queries,
      liveFetch,
    });
  }

  searchRelics(query = "", limit = 8): Promise<RelicSearchItemResponse[]> {
    return invoke<RelicSearchItemResponse[]>("relics_search", { query, limit });
  }

  userRelics(): Promise<UserRelicListResponse> {
    return invoke<UserRelicListResponse>("user_relics_list");
  }

  searchUserRelics(query: string, limit = 12): Promise<UserRelicSearchItemResponse[]> {
    return invoke<UserRelicSearchItemResponse[]>("user_relics_search", { query, limit });
  }

  evaluateUserRelics(
    queries: string[],
    options?: { persist?: boolean; replace?: boolean; liveFetch?: boolean },
  ): Promise<UserRelicEvaluateResponse> {
    return invoke<UserRelicEvaluateResponse>("user_relics_evaluate", {
      queries,
      persist: options?.persist ?? true,
      replace: options?.replace ?? false,
      liveFetch: options?.liveFetch ?? false,
    });
  }

  deleteUserRelic(slug: string): Promise<boolean> {
    return invoke<boolean>("user_relics_delete", { slug });
  }

  clearUserRelics(): Promise<InventoryClearResponse> {
    return invoke<InventoryClearResponse>("user_relics_clear");
  }

  inventory(): Promise<InventoryListResponse> {
    return invoke<InventoryListResponse>("inventory_list");
  }

  evaluateInventory(
    queries: string[],
    options?: {
      liveFetch?: boolean;
      liveLimit?: number;
      minPlatToSell?: number;
      minPlatPer100Ducats?: number;
      persist?: boolean;
      replace?: boolean;
    },
  ): Promise<InventoryEvaluateResponse> {
    return invoke<InventoryEvaluateResponse>("inventory_evaluate", {
      queries,
      liveFetch: options?.liveFetch ?? true,
      liveLimit: options?.liveLimit ?? 8,
      minPlatToSell: options?.minPlatToSell ?? 10,
      minPlatPer100Ducats: options?.minPlatPer100Ducats ?? 12.0,
      persist: options?.persist ?? true,
      replace: options?.replace ?? false,
    });
  }

  setInventoryItemQuantity(slug: string, quantity: number): Promise<boolean> {
    return invoke<boolean>("inventory_set_quantity", { slug, quantity });
  }

  deleteInventoryItem(slug: string): Promise<boolean> {
    return invoke<boolean>("inventory_delete", { slug });
  }

  clearInventory(): Promise<InventoryClearResponse> {
    return invoke<InventoryClearResponse>("inventory_clear");
  }

  inventorySets(forceRefresh = false): Promise<PrimeSetResponse[]> {
    return invoke<PrimeSetResponse[]>("inventory_sets", { forceRefresh });
  }

  watchlist(): Promise<WatchResponse[]> {
    return invoke<WatchResponse[]>("watchlist_list");
  }

  watchSearch(query: string): Promise<WatchItem[]> {
    return invoke<WatchItem[]>("watchlist_search", { query });
  }

  watchAdd(slug: string, maxPrice: number, minRank: number, variant = ""): Promise<number> {
    return invoke<number>("watchlist_add", {
      slug,
      maxPrice,
      minRank,
      variant: variant || null,
    });
  }

  watchUpdate(id: number, enabled?: boolean): Promise<boolean> {
    if (enabled === undefined) {
      return invoke<boolean>("watchlist_delete", { id });
    }
    return invoke<boolean>("watchlist_update", { id, enabled });
  }

  watchCheckNow(): Promise<WatchResponse[]> {
    return invoke<WatchResponse[]>("watchlist_check_now");
  }

  daily(factions: string[], refresh = false): Promise<DailyResponse> {
    return invoke<DailyResponse>("daily_compute", { factions, refresh });
  }

  marketSearch(
    query: string,
    category = "all",
    limit = 40,
  ): Promise<MarketCatalogItem[]> {
    return invoke<MarketCatalogItem[]>("market_search", {
      query,
      category: category === "all" ? null : category,
      limit,
    });
  }

  marketHistory(slug: string, days: 7 | 30 | 90): Promise<MarketPoint[]> {
    return invoke<MarketPoint[]>("market_item_history", { slug, days });
  }

  marketOrders(slug: string): Promise<MarketOrderbook> {
    return invoke<MarketOrderbook>("market_item_orders", { slug });
  }

  wfmQueueStatus(): Promise<WfmQueueStatusPayload> {
    return invoke<WfmQueueStatusPayload>("wfm_queue_status");
  }

  wfmQueueEnqueue(
    specs: QueueItemSpec[],
    options: {
      scope: string;
      priority?: "low" | "normal" | "high";
      origin?: string | null;
      ttlSecs?: number;
    },
  ): Promise<WfmQueueStatusPayload> {
    return invoke<WfmQueueStatusPayload>("wfm_queue_enqueue", {
      specs,
      scope: options.scope,
      priority: options.priority ?? "low",
      origin: options.origin ?? null,
      ttlSecs: options.ttlSecs ?? 86400,
    });
  }

  wfmQueueSetActiveScope(scope: string): Promise<WfmQueueStatusPayload> {
    return invoke<WfmQueueStatusPayload>("wfm_queue_set_active_scope", { scope });
  }

  wfmQueueSetPaused(paused: boolean): Promise<WfmQueueStatusPayload> {
    return invoke<WfmQueueStatusPayload>("wfm_queue_set_paused", { paused });
  }

  wfmQueueClear(onlyLow = false): Promise<WfmQueueStatusPayload> {
    return invoke<WfmQueueStatusPayload>("wfm_queue_clear", { onlyLow });
  }
}
