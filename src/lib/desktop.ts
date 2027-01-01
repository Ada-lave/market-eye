import { migrateStorage } from "./migrateStorage";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { openUrl } from "@tauri-apps/plugin-opener";
import { check } from "@tauri-apps/plugin-updater";
import type {
  DailyProgressPayload,
  HotkeySettings,
  OcrCalibration,
  OcrCalibrationMap,
  OcrCapabilities,
  OcrEngineId,
  OcrLanguage,
  OcrModelDownloadProgress,
  OcrScanResult,
  OcrZoneKey,
  OverlayPayload,
  OverlaySettings,
  StatusToastPayload,
  ToastAlertSettings,
  WatchResponse,
  WfmQueueStatusPayload,
  WfmQueueUpdatedPayload,
} from "./types";

if (typeof window !== "undefined" && !isOverlayRoute() && !isToastRoute()) {
  try {
    migrateStorage(window.localStorage);
  } catch {
    console.warn("Не удалось перенести все настройки. Проверьте свободное место.");
  }
}

const FALLBACK_TOKEN_KEY = "warframe_eye_wfm_jwt";
const WFM_KEYRING_ACCOUNT = "wfm_jwt";
const OVERLAY_SETTINGS_KEY = "warframe_eye_overlay_settings";
const TOAST_ALERT_SETTINGS_KEY = "warframe_eye_toast_alert_settings";
const HOTKEY_SETTINGS_KEY = "warframe_eye_hotkey_settings";
const RELIC_HISTORY_KEY = "warframe_eye_relic_history";

export const DEFAULT_HOTKEY_SETTINGS: HotkeySettings = {
  toggleWindow: "Control+Shift+M",
  scanRelics: "F9",
  scanInventory: "F10",
  scanUserRelics: "F11",
};

export const DEFAULT_OCR_CALIBRATION: OcrCalibration = { scale: 100, x: 0, y: 0 };

function clampInt(v: unknown, fallback: number, min: number, max: number): number {
  const n = typeof v === "number" ? Math.round(v) : Number.NaN;
  return Number.isFinite(n) ? Math.max(min, Math.min(max, n)) : fallback;
}

function normalizeZoneCalibration(raw: unknown): OcrCalibration {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_OCR_CALIBRATION };
  const obj = raw as Record<string, unknown>;
  return {
    scale: clampInt(obj.scale, 100, 75, 125),
    x: clampInt(obj.x, 0, -800, 800),
    y: clampInt(obj.y, 0, -800, 800),
  };
}

export function normalizeOcrCalibrationMap(raw: unknown): OcrCalibrationMap {
  if (raw && typeof raw === "object") {
    const obj = raw as Record<string, unknown>;
    if ("scale" in obj || "x" in obj || "y" in obj) {
      const legacy = normalizeZoneCalibration(obj);
      return { F9: { ...legacy }, F10: { ...legacy }, F11: { ...legacy } };
    }
    return {
      F9: normalizeZoneCalibration(obj.F9),
      F10: normalizeZoneCalibration(obj.F10),
      F11: normalizeZoneCalibration(obj.F11),
    };
  }
  return {
    F9: { ...DEFAULT_OCR_CALIBRATION },
    F10: { ...DEFAULT_OCR_CALIBRATION },
    F11: { ...DEFAULT_OCR_CALIBRATION },
  };
}

export const DEFAULT_OVERLAY_SETTINGS: OverlaySettings = {
  enabled: true,
  position: "top",
  autoHideSeconds: 15,
  ocrLanguage: "auto",
  ocrEngine: "windows",
  ocrDebugDump: false,
  calibration: normalizeOcrCalibrationMap(null),
};

export const DEFAULT_TOAST_ALERT_SETTINGS: ToastAlertSettings = {
  overlayEnabled: true,
  corner: "top-right",
  durationSeconds: 7,
  soundEnabled: true,
  osNotificationEnabled: false,
};

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function isOverlayRoute(): boolean {
  if (typeof window === "undefined") return false;
  return (
    window.location.hash === "#/overlay" ||
    window.location.search.includes("overlay=1")
  );
}

