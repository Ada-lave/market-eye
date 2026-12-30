// Run before the store reads its initial state. Never migrate session or keyring credentials.
const preferences = new Set([
  "server_url", "overlay_settings", "deal_alert_settings", "hotkey_settings", "relic_history",
]);
const caches = new Set([
  "inventory-thresholds.v1", "trailing-sell-rules.v1", "trailing-sell-settings.v1",
  "wfm-presence-settings.v1",
]);

export function migrateStorage(storage: Storage): void {
  const keys = Array.from({ length: storage.length }, (_, i) => storage.key(i));
  for (const key of keys) {
    if (!key) continue;
    let target: string;
    if (key.startsWith("market_eye_") && preferences.has(key.slice("market_eye_".length))) {
      target = key.replace("market_eye_", "warframe_eye_");
    } else if (key.startsWith("warframe-eye.")) {
      const suffix = key.slice("warframe-eye.".length);
      if (!caches.has(suffix) && !/^inventory\.v1\.[1-9]\d*$/.test(suffix)) continue;
      target = "warframe-eye." + suffix;
    } else {
      continue;
    }
    const value = storage.getItem(key);
    if (value === null || storage.getItem(target) !== null) continue;
    // Large inventories can fill the quota if kept under both names.
    storage.removeItem(key);
    try {
      storage.setItem(target, value);
    } catch (err) {
      storage.setItem(key, value);
      throw err;
    }
  }
}
