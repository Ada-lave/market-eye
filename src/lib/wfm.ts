import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "./desktop";
import type {
  WfmCreateOrderInput,
  WfmOrder,
  WfmPresenceSnapshot,
  WfmPresenceTargetStatus,
  WfmProfile,
  WfmUpdateOrderInput,
} from "./types";

export interface ClientOrderUser {
  id: string;
  ingameName: string;
  status: string;
}

export interface ClientOrder {
  id: string;
  type: "buy" | "sell";
  platinum: number;
  perTrade?: number | null;
  quantity: number;
  visible: boolean;
  rank?: number | null;
  charges?: number | null;
  amberStars?: number | null;
  cyanStars?: number | null;
  subtype?: string | null;
  createdAt?: string | null;
  updatedAt?: string | null;
  user: ClientOrderUser;
}

export interface ClientStatistics {
  statistics_closed: {
    "48hours"?: Record<string, unknown>[];
    "90days"?: Record<string, unknown>[];
  };
}

export interface ClientMarketData {
  book?: ClientOrder[] | null;
  statistics?: ClientStatistics | null;
}

const MAX_ORDERS = 1500;
const MAX_STAT_ROWS = 200;
const EIGHT_DAYS_MS = 8 * 24 * 3600 * 1000;

function isRateLimited(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    (error as { code?: unknown }).code === "rate_limited"
  );
}

export function compactOrders(raw: unknown): ClientOrder[] {
  if (!Array.isArray(raw)) return [];
  const result: ClientOrder[] = [];
  for (const item of raw) {
    if (result.length >= MAX_ORDERS) break;
    if (!item || typeof item !== "object") continue;
    const o = item as Record<string, unknown>;
    const user = o.user as Record<string, unknown> | undefined;
    if (!user || typeof user !== "object") continue;
    const type = o.type;
    const platinum = typeof o.platinum === "number" ? Math.trunc(o.platinum) : 0;
    const perTrade =
      typeof o.perTrade === "number" && o.perTrade > 0 ? Math.trunc(o.perTrade) : 1;
    const quantity = typeof o.quantity === "number" ? Math.trunc(o.quantity) : 0;
    if (
      o.visible !== true ||
      user.status !== "ingame" ||
      typeof user.id !== "string" ||
      !user.id ||
      typeof user.ingameName !== "string" ||
      !user.ingameName ||
      (type !== "buy" && type !== "sell") ||
      typeof o.id !== "string" ||
      !o.id ||
      platinum <= 0 ||
      quantity < perTrade
    ) {
      continue;
    }

    const compact: ClientOrder = {
      id: o.id,
      type,
      platinum,
      perTrade,
      quantity,
      visible: true,
      user: {
        id: user.id,
        ingameName: user.ingameName,
        status: "ingame",
      },
    };
    if (typeof o.rank === "number") compact.rank = Math.trunc(o.rank);
    if (typeof o.charges === "number") compact.charges = Math.trunc(o.charges);
    if (typeof o.amberStars === "number") compact.amberStars = Math.trunc(o.amberStars);
    if (typeof o.cyanStars === "number") compact.cyanStars = Math.trunc(o.cyanStars);
    if (typeof o.subtype === "string") compact.subtype = o.subtype;
    if (typeof o.createdAt === "string") compact.createdAt = o.createdAt;
    if (typeof o.updatedAt === "string") compact.updatedAt = o.updatedAt;
    result.push(compact);
  }
  return result;
}

export function compactStatistics(
  raw: unknown,
  now = Date.now(),
): ClientStatistics | null {
  if (!raw || typeof raw !== "object") return null;
  const closed = (raw as Record<string, unknown>).statistics_closed;
  if (!closed || typeof closed !== "object") return null;
  const closedObj = closed as Record<string, unknown>;

  const hours48 = Array.isArray(closedObj["48hours"])
    ? (closedObj["48hours"] as Record<string, unknown>[])
        .filter((r) => r && typeof r === "object")
        .slice(-MAX_STAT_ROWS)
    : [];

  const cutoff = now - EIGHT_DAYS_MS;
  const days90 = Array.isArray(closedObj["90days"])
    ? (closedObj["90days"] as Record<string, unknown>[])
        .filter((r) => {
          if (!r || typeof r !== "object") return false;
          const dt = typeof r.datetime === "string" ? Date.parse(r.datetime) : NaN;
          return Number.isFinite(dt) && dt >= cutoff;
        })
        .slice(-MAX_STAT_ROWS)
    : [];

  return {
    statistics_closed: {
      "48hours": hours48,
      "90days": days90,
    },
  };
}

export async function fetchBook(slug: string): Promise<ClientOrder[] | null> {
  if (!isTauri() || !slug) return null;
  try {
    const raw = await invoke<unknown>("wfm_fetch", { kind: "orders", slug });
    return compactOrders(raw);
  } catch {
    return null;
  }
}