export function isToastRoute(): boolean {
  if (typeof window === "undefined") return false;
  return (
    window.location.hash === "#/toast" ||
    window.location.search.includes("toast=1")
  );
}

export function loadOverlaySettings(): OverlaySettings {
  try {
    const raw = localStorage.getItem(OVERLAY_SETTINGS_KEY);
    if (!raw) {
      return { ...DEFAULT_OVERLAY_SETTINGS, calibration: normalizeOcrCalibrationMap(null) };
    }
    const parsed = JSON.parse(raw) as Partial<OverlaySettings>;
    return {
      ...DEFAULT_OVERLAY_SETTINGS,
      ...parsed,
      calibration: normalizeOcrCalibrationMap(parsed?.calibration),
    };
  } catch {
    return { ...DEFAULT_OVERLAY_SETTINGS };
  }
}

export function saveOverlaySettings(settings: OverlaySettings): void {
  localStorage.setItem(OVERLAY_SETTINGS_KEY, JSON.stringify(settings));
}

export function loadToastAlertSettings(): ToastAlertSettings {
  try {
    const raw =
      localStorage.getItem(TOAST_ALERT_SETTINGS_KEY) ||
      localStorage.getItem("warframe_eye_deal_alert_settings");
    if (!raw) return { ...DEFAULT_TOAST_ALERT_SETTINGS };
    return { ...DEFAULT_TOAST_ALERT_SETTINGS, ...JSON.parse(raw) };
  } catch {
    return { ...DEFAULT_TOAST_ALERT_SETTINGS };
  }
}

export function saveToastAlertSettings(settings: ToastAlertSettings): void {
  localStorage.setItem(TOAST_ALERT_SETTINGS_KEY, JSON.stringify(settings));
}

export function loadHotkeySettings(): HotkeySettings {
  try {
    const raw = localStorage.getItem(HOTKEY_SETTINGS_KEY);
    if (!raw) return { ...DEFAULT_HOTKEY_SETTINGS };
    return { ...DEFAULT_HOTKEY_SETTINGS, ...JSON.parse(raw) };
  } catch {
    return { ...DEFAULT_HOTKEY_SETTINGS };
  }
}

export function saveHotkeySettings(settings: HotkeySettings): void {
  localStorage.setItem(HOTKEY_SETTINGS_KEY, JSON.stringify(settings));
}

export function formatHotkeyLabel(shortcut: string): string {
  const s = shortcut.trim();
  if (!s) return "Не задано";
  return s
    .replaceAll("Control+", "Ctrl+")
    .replaceAll("Super+", "Win+")
    .replaceAll("Key", "")
    .replaceAll("Digit", "");
}

export function keyboardEventToShortcut(event: KeyboardEvent): string | null {
  const code = event.code;
  if (
    !code ||
    code === "ControlLeft" ||
    code === "ControlRight" ||
    code === "ShiftLeft" ||
    code === "ShiftRight" ||
    code === "AltLeft" ||
    code === "AltRight" ||
    code === "MetaLeft" ||
    code === "MetaRight"
  ) {
    return null;
  }

  let keyPart: string | null = null;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    keyPart = code;
  } else if (/^Key[A-Z]$/.test(code)) {
    keyPart = code.slice(3);
  } else if (/^Digit[0-9]$/.test(code)) {
    keyPart = code.slice(5);
  } else if (
    [
      "Home",
      "End",
      "Insert",
      "Delete",
      "PageUp",
      "PageDown",
      "Space",
      "Tab",
      "Pause",
      "ScrollLock",
      "Backquote",
      "Minus",
      "Equal",
      "BracketLeft",
      "BracketRight",
      "Semicolon",
      "Quote",
      "Comma",
      "Period",
      "Slash",
      "Backslash",
    ].includes(code)
  ) {
    keyPart = code;
  } else if (/^Numpad[0-9]$/.test(code)) {
    keyPart = code;
  }

  if (!keyPart) return null;

  const mods: string[] = [];
  if (event.ctrlKey) mods.push("Control");
  if (event.altKey) mods.push("Alt");
  if (event.shiftKey) mods.push("Shift");
  if (event.metaKey) mods.push("Super");

  const isFunctionKey =
    /^F\d+$/.test(keyPart) ||
    keyPart.startsWith("Numpad") ||
    keyPart === "Insert" ||
    keyPart === "Home" ||
    keyPart === "End" ||
    keyPart === "PageUp" ||
    keyPart === "PageDown" ||
    keyPart === "Pause" ||
    keyPart === "ScrollLock";
  if (mods.length === 0 && !isFunctionKey) {
    return null;
  }

  return [...mods, keyPart].join("+");
}

