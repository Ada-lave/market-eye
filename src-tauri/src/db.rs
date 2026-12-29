use std::fs;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: String,
    pub slug: String,
    pub name_en: String,
    pub name_ru: String,
    pub tags: Vec<String>,
    pub image_url: String,
    pub parts: Vec<String>,
    pub quantity_in_set: i64,
    pub max_rank: i64,
    pub ducats: i64,
    pub vaulted: bool,
    pub game_ref: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventoryRow {
    pub slug: String,
    pub quantity: i64,
    pub platinum: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserRelicRow {
    pub slug: String,
    pub quantity: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchRow {
    pub id: i64,
    pub slug: String,
    pub label: String,
    pub max_price: i64,
    pub min_rank: i64,
    pub variant: String,
    pub enabled: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PriceCacheEntry {
    pub cache_key: String,
    pub kind: String,
    pub payload_json: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelicDropRow {
    pub slug: String,
    pub rewards_json: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrimeSetRow {
    pub set_slug: String,
    pub parts_json: String,
    pub updated_at: i64,
}

pub struct LocalDb {
    conn: Mutex<Connection>,
}

fn db_err(context: &str, err: impl std::fmt::Display) -> String {
    format!("LocalDb {context}: {err}")
}

impl LocalDb {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| db_err("create dir", e))?;
            }
        }
        let conn = Connection::open(path).map_err(|e| db_err("open", e))?;
        Self::init_connection(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| db_err("open_in_memory", e))?;
        Self::init_connection(conn)
    }

    fn init_connection(mut conn: Connection) -> Result<Self, String> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|e| db_err("pragmas", e))?;

        Self::migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn migrate(conn: &mut Connection) -> Result<(), String> {
        let current: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| db_err("read user_version", e))?;

        if current >= SCHEMA_VERSION {
            return Ok(());
        }

        if current < 1 {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| db_err("begin migration v1", e))?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS catalog_items (
                    id TEXT PRIMARY KEY,
                    slug TEXT NOT NULL UNIQUE,
                    name_en TEXT NOT NULL,
                    name_ru TEXT NOT NULL,
                    tags_json TEXT NOT NULL,
                    image_url TEXT NOT NULL,
                    parts_json TEXT NOT NULL,
                    quantity_in_set INTEGER NOT NULL DEFAULT 1,
                    max_rank INTEGER NOT NULL DEFAULT 0,
                    ducats INTEGER NOT NULL DEFAULT 0,
                    vaulted INTEGER NOT NULL DEFAULT 0,
                    game_ref TEXT NOT NULL DEFAULT '',
                    updated_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_catalog_slug ON catalog_items(slug);

                CREATE TABLE IF NOT EXISTS relic_drops (
                    slug TEXT PRIMARY KEY,
                    rewards_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS prime_sets (
                    set_slug TEXT PRIMARY KEY,
                    parts_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS price_cache (
                    cache_key TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    payload_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS inventory_items (
                    slug TEXT PRIMARY KEY,
                    quantity INTEGER NOT NULL DEFAULT 1,
                    platinum INTEGER,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS user_relics (
                    slug TEXT PRIMARY KEY,
                    quantity INTEGER NOT NULL DEFAULT 1,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS watchlist (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    slug TEXT NOT NULL UNIQUE,
                    label TEXT NOT NULL,
                    max_price INTEGER NOT NULL,
                    min_rank INTEGER NOT NULL DEFAULT 0,
                    variant TEXT NOT NULL DEFAULT '',
                    enabled INTEGER NOT NULL DEFAULT 1,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS kv_cache (
                    key TEXT PRIMARY KEY,
                    value_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                PRAGMA user_version = 1;",
            )
            .map_err(|e| db_err("migration v1", e))?;
            tx.commit().map_err(|e| db_err("commit migration v1", e))?;
        }

        Ok(())
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "LocalDb mutex poisoned".to_string())
    }

    // ---- Catalog ----

    pub fn upsert_catalog_items(&self, items: &[CatalogItem]) -> Result<usize, String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| db_err("begin upsert_catalog_items", e))?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO catalog_items (
                        id, slug, name_en, name_ru, tags_json, image_url, parts_json,
                        quantity_in_set, max_rank, ducats, vaulted, game_ref, updated_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                    ON CONFLICT(id) DO UPDATE SET
                        slug = excluded.slug,
                        name_en = excluded.name_en,
                        name_ru = excluded.name_ru,
                        tags_json = excluded.tags_json,
                        image_url = excluded.image_url,
                        parts_json = excluded.parts_json,
                        quantity_in_set = excluded.quantity_in_set,
                        max_rank = excluded.max_rank,
                        ducats = excluded.ducats,
                        vaulted = excluded.vaulted,
                        game_ref = excluded.game_ref,
                        updated_at = excluded.updated_at",
                )
                .map_err(|e| db_err("prepare upsert_catalog_items", e))?;

            for item in items {
                let tags_json =
                    serde_json::to_string(&item.tags).map_err(|e| db_err("serialize tags", e))?;
                let parts_json =
                    serde_json::to_string(&item.parts).map_err(|e| db_err("serialize parts", e))?;
                stmt.execute(params![
                    item.id,
                    item.slug,
                    item.name_en,
                    item.name_ru,
                    tags_json,
                    item.image_url,
                    parts_json,
                    item.quantity_in_set,
                    item.max_rank,
                    item.ducats,
                    i64::from(item.vaulted),
                    item.game_ref,
                    item.updated_at,
                ])
                .map_err(|e| db_err("execute upsert_catalog_items", e))?;
            }
        }

        tx.commit()
            .map_err(|e| db_err("commit upsert_catalog_items", e))?;
        Ok(items.len())
    }

    fn map_catalog_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogItem> {
        let tags_json: String = row.get(4)?;
        let parts_json: String = row.get(6)?;
        let vaulted_int: i64 = row.get(10)?;
        Ok(CatalogItem {
            id: row.get(0)?,
            slug: row.get(1)?,
            name_en: row.get(2)?,
            name_ru: row.get(3)?,
            tags: serde_json::from_str(&tags_json).unwrap_or_default(),
            image_url: row.get(5)?,
            parts: serde_json::from_str(&parts_json).unwrap_or_default(),
            quantity_in_set: row.get(7)?,
            max_rank: row.get(8)?,
            ducats: row.get(9)?,
            vaulted: vaulted_int != 0,
            game_ref: row.get(11)?,
            updated_at: row.get(12)?,
        })
    }

    pub fn get_catalog_item_by_slug(&self, slug: &str) -> Result<Option<CatalogItem>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT id, slug, name_en, name_ru, tags_json, image_url, parts_json,
                    quantity_in_set, max_rank, ducats, vaulted, game_ref, updated_at
             FROM catalog_items WHERE slug = ?1",
            params![slug],
            Self::map_catalog_row,
        )
        .optional()
        .map_err(|e| db_err("get_catalog_item_by_slug", e))
    }

    pub fn get_catalog_items_by_ids(&self, ids: &[String]) -> Result<Vec<CatalogItem>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut results = Vec::new();
        // Batch in chunks to stay comfortably below SQLite's variable limit.
        for chunk in ids.chunks(500) {
            let placeholders = std::iter::repeat_n("?", chunk.len())
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "SELECT id, slug, name_en, name_ru, tags_json, image_url, parts_json,
                        quantity_in_set, max_rank, ducats, vaulted, game_ref, updated_at
                 FROM catalog_items WHERE id IN ({placeholders})"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| db_err("prepare get_catalog_items_by_ids", e))?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(chunk.iter()), Self::map_catalog_row)
                .map_err(|e| db_err("query get_catalog_items_by_ids", e))?;
            for row in rows {
                results.push(row.map_err(|e| db_err("row get_catalog_items_by_ids", e))?);
            }
        }
        Ok(results)
    }

    pub fn list_catalog_items(&self) -> Result<Vec<CatalogItem>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, slug, name_en, name_ru, tags_json, image_url, parts_json,
                        quantity_in_set, max_rank, ducats, vaulted, game_ref, updated_at
                 FROM catalog_items ORDER BY slug ASC",
            )
            .map_err(|e| db_err("prepare list_catalog_items", e))?;
        let rows = stmt
            .query_map([], Self::map_catalog_row)
            .map_err(|e| db_err("query list_catalog_items", e))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(row.map_err(|e| db_err("row list_catalog_items", e))?);
        }
        Ok(items)
    }

    pub fn catalog_count(&self) -> Result<i64, String> {
        let conn = self.lock_conn()?;
        conn.query_row("SELECT COUNT(*) FROM catalog_items", [], |row| row.get(0))
            .map_err(|e| db_err("catalog_count", e))
    }

    // ---- Relic Drops ----

    pub fn upsert_relic_drops(&self, rows: &[RelicDropRow]) -> Result<usize, String> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| db_err("begin upsert_relic_drops", e))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO relic_drops (slug, rewards_json, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(slug) DO UPDATE SET
                        rewards_json = excluded.rewards_json,
                        updated_at = excluded.updated_at",
                )
                .map_err(|e| db_err("prepare upsert_relic_drops", e))?;
            for row in rows {
                stmt.execute(params![row.slug, row.rewards_json, row.updated_at])
                    .map_err(|e| db_err("execute upsert_relic_drops", e))?;
            }
        }
        tx.commit()
            .map_err(|e| db_err("commit upsert_relic_drops", e))?;
        Ok(rows.len())
    }

    pub fn get_relic_drops(&self, slug: &str) -> Result<Option<RelicDropRow>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT slug, rewards_json, updated_at FROM relic_drops WHERE slug = ?1",
            params![slug],
            |row| {
                Ok(RelicDropRow {
                    slug: row.get(0)?,
                    rewards_json: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|e| db_err("get_relic_drops", e))
    }

    pub fn list_relic_drops(&self) -> Result<Vec<RelicDropRow>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT slug, rewards_json, updated_at FROM relic_drops ORDER BY slug ASC")
            .map_err(|e| db_err("prepare list_relic_drops", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RelicDropRow {
                    slug: row.get(0)?,
                    rewards_json: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            })
            .map_err(|e| db_err("query list_relic_drops", e))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| db_err("row list_relic_drops", e))?);
        }
        Ok(out)
    }

    // ---- Prime Sets ----

    pub fn upsert_prime_set(
        &self,
        set_slug: &str,
        parts_json: &str,
        now: i64,
    ) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO prime_sets (set_slug, parts_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(set_slug) DO UPDATE SET
                parts_json = excluded.parts_json,
                updated_at = excluded.updated_at",
            params![set_slug, parts_json, now],
        )
        .map_err(|e| db_err("upsert_prime_set", e))?;
        Ok(())
    }

    pub fn list_prime_sets(&self) -> Result<Vec<PrimeSetRow>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT set_slug, parts_json, updated_at FROM prime_sets ORDER BY set_slug ASC")
            .map_err(|e| db_err("prepare list_prime_sets", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PrimeSetRow {
                    set_slug: row.get(0)?,
                    parts_json: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            })
            .map_err(|e| db_err("query list_prime_sets", e))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| db_err("row list_prime_sets", e))?);
        }
        Ok(out)
    }

    // ---- Price Cache ----

    pub fn get_price_cache(
        &self,
        cache_key: &str,
        min_updated_at: i64,
    ) -> Result<Option<PriceCacheEntry>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT cache_key, kind, payload_json, updated_at
             FROM price_cache
             WHERE cache_key = ?1 AND updated_at >= ?2",
            params![cache_key, min_updated_at],
            |row| {
                Ok(PriceCacheEntry {
                    cache_key: row.get(0)?,
                    kind: row.get(1)?,
                    payload_json: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| db_err("get_price_cache", e))
    }

    pub fn set_price_cache(
        &self,
        cache_key: &str,
        kind: &str,
        payload_json: &str,
        now: i64,
    ) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO price_cache (cache_key, kind, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(cache_key) DO UPDATE SET
                kind = excluded.kind,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![cache_key, kind, payload_json, now],
        )
        .map_err(|e| db_err("set_price_cache", e))?;
        Ok(())
    }

    // ---- Inventory ----

    pub fn list_inventory(&self) -> Result<Vec<InventoryRow>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT slug, quantity, platinum, updated_at
                 FROM inventory_items ORDER BY slug ASC",
            )
            .map_err(|e| db_err("prepare list_inventory", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(InventoryRow {
                    slug: row.get(0)?,
                    quantity: row.get(1)?,
                    platinum: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })
            .map_err(|e| db_err("query list_inventory", e))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| db_err("row list_inventory", e))?);
        }
        Ok(out)
    }

    pub fn upsert_inventory_item(
        &self,
        slug: &str,
        quantity: i64,
        platinum: Option<i64>,
        now: i64,
    ) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO inventory_items (slug, quantity, platinum, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(slug) DO UPDATE SET
                quantity = excluded.quantity,
                platinum = COALESCE(excluded.platinum, inventory_items.platinum),
                updated_at = excluded.updated_at",
            params![slug, quantity.max(1), platinum, now],
        )
        .map_err(|e| db_err("upsert_inventory_item", e))?;
        Ok(())
    }

    pub fn set_inventory_quantity(&self, slug: &str, quantity: i64, now: i64) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        if quantity <= 0 {
            let deleted = conn
                .execute("DELETE FROM inventory_items WHERE slug = ?1", params![slug])
                .map_err(|e| db_err("set_inventory_quantity delete", e))?;
            return Ok(deleted > 0);
        }
        let updated = conn
            .execute(
                "UPDATE inventory_items SET quantity = ?1, updated_at = ?2 WHERE slug = ?3",
                params![quantity, now, slug],
            )
            .map_err(|e| db_err("set_inventory_quantity update", e))?;
        Ok(updated > 0)
    }

    pub fn delete_inventory_item(&self, slug: &str) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let deleted = conn
            .execute("DELETE FROM inventory_items WHERE slug = ?1", params![slug])
            .map_err(|e| db_err("delete_inventory_item", e))?;
        Ok(deleted > 0)
    }

    pub fn clear_inventory(&self) -> Result<usize, String> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM inventory_items", [])
            .map_err(|e| db_err("clear_inventory", e))
    }

    // ---- User Relics ----

    pub fn list_user_relics(&self) -> Result<Vec<UserRelicRow>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT slug, quantity, updated_at FROM user_relics ORDER BY slug ASC")
            .map_err(|e| db_err("prepare list_user_relics", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(UserRelicRow {
                    slug: row.get(0)?,
                    quantity: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            })
            .map_err(|e| db_err("query list_user_relics", e))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| db_err("row list_user_relics", e))?);
        }
        Ok(out)
    }

    pub fn upsert_user_relic(&self, slug: &str, quantity: i64, now: i64) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO user_relics (slug, quantity, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(slug) DO UPDATE SET
                quantity = excluded.quantity,
                updated_at = excluded.updated_at",
            params![slug, quantity.max(1), now],
        )
        .map_err(|e| db_err("upsert_user_relic", e))?;
        Ok(())
    }

    pub fn delete_user_relic(&self, slug: &str) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let deleted = conn
            .execute("DELETE FROM user_relics WHERE slug = ?1", params![slug])
            .map_err(|e| db_err("delete_user_relic", e))?;
        Ok(deleted > 0)
    }

    pub fn clear_user_relics(&self) -> Result<usize, String> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM user_relics", [])
            .map_err(|e| db_err("clear_user_relics", e))
    }

    // ---- Watchlist ----

    pub fn list_watchlist(&self) -> Result<Vec<WatchRow>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, slug, label, max_price, min_rank, variant, enabled, updated_at
                 FROM watchlist ORDER BY id ASC",
            )
            .map_err(|e| db_err("prepare list_watchlist", e))?;
        let rows = stmt
            .query_map([], |row| {
                let enabled_int: i64 = row.get(6)?;
                Ok(WatchRow {
                    id: row.get(0)?,
                    slug: row.get(1)?,
                    label: row.get(2)?,
                    max_price: row.get(3)?,
                    min_rank: row.get(4)?,
                    variant: row.get(5)?,
                    enabled: enabled_int != 0,
                    updated_at: row.get(7)?,
                })
            })
            .map_err(|e| db_err("query list_watchlist", e))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| db_err("row list_watchlist", e))?);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_watch(
        &self,
        slug: &str,
        label: &str,
        max_price: i64,
        min_rank: i64,
        variant: &str,
        enabled: bool,
        now: i64,
    ) -> Result<i64, String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO watchlist (slug, label, max_price, min_rank, variant, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(slug) DO UPDATE SET
                label = excluded.label,
                max_price = excluded.max_price,
                min_rank = excluded.min_rank,
                variant = excluded.variant,
                enabled = excluded.enabled,
                updated_at = excluded.updated_at",
            params![slug, label, max_price, min_rank, variant, i64::from(enabled), now],
        )
        .map_err(|e| db_err("upsert_watch", e))?;
        conn.query_row(
            "SELECT id FROM watchlist WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .map_err(|e| db_err("upsert_watch select id", e))
    }

    pub fn set_watch_enabled(&self, id: i64, enabled: bool, now: i64) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let updated = conn
            .execute(
                "UPDATE watchlist SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
                params![i64::from(enabled), now, id],
            )
            .map_err(|e| db_err("set_watch_enabled", e))?;
        Ok(updated > 0)
    }

    pub fn delete_watch(&self, id: i64) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let deleted = conn
            .execute("DELETE FROM watchlist WHERE id = ?1", params![id])
            .map_err(|e| db_err("delete_watch", e))?;
        Ok(deleted > 0)
    }

    // ---- KV Cache ----

    pub fn get_kv(&self, key: &str) -> Result<Option<(String, i64)>, String> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT value_json, updated_at FROM kv_cache WHERE key = ?1",
            params![key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| db_err("get_kv", e))
    }

    pub fn set_kv(&self, key: &str, value_json: &str, now: i64) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO kv_cache (key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                value_json = excluded.value_json,
                updated_at = excluded.updated_at",
            params![key, value_json, now],
        )
        .map_err(|e| db_err("set_kv", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: &str, slug: &str, name_en: &str, name_ru: &str) -> CatalogItem {
        CatalogItem {
            id: id.to_string(),
            slug: slug.to_string(),
            name_en: name_en.to_string(),
            name_ru: name_ru.to_string(),
            tags: vec!["prime".to_string(), "set".to_string()],
            image_url: "https://warframe.market/static/assets/items/test.png".to_string(),
            parts: vec!["part-1".to_string()],
            quantity_in_set: 1,
            max_rank: 0,
            ducats: 100,
            vaulted: true,
            game_ref: "/Lotus/Test".to_string(),
            updated_at: 1000,
        }
    }

    #[test]
    fn migration_is_idempotent() {
        let db = LocalDb::open_in_memory().unwrap();
        {
            let mut conn = db.lock_conn().unwrap();
            LocalDb::migrate(&mut conn).unwrap();
            let version: i64 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }
    }

    #[test]
    fn catalog_upsert_and_lookup() {
        let db = LocalDb::open_in_memory().unwrap();
        let a = sample_item("id-1", "ash_prime_set", "Ash Prime Set", "Эш Прайм: Комплект");
        let b = sample_item("id-2", "mesa_prime_set", "Mesa Prime Set", "Миса Прайм: Комплект");
        assert_eq!(db.upsert_catalog_items(&[a.clone(), b.clone()]).unwrap(), 2);
        assert_eq!(db.catalog_count().unwrap(), 2);

        let found = db.get_catalog_item_by_slug("ash_prime_set").unwrap().unwrap();
        assert_eq!(found, a);
        assert!(db.get_catalog_item_by_slug("missing").unwrap().is_none());

        let by_ids = db
            .get_catalog_items_by_ids(&["id-2".to_string(), "none".to_string()])
            .unwrap();
        assert_eq!(by_ids, vec![b]);

        let mut updated = a;
        updated.ducats = 45;
        updated.vaulted = false;
        db.upsert_catalog_items(&[updated.clone()]).unwrap();
        assert_eq!(db.catalog_count().unwrap(), 2);
        assert_eq!(
            db.get_catalog_item_by_slug("ash_prime_set").unwrap().unwrap(),
            updated
        );
    }

    #[test]
    fn inventory_crud_and_clear() {
        let db = LocalDb::open_in_memory().unwrap();
        db.upsert_inventory_item("ash_prime_systems", 2, Some(30), 100)
            .unwrap();
        db.upsert_inventory_item("ash_prime_systems", 3, None, 110)
            .unwrap();
        db.upsert_inventory_item("mesa_prime_chassis", 1, Some(15), 120)
            .unwrap();

        let rows = db.list_inventory().unwrap();
        assert_eq!(rows.len(), 2);
        // Existing platinum should be preserved when upsert receives None.
        assert_eq!(rows[0].quantity, 3);
        assert_eq!(rows[0].platinum, Some(30));

        assert!(db.set_inventory_quantity("ash_prime_systems", 5, 130).unwrap());
        assert_eq!(db.list_inventory().unwrap()[0].quantity, 5);
        assert!(db.set_inventory_quantity("ash_prime_systems", 0, 140).unwrap());
        assert_eq!(db.list_inventory().unwrap().len(), 1);
        assert!(!db.delete_inventory_item("nonexistent").unwrap());
        assert_eq!(db.clear_inventory().unwrap(), 1);
        assert!(db.list_inventory().unwrap().is_empty());
    }

    #[test]
    fn user_relics_crud_and_clear() {
        let db = LocalDb::open_in_memory().unwrap();
        db.upsert_user_relic("lith_a1_intact", 4, 200).unwrap();
        db.upsert_user_relic("axi_b2_intact", 2, 201).unwrap();
        assert_eq!(db.list_user_relics().unwrap().len(), 2);
        db.upsert_user_relic("lith_a1_intact", 7, 205).unwrap();
        let rows = db.list_user_relics().unwrap();
        assert_eq!(rows[1].slug, "lith_a1_intact");
        assert_eq!(rows[1].quantity, 7);
        assert!(db.delete_user_relic("axi_b2_intact").unwrap());
        assert!(!db.delete_user_relic("axi_b2_intact").unwrap());
        assert_eq!(db.clear_user_relics().unwrap(), 1);
        assert!(db.list_user_relics().unwrap().is_empty());
    }

    #[test]
    fn watchlist_upsert_toggle_and_delete() {
        let db = LocalDb::open_in_memory().unwrap();
        let id1 = db
            .upsert_watch("arcane_energize", "Мистическая Зарядка", 500, 0, "", true, 10)
            .unwrap();
        let id2 = db
            .upsert_watch("arcane_energize", "Мистическая Зарядка", 420, 5, "rank=5", true, 20)
            .unwrap();
        assert_eq!(id1, id2);

        let list = db.list_watchlist().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].max_price, 420);
        assert_eq!(list[0].min_rank, 5);
        assert!(list[0].enabled);

        assert!(db.set_watch_enabled(id1, false, 30).unwrap());
        assert!(!db.list_watchlist().unwrap()[0].enabled);
        assert!(db.delete_watch(id1).unwrap());
        assert!(!db.delete_watch(id1).unwrap());
        assert!(db.list_watchlist().unwrap().is_empty());
    }

    #[test]
    fn kv_and_price_cache_ttl() {
        let db = LocalDb::open_in_memory().unwrap();
        db.set_kv("varzia", r#"{"refs":[],"expires":999}"#, 500).unwrap();
        assert_eq!(
            db.get_kv("varzia").unwrap(),
            Some((r#"{"refs":[],"expires":999}"#.to_string(), 500))
        );
        assert!(db.get_kv("missing").unwrap().is_none());

        db.set_price_cache("orders:ash_prime_set", "orders", "[]", 1000)
            .unwrap();
        assert!(db.get_price_cache("orders:ash_prime_set", 900).unwrap().is_some());
        assert!(db.get_price_cache("orders:ash_prime_set", 1000).unwrap().is_some());
        assert!(db.get_price_cache("orders:ash_prime_set", 1001).unwrap().is_none());
    }

    #[test]
    fn relic_drops_and_prime_sets_roundtrip() {
        let db = LocalDb::open_in_memory().unwrap();
        let drop_row = RelicDropRow {
            slug: "lith_a1_intact".to_string(),
            rewards_json: r#"[{"item_name":"Forma Blueprint","rarity":"common"}]"#.to_string(),
            updated_at: 42,
        };
        assert_eq!(db.upsert_relic_drops(std::slice::from_ref(&drop_row)).unwrap(), 1);
        assert_eq!(
            db.get_relic_drops("lith_a1_intact").unwrap(),
            Some(drop_row.clone())
        );
        assert_eq!(db.list_relic_drops().unwrap(), vec![drop_row]);

        db.upsert_prime_set("ash_prime_set", r#"{"ash_prime_blueprint":1}"#, 77)
            .unwrap();
        let sets = db.list_prime_sets().unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].set_slug, "ash_prime_set");
        assert_eq!(sets[0].updated_at, 77);
    }
}