export async function fetchBookStrict(slug: string): Promise<ClientOrder[]> {
  requireTauriWfm();
  if (!slug) return [];
  try {
    const raw = await invoke<unknown>("wfm_fetch", { kind: "orders", slug });
    return compactOrders(raw);
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function fetchStatistics(slug: string): Promise<ClientStatistics | null> {
  if (!isTauri() || !slug) return null;
  try {
    const raw = await invoke<unknown>("wfm_fetch", { kind: "statistics", slug });
    return compactStatistics(raw);
  } catch {
    return null;
  }
}

export async function fetchBooks(
  slugs: string[],
  onProgress?: (done: number, total: number) => void,
): Promise<Record<string, ClientOrder[]>> {
  const unique = Array.from(new Set(slugs.filter(Boolean)));
  if (!isTauri() || unique.length === 0) return {};

  const books: Record<string, ClientOrder[]> = {};
  let index = 0;
  let done = 0;
  let stopped = false;
  const total = unique.length;

  async function worker(): Promise<void> {
    while (!stopped) {
      const current = index++;
      if (current >= total) break;
      const slug = unique[current];
      try {
        const raw = await invoke<unknown>("wfm_fetch", { kind: "orders", slug });
        books[slug] = compactOrders(raw);
      } catch (error) {
        if (isRateLimited(error)) {
          stopped = true;
          break;
        }
      } finally {
        done += 1;
        onProgress?.(done, total);
      }
    }
  }

  const concurrency = Math.min(2, total);
  await Promise.all(Array.from({ length: concurrency }, () => worker()));
  return books;
}

export class WfmClientError extends Error {
  readonly code: string;
  readonly status?: number;
  readonly retryAfter?: number;

  constructor(code: string, message: string, status?: number, retryAfter?: number) {
    super(message);
    this.name = "WfmClientError";
    this.code = code;
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

export function normalizeWfmError(error: unknown): WfmClientError {
  if (error instanceof WfmClientError) return error;
  if (typeof error === "object" && error !== null && "code" in error) {
    const err = error as {
      code?: unknown;
      status?: unknown;
      retry_after?: unknown;
      message?: unknown;
    };
    const code = String(err.code || "unknown");
    if (code === "unauthorized") {
      return new WfmClientError(
        "unauthorized",
        "JWT-токен Warframe Market недействителен или истёк. Обновите токен в Настройках.",
        401,
      );
    }
    if (code === "rate_limited") {
      const retry = typeof err.retry_after === "number" ? err.retry_after : 15;
      return new WfmClientError(
        "rate_limited",
        `Warframe Market ограничил частоту запросов. Повторите через ${retry} сек.`,
        429,
        retry,
      );
    }
    if (code === "api_error") {
      const status = typeof err.status === "number" ? err.status : 400;
      const msg = typeof err.message === "string" && err.message.trim() ? err.message.trim() : `HTTP ${status}`;
      return new WfmClientError("api_error", `Warframe Market: ${msg}`, status);
    }
    if (code === "network") {
      const msg = typeof err.message === "string" ? err.message : "Сетевая ошибка";
      return new WfmClientError("network", `Нет связи с Warframe Market: ${msg}`);
    }
    if (code === "invalid") {
      return new WfmClientError("invalid", "Некорректный JWT-токен или параметры ордера.");
    }
  }
  const fallback = error instanceof Error ? error.message : String(error || "Ошибка Warframe Market");
  return new WfmClientError("unknown", fallback);
}

function parseWfmProfile(raw: unknown): WfmProfile {
  if (!raw || typeof raw !== "object") {
    throw new WfmClientError("invalid", "Warframe Market вернул пустой профиль.");
  }
  const obj = raw as Record<string, unknown>;
  const ingameName =
    typeof obj.ingameName === "string" && obj.ingameName.trim()
      ? obj.ingameName.trim()
      : typeof obj.ingame_name === "string"
        ? obj.ingame_name.trim()
        : "";
  if (!ingameName) {
    throw new WfmClientError("invalid", "Не удалось определить ник игрока в профиле Warframe Market.");
  }
  return {
    id: typeof obj.id === "string" ? obj.id : "",
    ingameName,
    slug: typeof obj.slug === "string" ? obj.slug : ingameName.toLowerCase(),
    platform: typeof obj.platform === "string" ? obj.platform : "pc",
    crossplay: obj.crossplay !== false,
  };
}

function parseWfmOrder(raw: unknown): WfmOrder | null {
  if (!raw || typeof raw !== "object") return null;
  const o = raw as Record<string, unknown>;
  const id = typeof o.id === "string" ? o.id : "";
  const itemId =
    typeof o.itemId === "string"
      ? o.itemId
      : typeof o.item_id === "string"
        ? o.item_id
        : "";
  const type = o.type === "buy" || o.type === "sell" ? o.type : null;
  const platinum = typeof o.platinum === "number" ? Math.trunc(o.platinum) : 0;
  const quantity = typeof o.quantity === "number" ? Math.trunc(o.quantity) : 0;
  if (!id || !itemId || !type || platinum <= 0 || quantity <= 0) return null;

  const order: WfmOrder = {
    id,
    type,
    platinum,
    quantity,
    visible: o.visible !== false,
    itemId,
  };
  if (typeof o.rank === "number") order.rank = Math.trunc(o.rank);
  if (typeof o.charges === "number") order.charges = Math.trunc(o.charges);
  if (typeof o.amberStars === "number") order.amberStars = Math.trunc(o.amberStars);
  if (typeof o.cyanStars === "number") order.cyanStars = Math.trunc(o.cyanStars);
  if (typeof o.subtype === "string" && o.subtype) order.subtype = o.subtype;
  if (typeof o.perTrade === "number" && o.perTrade > 0) order.perTrade = Math.trunc(o.perTrade);
  if (typeof o.createdAt === "string") order.createdAt = o.createdAt;
  if (typeof o.updatedAt === "string") order.updatedAt = o.updatedAt;
  return order;
}

function requireTauriWfm(): void {
  if (!isTauri()) {
    throw new WfmClientError(
      "unavailable",
      "Интеграция с Warframe Market работает в установленном Desktop-приложении.",
    );
  }
}

export async function wfmGetMe(token: string): Promise<WfmProfile> {
  requireTauriWfm();
  try {
    const raw = await invoke<unknown>("wfm_get_me", { token });
    return parseWfmProfile(raw);
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmFetchMyOrders(token: string): Promise<WfmOrder[]> {
  requireTauriWfm();
  try {
    const raw = await invoke<unknown>("wfm_my_orders", { token });
    if (!Array.isArray(raw)) return [];
    const orders: WfmOrder[] = [];
    for (const entry of raw) {
      const parsed = parseWfmOrder(entry);
      if (parsed) orders.push(parsed);
    }
    return orders;
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmCreateOrder(
  token: string,
  input: WfmCreateOrderInput,
): Promise<WfmOrder> {
  requireTauriWfm();
  const payload: Record<string, unknown> = {
    itemId: input.itemId,
    type: input.type,
    platinum: Math.max(1, Math.trunc(input.platinum)),
    quantity: Math.max(1, Math.trunc(input.quantity)),
    visible: input.visible,
  };
  if (typeof input.rank === "number" && input.rank >= 0) {
    payload.rank = Math.trunc(input.rank);
  }
  if (input.subtype) {
    payload.subtype = input.subtype;
  }
  try {
    const raw = await invoke<unknown>("wfm_create_order", { token, payload });
    const parsed = parseWfmOrder(raw);
    if (!parsed) {
      throw new WfmClientError("invalid", "Warframe Market не вернул созданный ордер.");
    }
    return parsed;
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmUpdateOrder(
  token: string,
  orderId: string,
  patch: WfmUpdateOrderInput,
): Promise<WfmOrder> {
  requireTauriWfm();
  const payload: Record<string, unknown> = {};
  if (typeof patch.platinum === "number") {
    payload.platinum = Math.max(1, Math.trunc(patch.platinum));
  }
  if (typeof patch.quantity === "number") {
    payload.quantity = Math.max(1, Math.trunc(patch.quantity));
  }
  if (typeof patch.visible === "boolean") {
    payload.visible = patch.visible;
  }
  if (typeof patch.rank === "number" && patch.rank >= 0) {
    payload.rank = Math.trunc(patch.rank);
  }
  try {
    const raw = await invoke<unknown>("wfm_update_order", {
      token,
      orderId,
      payload,
    });
    const parsed = parseWfmOrder(raw);
    if (!parsed) {
      throw new WfmClientError("invalid", "Warframe Market не вернул обновлённый ордер.");
    }
    return parsed;
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmDeleteOrder(token: string, orderId: string): Promise<void> {
  requireTauriWfm();
  try {
    await invoke<unknown>("wfm_delete_order", { token, orderId });
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmCloseOrder(
  token: string,
  orderId: string,
  quantity: number,
  remainingAfter: number,
): Promise<WfmOrder | null> {
  requireTauriWfm();
  try {
    const raw = await invoke<unknown>("wfm_close_order", {
      token,
      orderId,
      quantity: Math.max(1, Math.trunc(quantity)),
      remainingAfter: Math.max(0, Math.trunc(remainingAfter)),
    });
    return parseWfmOrder(raw);
  } catch (error) {
    throw normalizeWfmError(error);
  }
}

export async function wfmPresenceStart(
  token: string,
  status: WfmPresenceTargetStatus,
): Promise<WfmPresenceSnapshot> {
  requireTauriWfm();
  return invoke<WfmPresenceSnapshot>("wfm_presence_start", { token, status });
}

export async function wfmPresenceStop(): Promise<WfmPresenceSnapshot> {
  requireTauriWfm();
  return invoke<WfmPresenceSnapshot>("wfm_presence_stop");
}

export async function listenWfmPresence(
  handler: (snapshot: WfmPresenceSnapshot) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  const unlisten = await listen<WfmPresenceSnapshot>("wfm-presence-state", (event) => {
    if (event.payload) handler(event.payload);
  });
  return () => {
    unlisten();
  };
}