export async function applyDesktopHotkeys(settings: HotkeySettings): Promise<string[]> {
  if (!isTauri()) {
    return [];
  }
  const res = await invoke<{ warnings: string[] }>("hotkeys_update", {
    config: {
      toggle_window: settings.toggleWindow,
      scan_relics: settings.scanRelics,
      scan_inventory: settings.scanInventory,
      scan_user_relics: settings.scanUserRelics,
    },
  });
  return res.warnings ?? [];
}

export function playAlertChime(): void {
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const now = ctx.currentTime;

    const notes = [659.25, 880.0];
    notes.forEach((freq, idx) => {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, now + idx * 0.085);
      gain.gain.setValueAtTime(0.0001, now + idx * 0.085);
      gain.gain.exponentialRampToValueAtTime(0.06, now + idx * 0.085 + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + idx * 0.085 + 0.22);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now + idx * 0.085);
      osc.stop(now + idx * 0.085 + 0.24);
    });
    setTimeout(() => {
      void ctx.close();
    }, 500);
  } catch {
    // Audio playback is optional.
  }
}

export function loadStoredJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

export function saveStoredJson<T>(key: string, value: T): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore quota errors.
  }
}

export { RELIC_HISTORY_KEY };

export async function getStoredWfmToken(): Promise<string | null> {
  if (isTauri()) {
    return await invoke<string | null>("keyring_get_token", { account: WFM_KEYRING_ACCOUNT });
  }
  return sessionStorage.getItem(FALLBACK_TOKEN_KEY);
}

export async function setStoredWfmToken(token: string): Promise<void> {
  if (isTauri()) {
    await invoke("keyring_set_token", { account: WFM_KEYRING_ACCOUNT, token });
    return;
  }
  sessionStorage.setItem(FALLBACK_TOKEN_KEY, token);
}

export async function deleteStoredWfmToken(): Promise<void> {
  if (isTauri()) {
    await invoke("keyring_delete_token", { account: WFM_KEYRING_ACCOUNT });
    return;
  }
  sessionStorage.removeItem(FALLBACK_TOKEN_KEY);
}

