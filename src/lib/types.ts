export interface CatalogSyncResult {
  count: number;
  updated_at: number;
  from_cache: boolean;
}

export interface CatalogSearchItem {
  item_id: string;
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  image_url: string;
  ducats: number;
  vaulted: boolean;
  max_rank: number;
}

export interface CatalogLookupItemResponse {
  item_id: string;
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  ducats: number;
  vaulted: boolean;
  max_rank: number;
  market_ask: number | null;
  market_bid: number | null;
  price_updated_at?: number | null;
}

export interface CatalogLookupResponse {
  items: CatalogLookupItemResponse[];
}

export interface RelicRewardResponse {
  query: string;
  matched: boolean;
  is_forma: boolean;
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  platinum: number | null;
  price_source: string;
  ducats: number;
  plat_per_100_ducats: number | null;
  vaulted: boolean;
  confidence: number;
  best_platinum: boolean;
  best_ducats: boolean;
}

export interface RelicEvaluateResponse {
  rewards: RelicRewardResponse[];
  evaluated_at: number;
}

export interface RelicSearchItemResponse {
  slug: string;
  name: string;
  russian_name: string;
  ducats: number;
  vaulted: boolean;
}

export type OverlayPosition = "top" | "bottom";
export type OcrLanguage = "auto" | "ru" | "en";
export type OcrEngineId = "windows" | "ppocr";
export type OcrZoneKey = "F9" | "F10" | "F11";

export interface OcrCalibration {
  scale: number;
  x: number;
  y: number;
}

export type OcrCalibrationMap = Record<OcrZoneKey, OcrCalibration>;

export interface OverlaySettings {
  enabled: boolean;
  position: OverlayPosition;
  autoHideSeconds: number;
  ocrLanguage: OcrLanguage;
  ocrEngine: OcrEngineId;
  ocrDebugDump: boolean;
  calibration: OcrCalibrationMap;
}

export interface OverlayPayload {
  preview?: string;
  rewards: RelicRewardResponse[];
  evaluated_at: number;
  position: OverlayPosition;
  autoHideSeconds: number;
  source: "ocr" | "manual" | "preview";
}

export interface OcrScanResult {
  slots: string[];
  engine: string;
  elapsed_ms: number;
  warning: string | null;
  debug_path?: string | null;
}

export interface OcrCapabilities {
  os: string;
  engine: string;
  available: boolean;
  note: string;
  ppocr_installed: boolean;
  ppocr_size_bytes: number;
  ppocr_dir: string;
}

export interface OcrModelDownloadProgress {
  file: string;
  file_index: number;
  file_count: number;
  downloaded: number;
  total: number;
  percent: number;
}

export interface RelicHistoryEntry {
  id: number;
  evaluated_at: number;
  source: "ocr" | "manual" | "preview";
  rewards: RelicRewardResponse[];
}

export type ToastCorner = "top-right" | "bottom-right";

export interface ToastAlertSettings {
  overlayEnabled: boolean;
  corner: ToastCorner;
  durationSeconds: number;
  soundEnabled: boolean;
  osNotificationEnabled: boolean;
}

export type StatusToastTone = "info" | "success" | "error";

export interface StatusToastPayload {
  kind: "status";
  tag?: string;
  tone: StatusToastTone;
  title: string;
  body: string;
  corner: ToastCorner;
  durationSeconds: number;
}

export type OverlayToastPayload = StatusToastPayload;

export interface InventoryItemResponse {
  query: string;
  item_id: string;
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  quantity: number;
  platinum: number | null;
  price_source: string;
  price_updated_at?: number | null;
  ducats: number;
  plat_per_100_ducats: number | null;
  vaulted: boolean;
  confidence: number;
  recommendation: "sell_plat" | "ducats" | "unknown";
}

export interface InventoryEvaluateResponse {
  items: InventoryItemResponse[];
  unmatched: string[];
  evaluated_at: number;
}

export interface InventoryListResponse {
  items: InventoryItemResponse[];
  evaluated_at: number;
}

export interface InventoryClearResponse {
  ok: boolean;
  removed: number;
}

export interface SetPartResponse {
  slug: string;
  label: string;
  needed: number;
  owned: number;
  price: number | null;
  price_source?: string;
  price_updated_at?: number | null;
  image_url: string;
}

export interface PrimeSetResponse {
  slug: string;
  label: string;
  image_url: string;
  parts: SetPartResponse[];
  total: number;
  have: number;
  cost: number | null;
  separate: number | null;
  price: number | null;
  price_source?: string;
  price_updated_at?: number | null;
  delta: number | null;
}

export interface WatchItem {
  slug: string;
  label: string;
  max_rank: number;
  image_url: string;
}

export interface WatchResponse {
  id: number;
  slug: string;
  max_price: number;
  min_rank: number;
  variant: string;
  label: string;
  enabled: boolean;
  price: number | null;
  seller: string | null;
  whisper: string | null;
  image_url: string;
  price_updated_at?: number | null;
}

export interface StandingOffer {
  slug: string;
  label: string;
  factions: string[];
  cost: number;
  price: number | null;
  volume: number | null;
  value: number | null;
  price_status: "fresh" | "stale" | "no_sales" | "missing" | string;
  price_updated_at: number | null;
  image_url: string;
}

export interface ArcanePack {
  key: string;
  ev: number | null;
  coverage: number;
  image_url: string;
  backfill_slugs: string[];
  all_slugs: string[];
}

