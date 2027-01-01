import pkg from "../../package.json";
import { LocalBackend, formatErrorDetails } from "./backend";
import {
  DEFAULT_HOTKEY_SETTINGS,
  RELIC_HISTORY_KEY,
  applyDesktopHotkeys,
  checkDesktopUpdate,
  copyToClipboard,
  deletePpOcrModels,
  deleteStoredWfmToken,
  downloadPpOcrModels,
  formatHotkeyLabel,
  getOcrCapabilities,
  getStoredWfmToken,
  hideRelicOverlay,
  isTauri,
  listenDailyProgress,
  listenRelicScanHotkey,
  listenWatchAlert,
  listenWfmQueueStatus,
  listenWfmQueueUpdated,
  loadHotkeySettings,
  loadOverlaySettings,
  loadStoredJson,
  loadToastAlertSettings,
  notifyOs,
  playAlertChime,
  probeDesktopUpdate,
  pushStatusToast,
  saveHotkeySettings,
  saveOverlaySettings,
  saveStoredJson,
  saveToastAlertSettings,
  scanInventoryScreen,
  scanRelicConsoleScreen,
  scanRelicScreen,
  setStoredWfmToken,
  showRelicOverlay,
  type AvailableUpdateInfo,
} from "./desktop";
import { mergeInventoryEvaluation } from "./inventory";
import type { TabName } from "./modules";
import { getBundledReleaseNotes } from "./release-notes";
import { BACKFILL_STALE_SECS, isPriceMissingOrStale } from "./wfmQueue";
import type {
  CatalogLookupItemResponse,
  DailyProgressPayload,
  DailyResponse,
  HotkeySettings,
  InventoryItemResponse,
  OcrCapabilities,
  OcrModelDownloadProgress,
  OverlayPayload,
  OverlaySettings,
  QueueItemSpec,
  QueueScopeProgress,
  RelicEvaluateResponse,
  RelicHistoryEntry,
  StatusToastPayload,
  StatusToastTone,
  ToastAlertSettings,
  UserRelicEvaluateResponse,
  UserRelicResponse,
  WatchResponse,
  WfmEnrichedOrder,
  WfmOrder,
  WfmPresenceSettings,
  WfmPresenceSnapshot,
  WfmProfile,
  WfmQueueStatusPayload,
  WfmQueueUpdatedPayload,
  WfmUpdateOrderInput,
} from "./types";
import {
  WfmClientError,
  listenWfmPresence,
  wfmCloseOrder,
  wfmCreateOrder,
  wfmDeleteOrder,
  wfmFetchMyOrders,
  wfmGetMe,
  wfmPresenceStart,
  wfmPresenceStop,
  wfmUpdateOrder,
} from "./wfm";

export type { TabName };

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastMessage {
  id: number;
  text: string;
  kind: "info" | "error";
  details?: string;
  action?: ToastAction;
}

export interface LastErrorInfo {
  message: string;
  details: string;
  at: number;
}

const INVENTORY_THRESHOLDS_KEY = "warframe-eye.inventory-thresholds.v1";
const WFM_PRESENCE_SETTINGS_KEY = "warframe-eye.wfm-presence-settings.v1";
const LAST_SEEN_VERSION_KEY = "warframe-eye.last-seen-version.v1";

function loadWfmPresenceSettings(): WfmPresenceSettings {
  const raw = loadStoredJson<Partial<WfmPresenceSettings>>(WFM_PRESENCE_SETTINGS_KEY, {});
  return {
    enabled: Boolean(raw.enabled),
    status: raw.status === "online" ? "online" : "ingame",
  };
}

interface StoredInventoryThresholds {
  minPlat: number;
  minPlatPer100: number;
}

function loadInventoryThresholds(): StoredInventoryThresholds {
  const raw = loadStoredJson<Partial<StoredInventoryThresholds>>(INVENTORY_THRESHOLDS_KEY, {});
  const minPlat = Number(raw.minPlat);
  const minPlatPer100 = Number(raw.minPlatPer100);
  return {
    minPlat: Number.isFinite(minPlat) && minPlat >= 1 && minPlat <= 500 ? Math.round(minPlat) : 10,
    minPlatPer100:
      Number.isFinite(minPlatPer100) && minPlatPer100 >= 1 && minPlatPer100 <= 500
        ? Math.round(minPlatPer100)
        : 12,
  };
}

class AppStore {
  readonly client = new LocalBackend();

  bootstrapping = $state(true);
  activeTab = $state<TabName>("relics");

  catalogCount = $state(0);
  catalogSyncing = $state(false);
  catalogUpdatedAt = $state<number | null>(null);
  catalogError = $state<string | null>(null);

  watchRevision = $state(0);
  watchTriggeredCount = $state(0);
  setsRevision = $state(0);
  dailyRevision = $state(0);
  dailyProgress = $state<DailyProgressPayload | null>(null);

  wfmQueue = $state<WfmQueueStatusPayload>({
    phase: "idle",
    paused: false,
    done: 0,
    total: 0,
    remaining: 0,
    eta_secs: 0,
    cooldown_secs: 0,
    active_scope: "relics",
    current_slug: null,
    current_label: null,
    scopes: [],
    origins: [],
    queued_slugs: [],
  });
  wfmQueueDoneFlash = $state(false);
  wfmQueuedSlugs = $derived(new Set(this.wfmQueue.queued_slugs));

  overlaySettings = $state<OverlaySettings>(loadOverlaySettings());
  toastAlertSettings = $state<ToastAlertSettings>(loadToastAlertSettings());
  hotkeySettings = $state<HotkeySettings>(loadHotkeySettings());
  hotkeyWarnings = $state<string[]>([]);
  overlayVisible = $state(false);
  overlayPreviewPayload = $state<OverlayPayload | null>(null);
  statusToastPreviews = $state<StatusToastPayload[]>([]);

  ocrCapabilities = $state<OcrCapabilities | null>(null);
  lastOcrDebugPath = $state<string | null>(null);
  ocrModelDownloading = $state(false);
  ocrModelProgress = $state<OcrModelDownloadProgress | null>(null);

  relicScanning = $state(false);
  relicEvaluating = $state(false);
  lastRelicBatch = $state<RelicEvaluateResponse | null>(null);
  lastOcrSlots = $state<string[]>([]);
  relicHistory = $state<RelicHistoryEntry[]>(
    loadStoredJson<RelicHistoryEntry[]>(RELIC_HISTORY_KEY, []),
  );

  inventoryItems = $state<InventoryItemResponse[]>([]);
  inventoryUnmatched = $state<string[]>([]);
  inventoryScanning = $state(false);
  inventoryEvaluating = $state(false);
  inventoryPriceProgress = $state<{ done: number; total: number } | null>(null);
  inventoryLastEvaluatedAt = $state<number | null>(null);
  inventoryMinPlat = $state(loadInventoryThresholds().minPlat);
  inventoryMinPlatPer100 = $state(loadInventoryThresholds().minPlatPer100);

  userRelics = $state<UserRelicResponse[]>([]);
  userRelicsUnmatched = $state<string[]>([]);
  userRelicsScanning = $state(false);
  userRelicsEvaluating = $state(false);
  userRelicsPriceProgress = $state<{ done: number; total: number } | null>(null);
  userRelicsLastEvaluatedAt = $state<number | null>(null);
  userRelicsDropTablesCount = $state(0);
  selectedUserRelicSlug = $state<string | null>(null);

  wfmProfile = $state<WfmProfile | null>(null);
  wfmOrders = $state<WfmEnrichedOrder[]>([]);
  wfmLoading = $state(false);
  wfmConnecting = $state(false);
  wfmMutatingId = $state<string | null>(null);
  wfmError = $state<string | null>(null);
  wfmUpdatedAt = $state<number | null>(null);

  wfmPresenceSettings = $state<WfmPresenceSettings>(loadWfmPresenceSettings());
  wfmPresence = $state<WfmPresenceSnapshot>({
    active: false,
    connected: false,
    status: "ingame",
    error: null,
  });

  availableUpdate = $state<AvailableUpdateInfo | null>(null);
  checkingUpdate = $state(false);
  installingUpdate = $state(false);
  updateConfirmOpen = $state(false);
  updateProgress = $state<number | null>(null);
  updateStage = $state<"" | "downloading" | "installing">("");
  whatsNewOpen = $state(false);
  readonly releaseNotes = getBundledReleaseNotes();

  toasts = $state<ToastMessage[]>([]);
  lastError = $state<LastErrorInfo | null>(null);