export async function copyToClipboard(text: string): Promise<void> {
  if (isTauri()) {
    await writeText(text);
    return;
  }
  await navigator.clipboard.writeText(text);
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauri()) {
    await openUrl(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export async function notifyOs(title: string, body: string): Promise<void> {
  if (isTauri()) {
    let granted = await isPermissionGranted();
    if (!granted) {
      granted = (await requestPermission()) === "granted";
    }
    if (granted) {
      sendNotification({ title, body });
    }
    return;
  }
  if (typeof Notification !== "undefined" && Notification.permission === "granted") {
    void new Notification(title, { body });
  }
}

export interface AvailableUpdateInfo {
  version: string;
  body?: string;
}

export async function probeDesktopUpdate(): Promise<AvailableUpdateInfo | null> {
  if (!isTauri()) {
    return null;
  }
  const update = await check();
  if (!update) {
    return null;
  }
  return {
    version: update.version,
    body: update.body ?? undefined,
  };
}

export interface UpdateProgressEvent {
  stage: "downloading" | "installing";
  downloaded: number;
  total: number | null;
  percent: number | null;
}

export async function checkDesktopUpdate(
  onProgress?: (event: UpdateProgressEvent) => void,
): Promise<string> {
  if (!isTauri()) {
    return "Автообновления доступны только в установленном Desktop-приложении.";
  }
  const update = await check();
  if (!update) {
    return "У вас установлена последняя версия.";
  }
  let downloaded = 0;
  let total: number | null = null;
  await update.downloadAndInstall((event) => {
    if (event.event === "Started") {
      total = event.data.contentLength ?? null;
      downloaded = 0;
      onProgress?.({ stage: "downloading", downloaded, total, percent: total ? 0 : null });
    } else if (event.event === "Progress") {
      downloaded += event.data.chunkLength;
      const percent = total && total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : null;
      onProgress?.({ stage: "downloading", downloaded, total, percent });
    } else if (event.event === "Finished") {
      onProgress?.({ stage: "installing", downloaded, total, percent: 100 });
    }
  });
  return `Обновление v${update.version} установлено. Перезапустите приложение.`;
}

export async function getOcrCapabilities(): Promise<OcrCapabilities> {
  if (!isTauri()) {
    return {
      os: "browser",
      engine: "manual",
      available: false,
      note: "Захват экрана и OCR работают в установленном Tauri-приложении. В браузере доступен ручной ввод и предпросмотр.",
      ppocr_installed: false,
      ppocr_size_bytes: 0,
      ppocr_dir: "",
    };
  }
  return await invoke<OcrCapabilities>("relic_ocr_capabilities");
}

export async function downloadPpOcrModels(
  onProgress?: (progress: OcrModelDownloadProgress) => void,
): Promise<OcrCapabilities> {
  if (!isTauri()) {
    throw new Error("Скачивание моделей OCR доступно только в Desktop-приложении.");
  }
  const unlisten = onProgress
    ? await listen<OcrModelDownloadProgress>("ocr-model-progress", (event) => {
        onProgress(event.payload);
      })
    : () => {};
  try {
    return await invoke<OcrCapabilities>("ocr_download_ppocr");
  } finally {
    unlisten();
  }
}

export async function deletePpOcrModels(): Promise<OcrCapabilities> {
  if (!isTauri()) {
    return await getOcrCapabilities();
  }
  return await invoke<OcrCapabilities>("ocr_delete_ppocr");
}

export async function scanRelicScreen(
  language: OcrLanguage,
  engine: OcrEngineId = "windows",
  debugDump = false,
): Promise<OcrScanResult> {
  if (!isTauri()) {
    return {
      slots: [],
      engine: "browser",
      elapsed_ms: 0,
      warning: "Захват экрана недоступен в браузерном режиме — используйте ручной ввод ниже.",
    };
  }
  return await invoke<OcrScanResult>("relic_scan_screen", {
    language,
    engine,
    debugDump,
    calibration: loadOverlaySettings().calibration.F9,
  });
}

export async function scanInventoryScreen(
  language: OcrLanguage,
  engine: OcrEngineId = "windows",
  debugDump = false,
): Promise<OcrScanResult> {
  if (!isTauri()) {
    return {
      slots: [],
      engine: "browser",
      elapsed_ms: 0,
      warning: "Захват экрана недоступен в браузерном режиме — используйте ручной ввод ниже.",
    };
  }
  return await invoke<OcrScanResult>("inventory_scan_screen", {
    language,
    engine,
    debugDump,
    calibration: loadOverlaySettings().calibration.F10,
  });
}

export async function scanRelicConsoleScreen(
  language: OcrLanguage,
  engine: OcrEngineId = "windows",
  debugDump = false,
): Promise<OcrScanResult> {
  if (!isTauri()) {
    return {
      slots: [],
      engine: "browser",
      elapsed_ms: 0,
      warning: "Захват экрана недоступен в браузерном режиме — используйте ручной ввод ниже.",
    };
  }
  return await invoke<OcrScanResult>("relic_console_scan_screen", {
    language,
    engine,
    debugDump,
    calibration: loadOverlaySettings().calibration.F11,
  });
}

export async function previewZone(mode: OcrZoneKey): Promise<void> {
  if (!isTauri()) throw new Error("Предпросмотр доступен в приложении Windows.");
  await invoke("overlay_show", {
    payload: { preview: mode, calibration: loadOverlaySettings().calibration[mode] },
  });
}

export async function showRelicOverlay(payload: OverlayPayload): Promise<void> {
  if (!isTauri()) return;
  await invoke("overlay_show", { payload });
}

export async function hideRelicOverlay(): Promise<void> {
  if (!isTauri()) return;
  await invoke("overlay_hide");
}

export async function listenRelicScanHotkey(
  onTrigger: () => void,
  onHide: () => void,
  onInventoryTrigger?: () => void,
  onUserRelicsTrigger?: () => void,
): Promise<() => void> {
  if (!isTauri()) {
    const handler = (event: KeyboardEvent) => {
      if (event.key === "F9") {
        event.preventDefault();
        onTrigger();
      } else if (event.key === "F10" && onInventoryTrigger) {
        event.preventDefault();
        onInventoryTrigger();
      } else if (event.key === "F11" && onUserRelicsTrigger) {
        event.preventDefault();
        onUserRelicsTrigger();
      } else if (event.key === "Escape") {
        onHide();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }
  const unlistenScan = await listen("relic-scan-trigger", () => onTrigger());
  const unlistenHide = await listen("overlay-hidden", () => onHide());
  const unlistenInv = onInventoryTrigger
    ? await listen("inventory-scan-trigger", () => onInventoryTrigger())
    : () => {};
  const unlistenUserRelics = onUserRelicsTrigger
    ? await listen("user-relics-scan-trigger", () => onUserRelicsTrigger())
    : () => {};
  return () => {
    unlistenScan();
    unlistenHide();
    unlistenInv();
    unlistenUserRelics();
  };
}

export async function listenOverlayPayload(
  onPayload: (payload: OverlayPayload) => void,
  onHide: () => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  const unlistenData = await listen<OverlayPayload>("overlay-payload", (event) => {
    onPayload(event.payload);
  });
  const unlistenHide = await listen("overlay-hidden", () => onHide());
  return () => {
    unlistenData();
    unlistenHide();
  };
}

export async function pushStatusToast(payload: StatusToastPayload): Promise<void> {
  if (!isTauri()) return;
  await invoke("toast_push", { payload });
}

export async function hideToastWindow(): Promise<void> {
  if (!isTauri()) return;
  await invoke("toast_hide");
}

export async function listenToastPush(
  onPush: (payload: StatusToastPayload) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  return await listen<StatusToastPayload>("toast-push", (event) => {
    onPush(event.payload);
  });
}

export async function listenWatchAlert(
  onAlert: (watch: WatchResponse) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  return await listen<WatchResponse>("watch-alert", (event) => {
    onAlert(event.payload);
  });
}

export async function listenDailyProgress(
  onProgress: (progress: DailyProgressPayload) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  return await listen<DailyProgressPayload>("daily-progress", (event) => {
    onProgress(event.payload);
  });
}

export async function listenWfmQueueStatus(
  onStatus: (payload: WfmQueueStatusPayload) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  return await listen<WfmQueueStatusPayload>("wfm-queue-status", (event) => {
    onStatus(event.payload);
  });
}

export async function listenWfmQueueUpdated(
  onUpdated: (payload: WfmQueueUpdatedPayload) => void,
): Promise<() => void> {
  if (!isTauri()) return () => {};
  return await listen<WfmQueueUpdatedPayload>("wfm-queue-updated", (event) => {
    onUpdated(event.payload);
  });
}