export interface AyaDrop {
  slug: string;
  is_forma: boolean;
  label: string;
  price: number | null;
  price_source: string;
  price_updated_at: number | null;
  image_url: string;
}

export interface AyaRelic {
  slug: string;
  label: string;
  price: number | null;
  price_source: string;
  price_updated_at: number | null;
  ev: number | null;
  drops: AyaDrop[];
  image_url: string;
}

export interface DailyResponse {
  standing: StandingOffer[];
  packs: ArcanePack[];
  aya: AyaRelic[];
}

export interface DailyProgressPayload {
  done: number;
  total: number;
}

export interface MarketCatalogItem {
  slug: string;
  label: string;
  name_en: string;
  category: string;
  image_url: string;
  item_url: string;
  max_rank: number;
  ducats: number;
  vaulted: boolean;
}

export interface MarketPoint {
  sampled: number;
  source: string;
  ask: number | null;
  mid: number | null;
  bid: number | null;
  sellers: number | null;
  buyers: number | null;
  volume: number | null;
}

export interface OrderbookEntry {
  id: string;
  seller: string;
  platinum: number;
  quantity: number;
  rank: number | null;
  subtype: string | null;
}

export interface MarketOrderbook {
  slug: string;
  ask: number | null;
  bid: number | null;
  sellers: OrderbookEntry[];
  buyers: OrderbookEntry[];
  source: string;
  fetched_at: number;
}

export interface WfmProfile {
  id: string;
  ingameName: string;
  slug: string;
  platform: string;
  crossplay: boolean;
}

export interface WfmOrder {
  id: string;
  type: "buy" | "sell";
  platinum: number;
  quantity: number;
  visible: boolean;
  itemId: string;
  rank?: number | null;
  charges?: number | null;
  amberStars?: number | null;
  cyanStars?: number | null;
  subtype?: string | null;
  perTrade?: number | null;
  createdAt?: string | null;
  updatedAt?: string | null;
}

export interface WfmEnrichedOrder extends WfmOrder {
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  ducats: number;
  vaulted: boolean;
  max_rank: number;
  market_ask: number | null;
  market_bid: number | null;
  price_updated_at?: number | null;
}

export interface WfmCreateOrderInput {
  itemId: string;
  type: "sell" | "buy";
  platinum: number;
  quantity: number;
  visible: boolean;
  rank?: number;
  subtype?: string;
}

export interface WfmUpdateOrderInput {
  platinum?: number;
  quantity?: number;
  visible?: boolean;
  rank?: number;
}

export type WfmPresenceTargetStatus = "ingame" | "online";

export interface WfmPresenceSettings {
  enabled: boolean;
  status: WfmPresenceTargetStatus;
}

export interface WfmPresenceSnapshot {
  active: boolean;
  connected: boolean;
  status: string;
  error: string | null;
}

export interface HotkeySettings {
  toggleWindow: string;
  scanRelics: string;
  scanInventory: string;
  scanUserRelics: string;
}

export interface UserRelicDropResponse {
  slug: string;
  name: string;
  russian_name: string;
  item_url: string;
  rarity: "common" | "uncommon" | "rare";
  intact_chance: number;
  radiant_chance: number;
  is_forma: boolean;
  platinum: number | null;
  price_source: string;
  price_updated_at?: number | null;
  ducats: number;
  vaulted: boolean;
}

export interface UserRelicResponse {
  slug: string;
  tier: "Lith" | "Meso" | "Neo" | "Axi" | string;
  code: string;
  name: string;
  russian_name: string;
  item_url: string;
  vaulted: boolean;
  sealed_plat: number | null;
  sealed_source: string;
  sealed_updated_at?: number | null;
  ev_intact: number | null;
  ev_radiant: number | null;
  max_drop_plat: number | null;
  recommendation: "sell_sealed" | "refine_radiant" | "open_intact" | "unknown";
  rewards: UserRelicDropResponse[];
  updated_at: number;
}

export interface UserRelicListResponse {
  relics: UserRelicResponse[];
  evaluated_at: number;
  drop_tables_count: number;
}

export interface UserRelicSearchItemResponse {
  slug: string;
  tier: string;
  code: string;
  name: string;
  russian_name: string;
  vaulted: boolean;
  has_drops: boolean;
}

export interface UserRelicEvaluateResponse {
  relics: UserRelicResponse[];
  unmatched: string[];
  evaluated_at: number;
}

export type WfmQueueKind = "orders" | "orders_48h" | "stats" | "set";
export type WfmQueuePhase = "idle" | "running" | "cooldown" | "paused" | "done";

export interface QueueItemSpec {
  kind: WfmQueueKind;
  slug: string;
}

export interface QueueScopeProgress {
  scope: string;
  done: number;
  total: number;
}

export interface QueueOriginProgress {
  origin: string;
  done: number;
  total: number;
}

export interface WfmQueueStatusPayload {
  phase: WfmQueuePhase | string;
  paused: boolean;
  done: number;
  total: number;
  remaining: number;
  eta_secs: number;
  cooldown_secs: number;
  active_scope: string;
  current_slug: string | null;
  current_label: string | null;
  scopes: QueueScopeProgress[];
  origins: QueueOriginProgress[];
  queued_slugs: string[];
}

export interface WfmQueueUpdatedPayload {
  slugs: string[];
  scopes: string[];
  completed_origins: string[];
}