  private wfmToken: string | null = null;
  private toastSeq = 0;
  private hotkeyCleanup: (() => void) | null = null;
  private wfmPresenceCleanup: (() => void) | null = null;
  private watchAlertCleanup: (() => void) | null = null;
  private dailyProgressCleanup: (() => void) | null = null;
  private wfmQueueStatusCleanup: (() => void) | null = null;
  private wfmQueueUpdatedCleanup: (() => void) | null = null;
  private wfmQueueDoneTimer: ReturnType<typeof setTimeout> | null = null;
  private overlayHideTimer: ReturnType<typeof setTimeout> | null = null;
  private updatePollTimer: ReturnType<typeof setInterval> | null = null;

  pushToast(
    text: string,
    kind: "info" | "error" = "info",
    details?: string,
    action?: ToastAction,
    ttlMs?: number,
  ): void {
    const id = ++this.toastSeq;
    const resolvedDetails = kind === "error" ? details || text : details;
    if (kind === "error" && resolvedDetails) {
      this.lastError = {
        message: text,
        details: resolvedDetails,
        at: Date.now(),
      };
    }
    this.toasts = [...this.toasts, { id, text, kind, details: resolvedDetails, action }];
    const ttl = ttlMs ?? (kind === "error" ? 10000 : action ? 6500 : 3400);
    setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, ttl);
  }

  dismissToast(id: number): void {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  clearLastError(): void {
    this.lastError = null;
  }

  async copyErrorText(text: string): Promise<void> {
    try {
      await copyToClipboard(text);
      this.pushToast("Текст ошибки скопирован в буфер.");
    } catch {
      this.pushToast("Не удалось скопировать ошибку.", "error");
    }
  }

  async copyWhisper(text: string, label = "Команда /w"): Promise<void> {
    try {
      await copyToClipboard(text);
      this.pushToast(`${label} скопирована.`);
    } catch {
      this.pushToast("Не удалось скопировать в буфер обмена.", "error");
    }
  }

  listKey(name: string): string {
    return `warframe-eye.list.${name}.v1`;
  }

  async bootstrap(): Promise<void> {
    this.bootstrapping = true;
    try {
      this.ocrCapabilities = await getOcrCapabilities();
      try {
        this.hotkeyWarnings = await applyDesktopHotkeys(this.hotkeySettings);
      } catch {
        // Keep defaults if registering custom hotkeys fails at startup.
      }
      this.hotkeyCleanup?.();
      this.hotkeyCleanup = await listenRelicScanHotkey(
        () => {
          void this.handleScanHotkey();
        },
        () => {
          this.overlayVisible = false;
          this.overlayPreviewPayload = null;
        },
        () => {
          void this.triggerInventoryScan();
        },
        () => {
          void this.triggerUserRelicsScan();
        },
      );
      this.wfmPresenceCleanup?.();
      this.wfmPresenceCleanup = await listenWfmPresence((snapshot) => {
        this.wfmPresence = snapshot;
      });
      this.watchAlertCleanup?.();
      this.watchAlertCleanup = await listenWatchAlert((watch) => {
        this.watchRevision++;
        const message = `${watch.label} · ${watch.price} пл. · ${watch.seller ?? ""}`;
        if (this.toastAlertSettings.soundEnabled) {
          playAlertChime();
        }
        this.pushToast(message);
        if (this.toastAlertSettings.overlayEnabled) {
          void this.emitStatusOverlay(`watch-${watch.id}`, "success", "Желаемое", message, 8);
        }
        if (this.toastAlertSettings.osNotificationEnabled) {
          void notifyOs("Желаемое · цена найдена", message);
        }
      });
      this.dailyProgressCleanup?.();
      this.dailyProgressCleanup = await listenDailyProgress((progress) => {
        this.dailyProgress = progress.done >= progress.total ? null : progress;
      });
      this.wfmQueueStatusCleanup?.();
      this.wfmQueueStatusCleanup = await listenWfmQueueStatus((payload) => {
        this.handleQueueStatus(payload);
      });
      this.wfmQueueUpdatedCleanup?.();
      this.wfmQueueUpdatedCleanup = await listenWfmQueueUpdated((payload) => {
        void this.handleQueueUpdated(payload);
      });
      if (isTauri()) {
        try {
          this.wfmQueue = await this.client.wfmQueueStatus();
        } catch {
          // Keep default idle snapshot.
        }
      }

      await this.syncCatalog(false);
      await Promise.all([
        this.refreshInventory(),
        this.refreshUserRelics(),
        this.initWfmSession(),
      ]);

      this.checkWhatsNewAfterUpdate();
      void this.checkForAppUpdate(true);
      if (!this.updatePollTimer && isTauri()) {
        this.updatePollTimer = setInterval(() => {
          void this.checkForAppUpdate(true);
        }, 30 * 60 * 1000);
      }
    } catch (error) {
      this.handleError(error, "bootstrap");
    } finally {
      this.bootstrapping = false;
    }
  }

  async syncCatalog(force = false): Promise<void> {
    if (this.catalogSyncing) return;
    this.catalogSyncing = true;
    this.catalogError = null;
    try {
      const res = await this.client.catalogSync(force);
      this.catalogCount = res.count;
      this.catalogUpdatedAt = res.updated_at;
      if (force) {
        this.pushToast(`Каталог WFM обновлён (${res.count} предм.).`);
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось синхронизировать каталог WFM.";
      this.catalogError = msg;
      if (force) {
        this.handleError(error, "syncCatalog");
      }
    } finally {
      this.catalogSyncing = false;
    }
  }

  updateToastAlertSettings(patch: Partial<ToastAlertSettings>): void {
    this.toastAlertSettings = { ...this.toastAlertSettings, ...patch };
    saveToastAlertSettings(this.toastAlertSettings);
  }

  updateOverlaySettings(patch: Partial<OverlaySettings>): void {
    this.overlaySettings = { ...this.overlaySettings, ...patch };
    saveOverlaySettings(this.overlaySettings);
    if (!this.overlaySettings.enabled && this.overlayVisible) {
      void this.hideOverlay();
    }
  }

  toggleOverlayArmed(): void {
    const next = !this.overlaySettings.enabled;
    this.updateOverlaySettings({ enabled: next });
    this.pushToast(next ? "Оверлей реликвий включён (F9)." : "Оверлей реликвий отключён.");
  }

  private async handleScanHotkey(): Promise<void> {
    if (!this.overlaySettings.enabled) return;
    if (this.overlayVisible) {
      await this.hideOverlay();
      return;
    }
    await this.triggerRelicScan();
  }

  async emitStatusOverlay(
    tag: string,
    tone: StatusToastTone,
    title: string,
    body: string,
    durationSeconds = 4,
  ): Promise<void> {
    const payload: StatusToastPayload = {
      kind: "status",
      tag,
      tone,
      title,
      body,
      corner: this.toastAlertSettings.corner,
      durationSeconds,
    };
    if (isTauri()) {
      try {
        await pushStatusToast(payload);
      } catch {
        // Ignore overlay window error; fallback toast still shown inside app.
      }
    } else {
      const filtered = this.statusToastPreviews.filter((item) => item.tag !== tag);
      this.statusToastPreviews = [payload, ...filtered].slice(0, 3);
      setTimeout(() => {
        this.statusToastPreviews = this.statusToastPreviews.filter((item) => item !== payload);
      }, Math.max(1, durationSeconds) * 1000);
    }
  }

  async testNotificationOverlay(): Promise<void> {
    if (this.toastAlertSettings.soundEnabled) {
      playAlertChime();
    }
    const title = "Warframe Eye · Проверка";
    const body = "Мистическая Зарядка · 350 пл. · TennoTrader";
    if (this.toastAlertSettings.overlayEnabled) {
      await this.emitStatusOverlay("test", "success", title, body, this.toastAlertSettings.durationSeconds);
    }
    if (this.toastAlertSettings.osNotificationEnabled) {
      void notifyOs(title, body);
    }
  }

  async triggerRelicScan(): Promise<void> {
    if (this.relicScanning) return;
    this.relicScanning = true;
    void this.emitStatusOverlay("f9", "info", "Реликвии · F9", "Сканирование экрана…", 6);
    try {
      const scan = await scanRelicScreen(
        this.overlaySettings.ocrLanguage,
        this.overlaySettings.ocrEngine,
        this.overlaySettings.ocrDebugDump,
      );
      this.lastOcrSlots = scan.slots;
      if (scan.debug_path) {
        this.lastOcrDebugPath = scan.debug_path;
      }
      if (scan.warning) {
        this.pushToast(scan.warning, "error");
        void this.emitStatusOverlay("f9", "error", "Реликвии · F9", scan.warning, 5);
        return;
      }
      if (scan.slots.length === 0) {
        const msg = "На экране не найдены названия наград реликвий.";
        this.pushToast(msg, "error");
        void this.emitStatusOverlay("f9", "error", "Реликвии · F9", msg, 5);
        return;
      }
      const batch = await this.evaluateRelicNames(scan.slots, "ocr", true);
      if (!batch) {
        void this.emitStatusOverlay(
          "f9",
          "error",
          "Реликвии · F9",
          "Не удалось получить цены Warframe Market.",
          5,
        );
        return;
      }
      const matched = batch.rewards.filter((r) => r.matched);
      if (matched.length === 0) {
        void this.emitStatusOverlay(
          "f9",
          "error",
          "Реликвии · F9",
          `Текст считан (${scan.slots.length}), но совпадений в каталоге нет.`,
          5,
        );
        return;
      }
      const best =
        matched.find((r) => r.best_platinum) ??
        matched.find((r) => !r.is_forma) ??
        matched[0];
      const bestText =
        best && !best.is_forma && best.platinum !== null
          ? ` · лучшее: ${best.russian_name || best.name} (${best.platinum} пл.)`
          : "";
      void this.emitStatusOverlay(
        "f9",
        "success",
        "Реликвии · F9",
        `Распознано ${matched.length}/${batch.rewards.length}${bestText}`,
        4,
      );
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Ошибка сканирования реликвий";
      void this.emitStatusOverlay("f9", "error", "Реликвии · F9", msg, 5);
      this.handleError(error, "triggerRelicScan");
    } finally {
      this.relicScanning = false;
    }
  }

  async evaluateRelicNames(
    queries: string[],
    source: "ocr" | "manual" | "preview" = "manual",
    displayOverlay = false,
  ): Promise<RelicEvaluateResponse | null> {
    const clean = queries.map((q) => q.trim()).filter(Boolean).slice(0, 4);
    if (clean.length === 0) return null;
    this.relicEvaluating = true;
    try {
      const batch = await this.client.evaluateRelics(clean, true);
      this.lastRelicBatch = batch;
      const entryId = Date.now();
      const entry: RelicHistoryEntry = {
        id: entryId,
        evaluated_at: batch.evaluated_at,
        source,
        rewards: batch.rewards,
      };
      this.relicHistory = [entry, ...this.relicHistory].slice(0, 20);
      saveStoredJson(RELIC_HISTORY_KEY, this.relicHistory);
      if (displayOverlay && this.overlaySettings.enabled) {
        await this.presentOverlay({
          rewards: batch.rewards,
          evaluated_at: batch.evaluated_at,
          position: this.overlaySettings.position,
          autoHideSeconds: this.overlaySettings.autoHideSeconds,
          source,
        });
      }
      return batch;
    } catch (error) {
      this.handleError(error, "evaluateRelicNames");
      return null;
    } finally {
      this.relicEvaluating = false;
    }
  }

  async previewOverlay(): Promise<void> {
    const payload: OverlayPayload = this.lastRelicBatch
      ? {
          rewards: this.lastRelicBatch.rewards,
          evaluated_at: this.lastRelicBatch.evaluated_at,
          position: this.overlaySettings.position,
          autoHideSeconds: this.overlaySettings.autoHideSeconds,
          source: "preview",
        }
      : {
          rewards: [
            {
              query: "Mesa Prime Systems Blueprint",
              matched: true,
              is_forma: false,
              slug: "mesa_prime_systems_blueprint",
              name: "Mesa Prime Systems Blueprint",
              russian_name: "Меса Прайм: Система",
              item_url: "",
              platinum: 42,
              price_source: "cache",
              ducats: 100,
              plat_per_100_ducats: 42.0,
              vaulted: true,
              confidence: 1,
              best_platinum: true,
              best_ducats: true,
            },
            {
              query: "Wisp Prime Chassis Blueprint",
              matched: true,
              is_forma: false,
              slug: "wisp_prime_chassis_blueprint",
              name: "Wisp Prime Chassis Blueprint",
              russian_name: "Висп Прайм: Каркас",
              item_url: "",
              platinum: 24,
              price_source: "live",
              ducats: 45,
              plat_per_100_ducats: 53.3,
              vaulted: false,
              confidence: 1,
              best_platinum: false,
              best_ducats: false,
            },
            {
              query: "Lex Prime Barrel",
              matched: true,
              is_forma: false,
              slug: "lex_prime_barrel",
              name: "Lex Prime Barrel",
              russian_name: "Лекс Прайм: Ствол",
              item_url: "",
              platinum: 4,
              price_source: "stats_48h",
              ducats: 15,
              plat_per_100_ducats: 26.7,
              vaulted: false,
              confidence: 1,
              best_platinum: false,
              best_ducats: false,
            },
            {
              query: "Forma Blueprint",
              matched: true,
              is_forma: true,
              slug: "forma_blueprint",
              name: "Forma Blueprint",
              russian_name: "Чертёж: Форма",
              item_url: "",
              platinum: 0,
              price_source: "forma",
              ducats: 0,
              plat_per_100_ducats: null,
              vaulted: false,
              confidence: 1,
              best_platinum: false,
              best_ducats: false,
            },
          ],
          evaluated_at: Math.floor(Date.now() / 1000),
          position: this.overlaySettings.position,
          autoHideSeconds: this.overlaySettings.autoHideSeconds,
          source: "preview",
        };
    await this.presentOverlay(payload);
  }

  private async presentOverlay(payload: OverlayPayload): Promise<void> {
    this.overlayVisible = true;
    if (this.overlayHideTimer) {
      clearTimeout(this.overlayHideTimer);
      this.overlayHideTimer = null;
    }
    if (isTauri()) {
      await showRelicOverlay(payload);
    } else {
      this.overlayPreviewPayload = payload;
    }
    if (payload.autoHideSeconds > 0) {
      this.overlayHideTimer = setTimeout(() => {
        void this.hideOverlay();
      }, payload.autoHideSeconds * 1000);
    }
  }

  async hideOverlay(): Promise<void> {
    if (this.overlayHideTimer) {
      clearTimeout(this.overlayHideTimer);
      this.overlayHideTimer = null;
    }
    this.overlayVisible = false;
    this.overlayPreviewPayload = null;
    await hideRelicOverlay();
  }

  clearRelicHistory(): void {
    this.relicHistory = [];
    saveStoredJson(RELIC_HISTORY_KEY, []);
  }

  async downloadPpOcr(): Promise<void> {
    if (this.ocrModelDownloading) return;
    this.ocrModelDownloading = true;
    this.ocrModelProgress = null;
    try {
      const caps = await downloadPpOcrModels((progress) => {
        this.ocrModelProgress = progress;
      });
      this.ocrCapabilities = caps;
      if (caps.ppocr_installed) {
        this.updateOverlaySettings({ ocrEngine: "ppocr" });
        this.pushToast("Модели PP-OCRv5 скачаны и активированы.");
      }
    } catch (error) {
      this.handleError(error, "downloadPpOcr");
    } finally {
      this.ocrModelDownloading = false;
      this.ocrModelProgress = null;
    }
  }

  async deletePpOcr(): Promise<void> {
    if (this.ocrModelDownloading) return;
    try {
      const caps = await deletePpOcrModels();
      this.ocrCapabilities = caps;
      if (this.overlaySettings.ocrEngine === "ppocr") {
        this.updateOverlaySettings({ ocrEngine: "windows" });
      }
      this.pushToast("Модели PP-OCRv5 удалены.");
    } catch (error) {
      this.handleError(error, "deletePpOcr");
    }
  }

  async updateHotkeySettings(patch: Partial<HotkeySettings>): Promise<boolean> {
    const next: HotkeySettings = { ...this.hotkeySettings, ...patch };
    try {
      const warnings = await applyDesktopHotkeys(next);
      this.hotkeySettings = next;
      saveHotkeySettings(next);
      this.hotkeyWarnings = warnings;
      if (warnings.length > 0) {
        this.pushToast(warnings[0], "error");
      } else {
        this.pushToast("Горячие клавиши обновлены.");
      }
      return true;
    } catch (error) {
      this.handleError(error, "updateHotkeySettings");
      return false;
    }
  }

  async resetHotkeySettings(): Promise<void> {
    await this.updateHotkeySettings({ ...DEFAULT_HOTKEY_SETTINGS });
  }

  // ---- WFM Queue & Auto-backfill ----

  scopeProgress(scope: string): QueueScopeProgress | null {
    return this.wfmQueue.scopes.find((s) => s.scope === scope && s.done < s.total) ?? null;
  }

  async setActiveQueueScope(scope: string): Promise<void> {
    if (!isTauri()) return;
    try {
      this.wfmQueue = await this.client.wfmQueueSetActiveScope(scope);
    } catch {
      // Ignore transient errors.
    }
  }

  async toggleQueuePaused(): Promise<void> {
    if (!isTauri()) return;
    try {
      this.wfmQueue = await this.client.wfmQueueSetPaused(!this.wfmQueue.paused);
    } catch (error) {
      this.handleError(error, "toggleQueuePaused");
    }
  }

  async clearWfmQueue(onlyLow = false): Promise<void> {
    if (!isTauri()) return;
    try {
      this.wfmQueue = await this.client.wfmQueueClear(onlyLow);
      this.wfmQueueDoneFlash = false;
    } catch (error) {
      this.handleError(error, "clearWfmQueue");
    }
  }

  async enqueueBackfill(scope: string, specs: QueueItemSpec[]): Promise<void> {
    if (!isTauri() || specs.length === 0) return;
    try {
      this.wfmQueue = await this.client.wfmQueueEnqueue(specs, {
        scope,
        priority: "low",
        ttlSecs: BACKFILL_STALE_SECS,
      });
    } catch {
      // Non-fatal background enqueue.
    }
  }

  async enqueueManualRefresh(
    scope: string,
    specs: QueueItemSpec[],
    options?: { origin?: string | null; ttlSecs?: number },
  ): Promise<void> {
    if (!isTauri() || specs.length === 0) return;
    try {
      this.wfmQueue = await this.client.wfmQueueEnqueue(specs, {
        scope,
        priority: "normal",
        origin: options?.origin ?? null,
        ttlSecs: options?.ttlSecs ?? 0,
      });
    } catch (error) {
      this.handleError(error, "enqueueManualRefresh");
    }
  }

  private handleQueueStatus(payload: WfmQueueStatusPayload): void {
    this.wfmQueue = payload;
    const invScope = payload.scopes.find((s) => s.scope === "inventory" && s.done < s.total);
    this.inventoryPriceProgress = invScope ? { done: invScope.done, total: invScope.total } : null;
    const relScope = payload.scopes.find((s) => s.scope === "relics" && s.done < s.total);
    this.userRelicsPriceProgress = relScope ? { done: relScope.done, total: relScope.total } : null;

    if (payload.phase === "done") {
      if (this.wfmQueueDoneTimer) clearTimeout(this.wfmQueueDoneTimer);
      this.wfmQueueDoneFlash = true;
      this.wfmQueueDoneTimer = setTimeout(() => {
        this.wfmQueueDoneFlash = false;
        if (this.wfmQueue.phase === "done" && this.wfmQueue.remaining === 0) {
          this.wfmQueue = { ...this.wfmQueue, phase: "idle", done: 0, total: 0, scopes: [], origins: [] };
        }
      }, 2800);
    } else if (payload.remaining > 0) {
      if (this.wfmQueueDoneTimer) {
        clearTimeout(this.wfmQueueDoneTimer);
        this.wfmQueueDoneTimer = null;
      }
      this.wfmQueueDoneFlash = false;
    }

    // In-game toast overlay updates ONLY for hotkey-triggered scans (F9/F10/F11).
    if ((this.relicScanning || this.relicEvaluating) && payload.cooldown_secs > 0) {
      const f9Key = formatHotkeyLabel(this.hotkeySettings.scanRelics);
      void this.emitStatusOverlay(
        "f9",
        "info",
        `Реликвии · ${f9Key}`,
        `Лимит WFM · ожидание ${payload.cooldown_secs} с…`,
        6,
      );
    }

    const f10Orig = payload.origins.find((o) => o.origin === "f10" && o.done < o.total);
    if (f10Orig) {
      const f10Key = formatHotkeyLabel(this.hotkeySettings.scanInventory);
      const body =
        payload.cooldown_secs > 0
          ? `Лимит WFM · пауза ${payload.cooldown_secs} с (${f10Orig.done}/${f10Orig.total})`
          : `Загрузка цен с WFM: ${f10Orig.done}/${f10Orig.total}…`;
      void this.emitStatusOverlay("f10", "info", `Инвентарь · ${f10Key}`, body, 8);
    }

    const f11Orig = payload.origins.find((o) => o.origin === "f11" && o.done < o.total);
    if (f11Orig) {
      const f11Key = formatHotkeyLabel(this.hotkeySettings.scanUserRelics);
      const body =
        payload.cooldown_secs > 0
          ? `Лимит WFM · пауза ${payload.cooldown_secs} с (${f11Orig.done}/${f11Orig.total})`
          : `Загрузка цен реликвий: ${f11Orig.done}/${f11Orig.total}…`;
      void this.emitStatusOverlay("f11", "info", `Мои реликвии · ${f11Key}`, body, 8);
    }
  }

  private async handleQueueUpdated(payload: WfmQueueUpdatedPayload): Promise<void> {
    const scopeSet = new Set(payload.scopes);
    const tasks: Promise<unknown>[] = [];

    if (scopeSet.has("inventory")) {
      tasks.push(this.refreshInventory());
    }
    if (scopeSet.has("relics")) {
      tasks.push(this.refreshUserRelics());
    }
    if (scopeSet.has("portfolio")) {
      tasks.push(this.reenrichCachedWfmOrders());
    }
    if (scopeSet.has("sets")) {
      this.setsRevision++;
    }
    if (scopeSet.has("daily")) {
      this.dailyRevision++;
    }
    if (scopeSet.has("watch")) {
      this.watchRevision++;
    }

    if (tasks.length > 0) {
      await Promise.all(tasks);
    }

    for (const completed of payload.completed_origins) {
      if (completed === "f10") {
        const f10Key = formatHotkeyLabel(this.hotkeySettings.scanInventory);
        const sellPlat = this.inventoryItems.filter(
          (it) =>
            it.platinum !== null &&
            (it.platinum >= this.inventoryMinPlat ||
              (it.plat_per_100_ducats !== null &&
                it.plat_per_100_ducats >= this.inventoryMinPlatPer100)),
        );
        const sellSum = sellPlat.reduce((acc, it) => acc + (it.platinum ?? 0) * (it.quantity || 1), 0);
        const sellPart = sellPlat.length > 0 ? ` · за пл.: ${sellPlat.length} (${sellSum} пл.)` : "";
        void this.emitStatusOverlay(
          "f10",
          "success",
          `Инвентарь · ${f10Key}`,
          `Цены обновлены (${this.inventoryItems.length} поз.)${sellPart}`,
          5,
        );
      } else if (completed === "f11") {
        const f11Key = formatHotkeyLabel(this.hotkeySettings.scanUserRelics);
        const sorted = [...this.userRelics].sort(
          (a, b) =>
            (b.ev_radiant ?? b.ev_intact ?? b.sealed_plat ?? -1) -
            (a.ev_radiant ?? a.ev_intact ?? a.sealed_plat ?? -1),
        );
        const best = sorted[0];
        const bestVal = best ? (best.ev_radiant ?? best.ev_intact ?? best.sealed_plat) : null;
        const bestLabel =
          best && bestVal !== null ? ` · топ: ${best.tier} ${best.code} (${bestVal} пл.)` : "";
        void this.emitStatusOverlay(
          "f11",
          "success",
          `Мои реликвии · ${f11Key}`,
          `Оценено ${this.userRelics.length} рел.${bestLabel}`,
          5,
        );
      }
    }
  }

  private collectRelicSpecs(relics: UserRelicResponse[], onlyStale: boolean): QueueItemSpec[] {
    const specs: QueueItemSpec[] = [];
    const seen = new Set<string>();
    for (const relic of relics) {
      if (relic.slug && (!onlyStale || isPriceMissingOrStale(relic.sealed_updated_at))) {
        if (!seen.has(relic.slug)) {
          seen.add(relic.slug);
          specs.push({ kind: "orders_48h", slug: relic.slug });
        }
      }
      for (const drop of relic.rewards) {
        if (drop.is_forma || !drop.slug) continue;
        if (!onlyStale || isPriceMissingOrStale(drop.price_updated_at)) {
          if (!seen.has(drop.slug)) {
            seen.add(drop.slug);
            specs.push({ kind: "orders_48h", slug: drop.slug });
          }
        }
      }
    }
    return specs;
  }

  backfillUserRelicsIfNeeded(): void {
    const specs = this.collectRelicSpecs(this.userRelics, true);
    if (specs.length > 0) {
      void this.enqueueBackfill("relics", specs);
    }
  }

  backfillInventoryIfNeeded(): void {
    const specs: QueueItemSpec[] = this.inventoryItems
      .filter((it) => it.slug && isPriceMissingOrStale(it.price_updated_at))
      .map((it) => ({ kind: "orders_48h", slug: it.slug }));
    if (specs.length > 0) {
      void this.enqueueBackfill("inventory", specs);
    }
  }

  backfillPortfolioIfNeeded(force = false): void {
    const seen = new Set<string>();
    const specs: QueueItemSpec[] = [];
    for (const order of this.wfmOrders) {
      if (!order.slug || seen.has(order.slug)) continue;
      if (force || isPriceMissingOrStale(order.price_updated_at)) {
        seen.add(order.slug);
        specs.push({ kind: "orders", slug: order.slug });
      }
    }
    if (specs.length === 0) return;
    if (force) {
      void this.enqueueManualRefresh("portfolio", specs, { ttlSecs: 180 });
    } else {
      void this.enqueueBackfill("portfolio", specs);
    }
  }

  backfillWatchlist(watches: WatchResponse[], force = false): void {
    const specs: QueueItemSpec[] = [];
    const seen = new Set<string>();
    for (const w of watches) {
      if (!w.enabled || !w.slug || seen.has(w.slug)) continue;
      if (force || isPriceMissingOrStale(w.price_updated_at)) {
        seen.add(w.slug);
        specs.push({ kind: "orders", slug: w.slug });
      }
    }
    if (specs.length === 0) return;
    if (force) {
      void this.enqueueManualRefresh("watch", specs, { ttlSecs: 0 });
    } else {
      void this.enqueueBackfill("watch", specs);
    }
  }

  enqueueDailySubtab(
    subtab: "syndicates" | "vosfor" | "aya",
    data: DailyResponse,
    force = false,
  ): void {
    const specs: QueueItemSpec[] = [];
    const seen = new Set<string>();

    if (subtab === "syndicates") {
      for (const item of data.standing) {
        if (!item.slug || seen.has(item.slug)) continue;
        if (force || isPriceMissingOrStale(item.price_updated_at)) {
          seen.add(item.slug);
          specs.push({ kind: "stats", slug: item.slug });
        }
      }
    } else if (subtab === "vosfor") {
      for (const pack of data.packs) {
        const list = force ? pack.all_slugs : pack.backfill_slugs;
        for (const slug of list) {
          if (!slug || seen.has(slug)) continue;
          seen.add(slug);
          specs.push({ kind: "stats", slug });
        }
      }
    } else if (subtab === "aya") {
      for (const relic of data.aya) {
        if (relic.slug && !seen.has(relic.slug)) {
          if (force || isPriceMissingOrStale(relic.price_updated_at)) {
            seen.add(relic.slug);
            specs.push({ kind: "orders_48h", slug: relic.slug });
          }
        }
        for (const drop of relic.drops) {
          if (drop.is_forma || !drop.slug || seen.has(drop.slug)) continue;
          if (force || isPriceMissingOrStale(drop.price_updated_at)) {
            seen.add(drop.slug);
            specs.push({ kind: "orders_48h", slug: drop.slug });
          }
        }
      }
    }

    if (specs.length === 0) return;
    if (force) {
      void this.enqueueManualRefresh("daily", specs, { ttlSecs: 0 });
    } else {
      void this.enqueueBackfill("daily", specs);
    }
  }

  // ---- User Relics (F11) ----

  async refreshUserRelics(): Promise<void> {
    try {
      const res = await this.client.userRelics();
      this.userRelics = res.relics;
      this.userRelicsLastEvaluatedAt = res.evaluated_at > 0 ? res.evaluated_at : null;
      this.userRelicsDropTablesCount = res.drop_tables_count ?? 0;
      if (
        this.selectedUserRelicSlug &&
        !this.userRelics.some((r) => r.slug === this.selectedUserRelicSlug)
      ) {
        this.selectedUserRelicSlug = this.userRelics[0]?.slug ?? null;
      } else if (!this.selectedUserRelicSlug && this.userRelics.length > 0) {
        this.selectedUserRelicSlug = this.userRelics[0].slug;
      }
    } catch {
      // Keep current state if offline or syncing.
    }
  }

  async evaluateUserRelicQueries(
    queries: string[],
    options?: { merge?: boolean; forceRefresh?: boolean; origin?: string },
  ): Promise<UserRelicEvaluateResponse | null> {
    const clean = queries.map((q) => q.trim()).filter(Boolean).slice(0, 120);
    if (clean.length === 0) return null;
    this.userRelicsEvaluating = true;
    try {
      const res = await this.client.evaluateUserRelics(clean, {
        persist: true,
        replace: !(options?.merge ?? true),
        liveFetch: false,
      });

      if (options?.merge ?? true) {
        const bySlug = new Map<string, UserRelicResponse>();
        for (const existing of this.userRelics) {
          bySlug.set(existing.slug, existing);
        }
        for (const fresh of res.relics) {
          bySlug.set(fresh.slug, fresh);
        }
        this.userRelics = Array.from(bySlug.values()).sort(
          (a, b) =>
            (b.ev_radiant ?? b.ev_intact ?? b.sealed_plat ?? -1) -
              (a.ev_radiant ?? a.ev_intact ?? a.sealed_plat ?? -1) ||
            a.tier.localeCompare(b.tier) ||
            a.code.localeCompare(b.code),
        );
      } else {
        this.userRelics = res.relics;
      }
      this.userRelicsUnmatched = res.unmatched;
      this.userRelicsLastEvaluatedAt = res.evaluated_at;
      if (res.relics.length > 0 && !this.selectedUserRelicSlug) {
        this.selectedUserRelicSlug = res.relics[0].slug;
      }

      const specs = this.collectRelicSpecs(res.relics, !options?.forceRefresh);
      if (specs.length > 0) {
        await this.enqueueManualRefresh("relics", specs, {
          origin: options?.origin ?? null,
          ttlSecs: options?.forceRefresh ? 0 : 600,
        });
      }
      return res;
    } catch (error) {
      this.handleError(error, "evaluateUserRelicQueries");
      return null;
    } finally {
      this.userRelicsEvaluating = false;
    }
  }

  async refreshUserRelicPrices(): Promise<void> {
    if (this.userRelicsEvaluating || this.userRelics.length === 0) return;
    const specs = this.collectRelicSpecs(this.userRelics, false);
    if (specs.length === 0) return;
    await this.enqueueManualRefresh("relics", specs, { ttlSecs: 0 });
  }

  async triggerUserRelicsScan(): Promise<void> {
    if (this.userRelicsScanning) return;
    this.userRelicsScanning = true;
    const keyLabel = formatHotkeyLabel(this.hotkeySettings.scanUserRelics);
    const toastTitle = `Мои реликвии · ${keyLabel}`;
    void this.emitStatusOverlay("f11", "info", toastTitle, "Сканирование консоли реликвий…", 6);
    try {
      const scan = await scanRelicConsoleScreen(
        this.overlaySettings.ocrLanguage,
        this.overlaySettings.ocrEngine,
        this.overlaySettings.ocrDebugDump,
      );
      if (scan.debug_path) {
        this.lastOcrDebugPath = scan.debug_path;
      }
      if (scan.warning) {
        this.pushToast(scan.warning, "error");
        void this.emitStatusOverlay("f11", "error", toastTitle, scan.warning, 5);
        return;
      }
      if (scan.slots.length === 0) {
        const msg = "На экране консоли не найдены названия реликвий.";
        this.pushToast(msg, "error");
        void this.emitStatusOverlay("f11", "error", toastTitle, msg, 5);
        return;
      }
      const res = await this.evaluateUserRelicQueries(scan.slots, {
        merge: true,
        origin: "f11",
      });
      if (!res) {
        void this.emitStatusOverlay("f11", "error", toastTitle, "Ошибка оценки реликвий.", 5);
        return;
      }
      if (res.relics.length === 0) {
        void this.emitStatusOverlay(
          "f11",
          "error",
          toastTitle,
          "Текст считан, но Прайм-реликвии не распознаны.",
          5,
        );
        return;
      }
      const f11Queued = this.wfmQueue.origins.find((o) => o.origin === "f11" && o.done < o.total);
      if (f11Queued) {
        void this.emitStatusOverlay(
          "f11",
          "info",
          toastTitle,
          `Распознано ${res.relics.length} рел. · загрузка цен ${f11Queued.done}/${f11Queued.total}…`,
          8,
        );
      } else {
        const best = res.relics[0];
        const bestVal = best.ev_radiant ?? best.ev_intact ?? best.sealed_plat;
        const bestLabel = bestVal !== null ? ` · топ: ${best.tier} ${best.code} (${bestVal} пл.)` : "";
        void this.emitStatusOverlay(
          "f11",
          "success",
          toastTitle,
          `Распознано ${res.relics.length} рел.${bestLabel}`,
          5,
        );
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Ошибка сканирования реликвий";
      void this.emitStatusOverlay("f11", "error", toastTitle, msg, 5);
      this.handleError(error, "triggerUserRelicsScan");
    } finally {
      this.userRelicsScanning = false;
    }
  }

  async removeUserRelic(slug: string): Promise<void> {
    try {
      await this.client.deleteUserRelic(slug);
      this.userRelics = this.userRelics.filter((r) => r.slug !== slug);
      if (this.selectedUserRelicSlug === slug) {
        this.selectedUserRelicSlug = this.userRelics[0]?.slug ?? null;
      }
    } catch (error) {
      this.handleError(error, "removeUserRelic");
    }
  }

  async clearAllUserRelics(): Promise<void> {
    try {
      await this.client.clearUserRelics();
      this.userRelics = [];
      this.userRelicsUnmatched = [];
      this.selectedUserRelicSlug = null;
      this.pushToast("Список реликвий очищен.");
    } catch (error) {
      this.handleError(error, "clearAllUserRelics");
    }
  }

  // ---- Inventory (F10) ----

  saveInventoryThresholds(): void {
    this.inventoryMinPlat = Math.max(1, Math.min(500, Math.round(Number(this.inventoryMinPlat) || 10)));
    this.inventoryMinPlatPer100 = Math.max(
      1,
      Math.min(500, Math.round(Number(this.inventoryMinPlatPer100) || 12)),
    );
    saveStoredJson<StoredInventoryThresholds>(INVENTORY_THRESHOLDS_KEY, {
      minPlat: this.inventoryMinPlat,
      minPlatPer100: this.inventoryMinPlatPer100,
    });
  }

  async refreshInventory(): Promise<void> {
    try {
      const res = await this.client.inventory();
      this.inventoryItems = res.items;
      this.inventoryLastEvaluatedAt = res.evaluated_at > 0 ? res.evaluated_at : null;
    } catch {
      // Keep current list on transient errors.
    }
  }

  async triggerInventoryScan(): Promise<void> {
    if (this.inventoryScanning) return;
    this.inventoryScanning = true;
    const keyLabel = formatHotkeyLabel(this.hotkeySettings.scanInventory);
    const toastTitle = `Инвентарь · ${keyLabel}`;
    void this.emitStatusOverlay("f10", "info", toastTitle, "Сканирование экрана киоска…", 6);
    try {
      const scan = await scanInventoryScreen(
        this.overlaySettings.ocrLanguage,
        this.overlaySettings.ocrEngine,
        this.overlaySettings.ocrDebugDump,
      );
      if (scan.debug_path) {
        this.lastOcrDebugPath = scan.debug_path;
      }
      if (scan.warning) {
        this.pushToast(scan.warning, "error");
        void this.emitStatusOverlay("f10", "error", toastTitle, scan.warning, 5);
        return;
      }
      if (scan.slots.length === 0) {
        const msg = "На экране киоска не найдены названия прайм-предметов.";
        this.pushToast(msg, "error");
        void this.emitStatusOverlay("f10", "error", toastTitle, msg, 5);
        return;
      }
      const res = await this.evaluateInventoryQueries(scan.slots, true, false);
      if (!res) {
        void this.emitStatusOverlay("f10", "error", toastTitle, "Ошибка оценки предметов.", 5);
        return;
      }
      if (res.items.length === 0) {
        void this.emitStatusOverlay(
          "f10",
          "error",
          toastTitle,
          "Текст считан, но прайм-предметы не распознаны.",
          5,
        );
        return;
      }
      if (res.refreshSlugs.length > 0) {
        const specs: QueueItemSpec[] = res.refreshSlugs.map((slug) => ({
          kind: "orders_48h",
          slug,
        }));
        await this.enqueueManualRefresh("inventory", specs, { origin: "f10", ttlSecs: 600 });
        const f10Orig = this.wfmQueue.origins.find((o) => o.origin === "f10" && o.done < o.total);
        if (f10Orig) {
          void this.emitStatusOverlay(
            "f10",
            "info",
            toastTitle,
            `Найдено ${res.items.length} поз. · загрузка цен ${f10Orig.done}/${f10Orig.total}…`,
            8,
          );
          return;
        }
      }
      const sellPlat = res.items.filter((it) => it.recommendation === "sell_plat");
      const sellSum = sellPlat.reduce((acc, it) => acc + (it.platinum ?? 0), 0);
      const sellPart = sellPlat.length > 0 ? ` · за пл.: ${sellPlat.length} (${sellSum} пл.)` : "";
      void this.emitStatusOverlay(
        "f10",
        "success",
        toastTitle,
        `Найдено ${res.items.length} поз.${sellPart}`,
        5,
      );
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Ошибка сканирования инвентаря";
      void this.emitStatusOverlay("f10", "error", toastTitle, msg, 5);
      this.handleError(error, "triggerInventoryScan");
    } finally {
      this.inventoryScanning = false;
    }
  }

  async evaluateInventoryQueries(
    queries: string[],
    merge = true,
    autoRefresh = true,
  ): Promise<{
    items: InventoryItemResponse[];
    unmatched: string[];
    evaluated_at: number;
    refreshSlugs: string[];
  } | null> {
    const clean = queries.map((q) => q.trim()).filter(Boolean).slice(0, 60);
    if (clean.length === 0) return null;
    this.inventoryEvaluating = true;
    let refreshSlugs: string[] = [];
    let result: {
      items: InventoryItemResponse[];
      unmatched: string[];
      evaluated_at: number;
      refreshSlugs: string[];
    } | null = null;
    try {
      const res = await this.client.evaluateInventory(clean, {
        liveFetch: false,
        liveLimit: 0,
        minPlatToSell: this.inventoryMinPlat,
        minPlatPer100Ducats: this.inventoryMinPlatPer100,
        persist: true,
        replace: !merge,
      });
      const merged = mergeInventoryEvaluation({
        existingItems: this.inventoryItems,
        incomingItems: res.items,
        merge,
        minPlat: this.inventoryMinPlat,
        minPlatPer100: this.inventoryMinPlatPer100,
        recentlyCheckedSlugs: new Set(),
      });
      this.inventoryItems = merged.items;
      this.inventoryUnmatched = res.unmatched;
      this.inventoryLastEvaluatedAt = res.evaluated_at;
      this.activeTab = "inventory";
      this.pushToast(
        `Инвентарь: распознано ${res.items.length} предм. (всего ${this.inventoryItems.length}).`,
      );
      refreshSlugs = merged.refreshSlugs;
      result = { ...res, refreshSlugs };
    } catch (error) {
      this.handleError(error, "evaluateInventoryQueries");
      return null;
    } finally {
      this.inventoryEvaluating = false;
    }
    if (autoRefresh && refreshSlugs.length > 0) {
      void this.refreshInventoryPrices(true, refreshSlugs);
    }
    return result;
  }

  async refreshInventoryPrices(silent = false, onlySlugs?: Iterable<string>): Promise<void> {
    const filterSet =
      onlySlugs !== undefined ? new Set(Array.from(onlySlugs).filter(Boolean)) : null;
    if (filterSet !== null && filterSet.size === 0) return;

    const candidates =
      filterSet !== null
        ? this.inventoryItems.filter((it) => filterSet.has(it.slug))
        : [...this.inventoryItems];
    if (candidates.length === 0) return;

    const specs: QueueItemSpec[] = candidates
      .filter((it) => Boolean(it.slug))
      .map((it) => ({ kind: "orders_48h", slug: it.slug }));
    if (specs.length === 0) return;

    await this.enqueueManualRefresh("inventory", specs, {
      ttlSecs: filterSet !== null ? 600 : 0,
    });
    if (!silent) {
      this.pushToast(`В очередь WFM поставлено ${specs.length} предм. инвентаря.`);
    }
  }

  setInventoryItemQuantity(slug: string, quantity: number): void {
    const qty = Math.max(1, Math.min(999, Math.floor(quantity) || 1));
    this.inventoryItems = this.inventoryItems.map((it) =>
      it.slug === slug ? { ...it, quantity: qty } : it,
    );
    void this.client.setInventoryItemQuantity(slug, qty).catch((error) => {
      this.handleError(error, "setInventoryItemQuantity");
    });
  }

  removeInventoryItem(slug: string): void {
    this.inventoryItems = this.inventoryItems.filter((it) => it.slug !== slug);
    void this.client.deleteInventoryItem(slug).catch((error) => {
      this.handleError(error, "removeInventoryItem");
    });
  }

  clearInventory(): void {
    const prevItems = [...this.inventoryItems];
    const prevUnmatched = [...this.inventoryUnmatched];
    const prevEvaluatedAt = this.inventoryLastEvaluatedAt;
    this.inventoryItems = [];
    this.inventoryUnmatched = [];
    this.inventoryLastEvaluatedAt = null;
    void this.client.clearInventory().catch((error) => {
      this.handleError(error, "clearInventory");
    });
    if (prevItems.length > 0) {
      this.pushToast(
        `Инвентарь очищен (${prevItems.length} поз.).`,
        "info",
        undefined,
        {
          label: "Отменить",
          onClick: () => {
            this.inventoryItems = prevItems;
            this.inventoryUnmatched = prevUnmatched;
            this.inventoryLastEvaluatedAt = prevEvaluatedAt;
            const queries = prevItems
              .filter((i) => Boolean(i.name))
              .map((i) => (i.quantity > 1 ? `${i.quantity}x ${i.name}` : i.name));
            void (async () => {
              for (let i = 0; i < queries.length; i += 60) {
                await this.evaluateInventoryQueries(queries.slice(i, i + 60), true, false);
              }
              this.inventoryItems = prevItems;
              this.inventoryLastEvaluatedAt = prevEvaluatedAt;
            })();
          },
        },
        6500,
      );
    } else {
      this.pushToast("Инвентарь очищен.");
    }
  }

  get inventoryQtyBySlug(): Map<string, number> {
    const map = new Map<string, number>();
    for (const item of this.inventoryItems) {
      if (item.slug) map.set(item.slug, item.quantity);
    }
    return map;
  }

  // ---- WFM Live Orders & Presence ----

  get wfmUndercutCount(): number {
    let count = 0;
    for (const order of this.wfmOrders) {
      if (!order.visible) continue;
      if (order.type === "sell" && order.market_ask !== null && order.platinum > order.market_ask) {
        count += 1;
      } else if (order.type === "buy" && order.market_bid !== null && order.platinum < order.market_bid) {
        count += 1;
      }
    }
    return count;
  }

  get wfmConnected(): boolean {
    return Boolean(this.wfmProfile && this.wfmToken);
  }

  get wfmSellBySlug(): Map<string, WfmEnrichedOrder> {
    const map = new Map<string, WfmEnrichedOrder>();
    for (const order of this.wfmOrders) {
      if (order.type !== "sell" || !order.slug) continue;
      if (!map.has(order.slug)) {
        map.set(order.slug, order);
      }
    }
    return map;
  }

  private sortWfmOrders(orders: WfmEnrichedOrder[]): WfmEnrichedOrder[] {
    return [...orders].sort((a, b) => {
      if (a.type !== b.type) return a.type === "sell" ? -1 : 1;
      if (a.visible !== b.visible) return a.visible ? -1 : 1;
      return (
        b.platinum - a.platinum || (a.russian_name || a.name).localeCompare(b.russian_name || b.name)
      );
    });
  }

  private async enrichWfmOrders(rawOrders: WfmOrder[]): Promise<WfmEnrichedOrder[]> {
    if (rawOrders.length === 0) return [];
    const byId = new Map<string, CatalogLookupItemResponse>();
    const uniqueIds = Array.from(new Set(rawOrders.map((o) => o.itemId).filter(Boolean)));
    if (uniqueIds.length > 0) {
      for (let i = 0; i < uniqueIds.length; i += 200) {
        try {
          const res = await this.client.catalogLookup({
            itemIds: uniqueIds.slice(i, i + 200),
          });
          for (const entry of res.items) {
            byId.set(entry.item_id, entry);
          }
        } catch {
          // Non-fatal fallback to raw itemId.
        }
      }
    }

    const enriched: WfmEnrichedOrder[] = rawOrders.map((order) => {
      const meta = byId.get(order.itemId);
      return {
        ...order,
        slug: meta?.slug ?? "",
        name: meta?.name ?? order.itemId,
        russian_name: meta?.russian_name ?? "",
        item_url: meta?.item_url ?? "",
        ducats: meta?.ducats ?? 0,
        vaulted: meta?.vaulted ?? false,
        max_rank: meta?.max_rank ?? 0,
        market_ask: meta?.market_ask ?? null,
        market_bid: meta?.market_bid ?? null,
        price_updated_at: meta?.price_updated_at ?? null,
      };
    });
    return this.sortWfmOrders(enriched);
  }

  async reenrichCachedWfmOrders(): Promise<void> {
    if (this.wfmOrders.length === 0) return;
    this.wfmOrders = await this.enrichWfmOrders(this.wfmOrders);
  }

  async initWfmSession(): Promise<void> {
    if (!isTauri()) return;
    try {
      const stored = await getStoredWfmToken();
      if (!stored) return;
      this.wfmToken = stored;
      const profile = await wfmGetMe(stored);
      this.wfmProfile = profile;
      this.wfmError = null;
      await this.refreshWfmOrders(true);
      void this.syncWfmPresence();
    } catch (error) {
      if (error instanceof WfmClientError && error.code === "unauthorized") {
        this.wfmProfile = null;
        this.wfmOrders = [];
        this.wfmError = error.message;
      }
    }
  }

  async connectWfmToken(rawToken: string): Promise<boolean> {
    const trimmed = rawToken.trim();
    if (!trimmed) {
      this.pushToast("Вставьте JWT-токен Warframe Market.", "error");
      return false;
    }
    this.wfmConnecting = true;
    this.wfmError = null;
    try {
      const profile = await wfmGetMe(trimmed);
      await setStoredWfmToken(trimmed);
      this.wfmToken = trimmed;
      this.wfmProfile = profile;
      this.pushToast(`Warframe Market подключён: ${profile.ingameName}`);
      await this.refreshWfmOrders(true);
      void this.syncWfmPresence();
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось подключить Warframe Market.";
      this.wfmError = msg;
      this.pushToast(msg, "error");
      return false;
    } finally {
      this.wfmConnecting = false;
    }
  }

  async disconnectWfm(): Promise<void> {
    await this.stopWfmPresence();
    try {
      await deleteStoredWfmToken();
    } catch {
      // Ignore keyring cleanup errors.
    }
    this.wfmToken = null;
    this.wfmProfile = null;
    this.wfmOrders = [];
    this.wfmError = null;
    this.wfmUpdatedAt = null;
    this.pushToast("Аккаунт Warframe Market отключён.");
  }

  async updateWfmPresenceSettings(patch: Partial<WfmPresenceSettings>): Promise<void> {
    const next: WfmPresenceSettings = {
      enabled:
        patch.enabled !== undefined ? Boolean(patch.enabled) : this.wfmPresenceSettings.enabled,
      status:
        patch.status === "online" || patch.status === "ingame"
          ? patch.status
          : this.wfmPresenceSettings.status,
    };
    this.wfmPresenceSettings = next;
    saveStoredJson(WFM_PRESENCE_SETTINGS_KEY, next);
    await this.syncWfmPresence();
  }

  private async stopWfmPresence(): Promise<void> {
    if (!isTauri()) {
      this.wfmPresence = {
        active: false,
        connected: false,
        status: this.wfmPresenceSettings.status,
        error: null,
      };
      return;
    }
    try {
      this.wfmPresence = await wfmPresenceStop();
    } catch {
      this.wfmPresence = {
        active: false,
        connected: false,
        status: this.wfmPresenceSettings.status,
        error: null,
      };
    }
  }

  async syncWfmPresence(): Promise<void> {
    if (!isTauri() || !this.wfmToken || !this.wfmProfile || !this.wfmPresenceSettings.enabled) {
      await this.stopWfmPresence();
      return;
    }
    try {
      this.wfmPresence = await wfmPresenceStart(this.wfmToken, this.wfmPresenceSettings.status);
    } catch (error) {
      const msg =
        error instanceof Error ? error.message : "Не удалось запустить продление онлайна WFM.";
      this.wfmPresence = {
        active: false,
        connected: false,
        status: this.wfmPresenceSettings.status,
        error: msg,
      };
    }
  }

  async refreshWfmOrders(silent = false): Promise<void> {
    if (!this.wfmToken || this.wfmLoading) return;
    this.wfmLoading = true;
    try {
      const token = this.wfmToken;
      const rawOrders = await wfmFetchMyOrders(token);
      const orders = await this.enrichWfmOrders(rawOrders);
      if (token !== this.wfmToken) return;
      this.wfmOrders = orders;
      this.wfmUpdatedAt = Math.floor(Date.now() / 1000);
      this.wfmError = null;
      this.backfillPortfolioIfNeeded(!silent);
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось загрузить ордера WFM.";
      this.wfmError = msg;
      if (!silent) {
        this.pushToast(msg, "error");
      }
    } finally {
      this.wfmLoading = false;
    }
  }

  async createWfmSellOrder(params: {
    itemId?: string;
    slug: string;
    name: string;
    platinum: number;
    quantity: number;
    visible: boolean;
  }): Promise<boolean> {
    if (!this.wfmToken || !this.wfmProfile) {
      this.pushToast("Сначала подключите JWT-токен Warframe Market в Настройках.", "error");
      return false;
    }
    const token = this.wfmToken;
    this.wfmMutatingId = params.slug;
    try {
      let itemId = (params.itemId || "").trim();
      if (!itemId && params.slug) {
        const lookup = await this.client.catalogLookup({ slugs: [params.slug] });
        itemId = lookup.items[0]?.item_id ?? "";
      }
      if (!itemId) {
        this.pushToast("Не найден itemId предмета в локальном каталоге. Обновите каталог.", "error");
        return false;
      }
      if (token !== this.wfmToken) return false;
      const created = await wfmCreateOrder(token, {
        itemId,
        type: "sell",
        platinum: params.platinum,
        quantity: params.quantity,
        visible: params.visible,
      });
      const [enriched] = await this.enrichWfmOrders([created]);
      if (this.wfmToken !== token) return false;
      if (enriched) {
        this.wfmOrders = this.sortWfmOrders([
          enriched,
          ...this.wfmOrders.filter((o) => o.id !== enriched.id),
        ]);
      }
      this.wfmUpdatedAt = Math.floor(Date.now() / 1000);
      this.wfmError = null;
      this.pushToast(`Выставлено на WFM: ${params.name} · ${params.platinum} пл.`);
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось выставить предмет на WFM.";
      this.wfmError = msg;
      this.pushToast(msg, "error");
      return false;
    } finally {
      this.wfmMutatingId = null;
    }
  }

  async updateWfmOrder(orderId: string, patch: WfmUpdateOrderInput): Promise<boolean> {
    if (!this.wfmToken) {
      this.pushToast("Подключите JWT-токен Warframe Market в Настройках.", "error");
      return false;
    }
    this.wfmMutatingId = orderId;
    try {
      const updated = await wfmUpdateOrder(this.wfmToken, orderId, patch);
      const existing = this.wfmOrders.find((o) => o.id === orderId);
      if (existing) {
        this.wfmOrders = this.sortWfmOrders(
          this.wfmOrders.map((o) => (o.id === orderId ? { ...existing, ...updated } : o)),
        );
      } else {
        await this.refreshWfmOrders(true);
      }
      this.wfmUpdatedAt = Math.floor(Date.now() / 1000);
      this.wfmError = null;
      this.pushToast("Ордер на WFM обновлён.");
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось обновить ордер на WFM.";
      this.wfmError = msg;
      this.pushToast(msg, "error");
      return false;
    } finally {
      this.wfmMutatingId = null;
    }
  }

  async closeWfmOrder(order: WfmEnrichedOrder, units = 1): Promise<boolean> {
    if (!this.wfmToken) {
      this.pushToast("Подключите JWT-токен Warframe Market в Настройках.", "error");
      return false;
    }
    const qty = Math.max(1, Math.min(order.quantity, Math.trunc(units) || 1));
    const remaining = Math.max(0, order.quantity - qty);
    this.wfmMutatingId = order.id;
    try {
      const updated = await wfmCloseOrder(this.wfmToken, order.id, qty, remaining);
      if (remaining > 0 && updated) {
        this.wfmOrders = this.sortWfmOrders(
          this.wfmOrders.map((o) => (o.id === order.id ? { ...order, ...updated } : o)),
        );
      } else if (remaining > 0) {
        this.wfmOrders = this.sortWfmOrders(
          this.wfmOrders.map((o) => (o.id === order.id ? { ...order, quantity: remaining } : o)),
        );
      } else {
        this.wfmOrders = this.wfmOrders.filter((o) => o.id !== order.id);
      }
      this.wfmUpdatedAt = Math.floor(Date.now() / 1000);
      this.wfmError = null;
      this.pushToast(`Ордер закрыт на WFM (${qty} шт.).`);
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось закрыть ордер на WFM.";
      this.wfmError = msg;
      this.pushToast(msg, "error");
      return false;
    } finally {
      this.wfmMutatingId = null;
    }
  }

  async deleteWfmOrder(order: WfmEnrichedOrder): Promise<boolean> {
    if (!this.wfmToken) {
      this.pushToast("Подключите JWT-токен Warframe Market в Настройках.", "error");
      return false;
    }
    this.wfmMutatingId = order.id;
    try {
      await wfmDeleteOrder(this.wfmToken, order.id);
      this.wfmOrders = this.wfmOrders.filter((o) => o.id !== order.id);
      this.wfmUpdatedAt = Math.floor(Date.now() / 1000);
      this.wfmError = null;
      this.pushToast(`Ордер удалён с WFM: ${order.russian_name || order.name}`);
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось удалить ордер на WFM.";
      this.wfmError = msg;
      this.pushToast(msg, "error");
      return false;
    } finally {
      this.wfmMutatingId = null;
    }
  }

  // ---- Updates & Release Notes ----

  private checkWhatsNewAfterUpdate(): void {
    try {
      const lastSeen = localStorage.getItem(LAST_SEEN_VERSION_KEY);
      if (!lastSeen) {
        localStorage.setItem(LAST_SEEN_VERSION_KEY, pkg.version);
        return;
      }
      if (lastSeen !== pkg.version) {
        if (this.releaseNotes) {
          this.whatsNewOpen = true;
        } else {
          localStorage.setItem(LAST_SEEN_VERSION_KEY, pkg.version);
        }
      }
    } catch {
      // Ignore storage errors.
    }
  }

  openWhatsNew(): void {
    if (!this.releaseNotes) return;
    this.whatsNewOpen = true;
  }

  dismissWhatsNew(): void {
    this.whatsNewOpen = false;
    try {
      localStorage.setItem(LAST_SEEN_VERSION_KEY, pkg.version);
    } catch {
      // Ignore storage errors.
    }
  }

  async checkForAppUpdate(silent = false): Promise<AvailableUpdateInfo | null> {
    if (this.checkingUpdate) return this.availableUpdate;
    if (!isTauri()) {
      if (!silent) {
        this.pushToast("Автообновления доступны только в установленном Desktop-приложении.");
      }
      return null;
    }
    this.checkingUpdate = true;
    try {
      const found = await probeDesktopUpdate();
      this.availableUpdate = found;
      if (found && !silent) {
        this.pushToast(`Доступно обновление v${found.version}.`);
      } else if (!found && !silent) {
        this.pushToast("У вас установлена последняя версия.");
      }
      return found;
    } catch (error) {
      if (!silent) {
        const msg = error instanceof Error ? error.message : "Ошибка проверки обновлений";
        this.pushToast(msg, "error");
      }
      return null;
    } finally {
      this.checkingUpdate = false;
    }
  }

  requestAppUpdate(): void {
    if (!this.availableUpdate || this.installingUpdate) return;
    this.updateConfirmOpen = true;
  }

  cancelAppUpdate(): void {
    if (this.installingUpdate) return;
    this.updateConfirmOpen = false;
  }

  async installAppUpdate(): Promise<void> {
    if (this.installingUpdate) return;
    this.installingUpdate = true;
    this.updateProgress = null;
    this.updateStage = "downloading";
    try {
      const message = await checkDesktopUpdate((ev) => {
        this.updateStage = ev.stage;
        this.updateProgress = ev.percent;
      });
      this.availableUpdate = null;
      this.updateConfirmOpen = false;
      this.pushToast(message);
    } catch (error) {
      const msg = error instanceof Error ? error.message : "Не удалось установить обновление";
      this.pushToast(msg, "error", formatErrorDetails(error, "installAppUpdate"));
    } finally {
      this.installingUpdate = false;
      this.updateStage = "";
      this.updateProgress = null;
    }
  }

  private handleError(error: unknown, context = ""): void {
    const message = error instanceof Error ? error.message : "Неизвестная ошибка";
    const details = formatErrorDetails(error, context);
    this.pushToast(message, "error", details);
  }
}

export const store = new AppStore();
