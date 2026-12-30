import assert from "node:assert/strict";
import { migrateStorage } from "../src/lib/migrateStorage.ts";

const data = new Map([
  ["market_eye_server_url", "previous"],
  ["warframe_eye_server_url", "current"],
  ["market_eye_hotkey_settings", "{}"],
  ["warframe-eye.inventory.v1.123", "first"],
  ["warframe-eye.inventory.v1.456", "second"],
  ["market_eye_dev_token", "skip"],
]);
const storage = {
  get length() { return data.size; },
  key: i => [...data.keys()][i],
  getItem: key => data.get(key) ?? null,
  setItem: (key, value) => data.set(key, value),
  removeItem: key => data.delete(key),
};
migrateStorage(storage);
migrateStorage(storage);
assert.equal(data.get("warframe_eye_server_url"), "current");
assert.equal(data.get("warframe_eye_hotkey_settings"), "{}");
assert.equal(data.get("warframe-eye.inventory.v1.123"), "first");
assert.equal(data.get("warframe-eye.inventory.v1.456"), "second");
assert.equal(data.has("warframe-eye.inventory.v1.123"), false);
assert.equal(data.has("warframe_eye_dev_token"), false);
data.set("market_eye_relic_history", "history");
assert.throws(() => migrateStorage({ ...storage, setItem(key, value) {
  if (key.startsWith("warframe_")) throw new Error("quota");
  data.set(key, value);
} }), /quota/);
assert.equal(data.get("market_eye_relic_history"), "history");
