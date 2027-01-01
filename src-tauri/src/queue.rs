use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, Notify};

use crate::catalog::{
    min_ingame_sell_price, now_unix, parse_wfm_catalog, resolve_cached_valuation_price,
    BACKFILL_STALE_SECS,
};
use crate::db::LocalDb;
use crate::watchlist::{notify_watch_for_slug, WatchPollerState};
use crate::wfm::{is_valid_slug, Priority, Wfm};

const BATCH_EMIT_INTERVAL: Duration = Duration::from_millis(900);
const AVG_SLOT_MS: u64 = 450;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum QueueKind {
    Orders,
    OrdersWithStatsFallback,
    Stats,
    PrimeSet,
}

impl QueueKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "orders" => Some(Self::Orders),
            "orders_48h" => Some(Self::OrdersWithStatsFallback),
            "stats" => Some(Self::Stats),
            "set" => Some(Self::PrimeSet),
            _ => None,
        }
    }

    pub fn dedup_group(self) -> &'static str {
        match self {
            Self::Orders | Self::OrdersWithStatsFallback => "orders",
            Self::Stats => "stats",
            Self::PrimeSet => "set",
        }
    }

    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::OrdersWithStatsFallback, _) | (_, Self::OrdersWithStatsFallback) => {
                Self::OrdersWithStatsFallback
            }
            _ => other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueItemSpec {
    pub kind: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueScopeProgress {
    pub scope: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueueOriginProgress {
    pub origin: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WfmQueueStatusPayload {
    pub phase: String,
    pub paused: bool,
    pub done: usize,
    pub total: usize,
    pub remaining: usize,
    pub eta_secs: u64,
    pub cooldown_secs: u64,
    pub active_scope: String,
    pub current_slug: Option<String>,
    pub current_label: Option<String>,
    pub scopes: Vec<QueueScopeProgress>,
    pub origins: Vec<QueueOriginProgress>,
    pub queued_slugs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WfmQueueUpdatedPayload {
    pub slugs: Vec<String>,
    pub scopes: Vec<String>,
    pub completed_origins: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct QueuedTask {
    pub key: String,
    pub slug: String,
    pub kind: QueueKind,
    pub priority: Priority,
    pub ttl_secs: i64,
    pub seq: u64,
    pub scopes: BTreeSet<String>,
    pub origins: BTreeSet<String>,
}

#[derive(Debug, Clone, Default)]
struct CounterPair {
    done: usize,
    total: usize,
}

pub(crate) struct QueueInner {
    pending: Vec<QueuedTask>,
    in_flight: Option<QueuedTask>,
    in_flight_label: Option<String>,
    paused: bool,
    active_scope: String,
    next_seq: u64,
    wave_done: usize,
    wave_total: usize,
    scope_stats: BTreeMap<String, CounterPair>,
    origin_stats: BTreeMap<String, CounterPair>,
    dirty_slugs: BTreeSet<String>,
    dirty_scopes: BTreeSet<String>,
    dirty_completed_origins: BTreeSet<String>,
    last_flush: Instant,
    worker_running: bool,
}

impl Default for QueueInner {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            in_flight: None,
            in_flight_label: None,
            paused: false,
            active_scope: "relics".to_string(),
            next_seq: 0,
            wave_done: 0,
            wave_total: 0,
            scope_stats: BTreeMap::new(),
            origin_stats: BTreeMap::new(),
            dirty_slugs: BTreeSet::new(),
            dirty_scopes: BTreeSet::new(),
            dirty_completed_origins: BTreeSet::new(),
            last_flush: Instant::now(),
            worker_running: false,
        }
    }
}

impl QueueInner {
    fn reset_wave_if_idle(&mut self) {
        if self.pending.is_empty() && self.in_flight.is_none() {
            self.wave_done = 0;
            self.wave_total = 0;
            self.scope_stats.clear();
            self.origin_stats.clear();
            self.in_flight_label = None;
        }
    }

    pub(crate) fn enqueue_task(
        &mut self,
        slug: String,
        kind: QueueKind,
        scope: &str,
        priority: Priority,
        origin: Option<&str>,
        ttl_secs: i64,
    ) -> bool {
        self.reset_wave_if_idle();
        let key = format!("{}:{slug}", kind.dedup_group());
        let clean_scope = scope.trim();
        let clean_origin = origin.map(str::trim).filter(|s| !s.is_empty());

        // Check if matching key is currently in flight.
        if let Some(ref mut active) = self.in_flight {
            if active.key == key {
                active.kind = active.kind.merge(kind);
                active.priority = active.priority.max(priority);
                if ttl_secs == 0 {
                    active.ttl_secs = 0;
                } else if active.ttl_secs > 0 {
                    active.ttl_secs = active.ttl_secs.min(ttl_secs);
                }
                if !clean_scope.is_empty() && active.scopes.insert(clean_scope.to_string()) {
                    self.scope_stats
                        .entry(clean_scope.to_string())
                        .or_default()
                        .total += 1;
                }
                if let Some(orig) = clean_origin {
                    if active.origins.insert(orig.to_string()) {
                        self.origin_stats.entry(orig.to_string()).or_default().total += 1;
                    }
                }
                return false;
            }
        }

        // Check if matching key is already waiting in pending.
        if let Some(existing) = self.pending.iter_mut().find(|t| t.key == key) {
            existing.kind = existing.kind.merge(kind);
            existing.priority = existing.priority.max(priority);
            if ttl_secs == 0 {
                existing.ttl_secs = 0;
            } else if existing.ttl_secs > 0 {
                existing.ttl_secs = existing.ttl_secs.min(ttl_secs);
            }
            if !clean_scope.is_empty() && existing.scopes.insert(clean_scope.to_string()) {
                self.scope_stats
                    .entry(clean_scope.to_string())
                    .or_default()
                    .total += 1;
            }
            if let Some(orig) = clean_origin {
                if existing.origins.insert(orig.to_string()) {
                    self.origin_stats.entry(orig.to_string()).or_default().total += 1;
                }
            }
            return false;
        }

        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        let mut scopes = BTreeSet::new();
        if !clean_scope.is_empty() {
            scopes.insert(clean_scope.to_string());
            self.scope_stats
                .entry(clean_scope.to_string())
                .or_default()
                .total += 1;
        }
        let mut origins = BTreeSet::new();
        if let Some(orig) = clean_origin {
            origins.insert(orig.to_string());
            self.origin_stats.entry(orig.to_string()).or_default().total += 1;
        }

        self.wave_total += 1;
        self.pending.push(QueuedTask {
            key,
            slug,
            kind,
            priority,
            ttl_secs,
            seq,
            scopes,
            origins,
        });
        true
    }

    pub(crate) fn pop_next_task(&mut self) -> Option<QueuedTask> {
        if self.pending.is_empty() {
            return None;
        }
        let active_scope = &self.active_scope;
        let best_idx = self
            .pending
            .iter()
            .enumerate()
            .max_by_key(|(_, task)| {
                let in_active = task.scopes.contains(active_scope);
                (task.priority, in_active, Reverse(task.seq))
            })
            .map(|(idx, _)| idx)?;
        Some(self.pending.swap_remove(best_idx))
    }

    pub(crate) fn clear_pending(&mut self, only_low: bool) -> usize {
        let mut kept = Vec::with_capacity(self.pending.len());
        let mut removed = 0usize;
        for task in self.pending.drain(..) {
            if only_low && task.priority > Priority::Low {
                kept.push(task);
            } else {
                removed += 1;
                self.wave_total = self.wave_total.saturating_sub(1);
                for scope in &task.scopes {
                    if let Some(st) = self.scope_stats.get_mut(scope) {
                        st.total = st.total.saturating_sub(1);
                    }
                }
                for orig in &task.origins {
                    if let Some(ot) = self.origin_stats.get_mut(orig) {
                        ot.total = ot.total.saturating_sub(1);
                    }
                }
            }
        }
        self.pending = kept;
        self.scope_stats.retain(|_, v| v.total > 0);
        self.origin_stats.retain(|_, v| v.total > 0);
        if self.pending.is_empty() && self.in_flight.is_none() {
            self.paused = false;
            self.reset_wave_if_idle();
        }
        removed
    }

    fn snapshot(&self, cooldown_secs: u64, force_done_phase: bool) -> WfmQueueStatusPayload {
        let in_flight_count = usize::from(self.in_flight.is_some());
        let remaining = self.pending.len() + in_flight_count;
        let phase = if force_done_phase {
            "done"
        } else if remaining == 0 {
            "idle"
        } else if self.paused {
            "paused"
        } else if cooldown_secs > 0 {
            "cooldown"
        } else {
            "running"
        };

        let eta_secs = if remaining == 0 {
            0
        } else {
            let slots_secs = ((remaining as u64) * AVG_SLOT_MS).div_ceil(1000);
            cooldown_secs.saturating_add(slots_secs)
        };

        let mut slug_set = BTreeSet::new();
        if let Some(ref cur) = self.in_flight {
            slug_set.insert(cur.slug.clone());
        }
        for t in &self.pending {
            slug_set.insert(t.slug.clone());
        }

        let scopes = self
            .scope_stats
            .iter()
            .filter(|(_, pair)| pair.total > 0)
            .map(|(scope, pair)| QueueScopeProgress {
                scope: scope.clone(),
                done: pair.done.min(pair.total),
                total: pair.total,
            })
            .collect();

        let origins = self
            .origin_stats
            .iter()
            .filter(|(_, pair)| pair.total > 0)
            .map(|(origin, pair)| QueueOriginProgress {
                origin: origin.clone(),
                done: pair.done.min(pair.total),
                total: pair.total,
            })
            .collect();

        WfmQueueStatusPayload {
            phase: phase.to_string(),
            paused: self.paused,
            done: self.wave_done.min(self.wave_total),
            total: self.wave_total,
            remaining,
            eta_secs,
            cooldown_secs,
            active_scope: self.active_scope.clone(),
            current_slug: self.in_flight.as_ref().map(|t| t.slug.clone()),
            current_label: self.in_flight_label.clone(),
            scopes,
            origins,
            queued_slugs: slug_set.into_iter().collect(),
        }
    }

    fn take_dirty_updates(&mut self) -> Option<WfmQueueUpdatedPayload> {
        if self.dirty_slugs.is_empty() && self.dirty_completed_origins.is_empty() {
            return None;
        }
        let slugs = std::mem::take(&mut self.dirty_slugs).into_iter().collect();
        let scopes = std::mem::take(&mut self.dirty_scopes).into_iter().collect();
        let completed_origins = std::mem::take(&mut self.dirty_completed_origins)
            .into_iter()
            .collect();
        self.last_flush = Instant::now();
        Some(WfmQueueUpdatedPayload {
            slugs,
            scopes,
            completed_origins,
        })
    }
}

#[derive(Clone, Default)]
pub struct WfmQueue {
    inner: Arc<Mutex<QueueInner>>,
    notify: Arc<Notify>,
}

impl WfmQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn status(&self, wfm: &Wfm) -> WfmQueueStatusPayload {
        let cd = wfm.cooldown_remaining_secs().await;
        let guard = self.inner.lock().await;
        guard.snapshot(cd, false)
    }

    pub async fn enqueue_specs(
        &self,
        app: &AppHandle,
        specs: Vec<QueueItemSpec>,
        scope: &str,
        priority: Priority,
        origin: Option<&str>,
        ttl_secs: i64,
    ) -> WfmQueueStatusPayload {
        let db = app.state::<LocalDb>();
        let wfm = app.state::<Wfm>();
        let now = now_unix();

        let filtered = filter_needed_specs(&db, specs, ttl_secs, now);
        let mut should_spawn = false;
        let snapshot = {
            let mut guard = self.inner.lock().await;
            let mut added_any = false;
            for (kind, slug) in filtered {
                if guard.enqueue_task(slug, kind, scope, priority, origin, ttl_secs) {
                    added_any = true;
                }
            }
            if priority >= Priority::Normal && guard.paused && !guard.pending.is_empty() {
                // Explicit manual / hotkey refresh unpauses the queue.
                guard.paused = false;
            }
            if !guard.pending.is_empty() && !guard.worker_running {
                guard.worker_running = true;
                guard.last_flush = Instant::now();
                should_spawn = true;
            }
            let cd = wfm.cooldown_remaining_secs().await;
            let snap = guard.snapshot(cd, false);
            if added_any || should_spawn {
                let _ = app.emit_to("main", "wfm-queue-status", &snap);
            }
            snap
        };

        if should_spawn {
            let queue = self.clone();
            let app_clone = app.clone();
            tokio::spawn(async move {
                queue.run_worker(app_clone).await;
            });
        } else {
            self.notify.notify_waiters();
        }

        snapshot
    }

    pub async fn set_active_scope(&self, app: &AppHandle, scope: &str) -> WfmQueueStatusPayload {
        let wfm = app.state::<Wfm>();
        let cd = wfm.cooldown_remaining_secs().await;
        let snap = {
            let mut guard = self.inner.lock().await;
            let trimmed = scope.trim();
            if !trimmed.is_empty() {
                guard.active_scope = trimmed.to_string();
            }
            guard.snapshot(cd, false)
        };
        if snap.remaining > 0 {
            let _ = app.emit_to("main", "wfm-queue-status", &snap);
        }
        snap
    }

    pub async fn set_paused(&self, app: &AppHandle, paused: bool) -> WfmQueueStatusPayload {
        let wfm = app.state::<Wfm>();
        let cd = wfm.cooldown_remaining_secs().await;
        let mut should_spawn = false;
        let snap = {
            let mut guard = self.inner.lock().await;
            guard.paused = paused;
            if !paused && !guard.pending.is_empty() && !guard.worker_running {
                guard.worker_running = true;
                should_spawn = true;
            }
            guard.snapshot(cd, false)
        };
        let _ = app.emit_to("main", "wfm-queue-status", &snap);
        if should_spawn {
            let queue = self.clone();
            let app_clone = app.clone();
            tokio::spawn(async move {
                queue.run_worker(app_clone).await;
            });
        } else {
            self.notify.notify_waiters();
        }
        snap
    }

    pub async fn clear(&self, app: &AppHandle, only_low: bool) -> WfmQueueStatusPayload {
        let wfm = app.state::<Wfm>();
        let cd = wfm.cooldown_remaining_secs().await;
        let (snap, dirty) = {
            let mut guard = self.inner.lock().await;
            guard.clear_pending(only_low);
            let dirty = guard.take_dirty_updates();
            let snap = guard.snapshot(cd, false);
            (snap, dirty)
        };
        if let Some(upd) = dirty {
            let _ = app.emit_to("main", "wfm-queue-updated", &upd);
        }
        let _ = app.emit_to("main", "wfm-queue-status", &snap);
        self.notify.notify_waiters();
        snap
    }

    async fn emit_status_snapshot(&self, app: &AppHandle, cooldown_secs: u64) {
        let snap = {
            let guard = self.inner.lock().await;
            guard.snapshot(cooldown_secs, false)
        };
        let _ = app.emit_to("main", "wfm-queue-status", &snap);
    }

    async fn run_worker(self, app: AppHandle) {
        let mut last_status_emit = Instant::now() - BATCH_EMIT_INTERVAL;

        loop {
            let cd = app.state::<Wfm>().cooldown_remaining_secs().await;

            enum Step {
                Finish(
                    Option<WfmQueueUpdatedPayload>,
                    Option<WfmQueueStatusPayload>,
                ),
                Paused(WfmQueueStatusPayload),
                Cooldown(WfmQueueStatusPayload),
                Run(QueuedTask, Option<WfmQueueStatusPayload>),
            }

            let step = {
                let mut guard = self.inner.lock().await;
                if guard.pending.is_empty() {
                    let dirty = guard.take_dirty_updates();
                    let done_snap = if guard.wave_total > 0 {
                        Some(guard.snapshot(0, true))
                    } else {
                        None
                    };
                    guard.in_flight = None;
                    guard.in_flight_label = None;
                    guard.paused = false;
                    guard.reset_wave_if_idle();
                    guard.worker_running = false;
                    Step::Finish(dirty, done_snap)
                } else if guard.paused {
                    guard.in_flight_label = None;
                    Step::Paused(guard.snapshot(cd, false))
                } else if cd > 0 {
                    Step::Cooldown(guard.snapshot(cd, false))
                } else if let Some(task) = guard.pop_next_task() {
                    let label = resolve_item_label(&app.state::<LocalDb>(), &task.slug);
                    guard.in_flight = Some(task.clone());
                    guard.in_flight_label = Some(label);
                    let maybe_snap = if last_status_emit.elapsed() >= BATCH_EMIT_INTERVAL
                        || guard.wave_done == 0
                    {
                        last_status_emit = Instant::now();
                        Some(guard.snapshot(0, false))
                    } else {
                        None
                    };
                    Step::Run(task, maybe_snap)
                } else {
                    guard.worker_running = false;
                    Step::Finish(None, None)
                }
            };

            match step {
                Step::Finish(dirty, done_snap) => {
                    if let Some(upd) = dirty {
                        let _ = app.emit_to("main", "wfm-queue-updated", &upd);
                    }
                    if let Some(snap) = done_snap {
                        let _ = app.emit_to("main", "wfm-queue-status", &snap);
                    }
                    return;
                }
                Step::Paused(snap) => {
                    let _ = app.emit_to("main", "wfm-queue-status", &snap);
                    self.notify.notified().await;
                }
                Step::Cooldown(snap) => {
                    let _ = app.emit_to("main", "wfm-queue-status", &snap);
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                        _ = self.notify.notified() => {}
                    }
                }
                Step::Run(task, maybe_snap) => {
                    if let Some(snap) = maybe_snap {
                        let _ = app.emit_to("main", "wfm-queue-status", &snap);
                    }

                    let follow_ups = {
                        let mut fut = std::pin::pin!(execute_task(&app, &task));
                        let mut tick = tokio::time::interval(Duration::from_secs(1));
                        tick.tick().await;
                        loop {
                            tokio::select! {
                                res = &mut fut => break res,
                                _ = tick.tick() => {
                                    let active_cd = app.state::<Wfm>().cooldown_remaining_secs().await;
                                    if active_cd > 0 {
                                        self.emit_status_snapshot(&app, active_cd).await;
                                    }
                                }
                            }
                        }
                    };

                    let now = now_unix();
                    let extra_filtered = if follow_ups.is_empty() {
                        Vec::new()
                    } else {
                        filter_needed_specs(
                            &app.state::<LocalDb>(),
                            follow_ups,
                            BACKFILL_STALE_SECS,
                            now,
                        )
                    };

                    let post_cd = app.state::<Wfm>().cooldown_remaining_secs().await;
                    let (flush_upd, flush_snap) = {
                        let mut guard = self.inner.lock().await;
                        guard.in_flight = None;
                        guard.in_flight_label = None;
                        guard.wave_done += 1;
                        for scope in &task.scopes {
                            if let Some(st) = guard.scope_stats.get_mut(scope) {
                                st.done = (st.done + 1).min(st.total);
                            }
                            guard.dirty_scopes.insert(scope.clone());
                        }
                        for orig in &task.origins {
                            if let Some(ot) = guard.origin_stats.get_mut(orig) {
                                ot.done = (ot.done + 1).min(ot.total);
                                if ot.done >= ot.total {
                                    guard.dirty_completed_origins.insert(orig.clone());
                                }
                            }
                        }
                        guard.dirty_slugs.insert(task.slug.clone());

                        for (kind, slug) in extra_filtered {
                            guard.enqueue_task(
                                slug,
                                kind,
                                "sets",
                                Priority::Low,
                                None,
                                BACKFILL_STALE_SECS,
                            );
                        }

                        if guard.last_flush.elapsed() >= BATCH_EMIT_INTERVAL
                            || !guard.dirty_completed_origins.is_empty()
                        {
                            last_status_emit = Instant::now();
                            (
                                guard.take_dirty_updates(),
                                Some(guard.snapshot(post_cd, false)),
                            )
                        } else {
                            (None, None)
                        }
                    };

                    if let Some(upd) = flush_upd {
                        let _ = app.emit_to("main", "wfm-queue-updated", &upd);
                    }
                    if let Some(snap) = flush_snap {
                        let _ = app.emit_to("main", "wfm-queue-status", &snap);
                    }
                }
            }
        }
    }
}

fn resolve_item_label(db: &LocalDb, slug: &str) -> String {
    if let Ok(Some(item)) = db.get_catalog_item_by_slug(slug) {
        if !item.name_ru.is_empty() {
            return item.name_ru;
        }
        if !item.name_en.is_empty() {
            return item.name_en;
        }
    }
    slug.to_string()
}

fn filter_needed_specs(
    db: &LocalDb,
    specs: Vec<QueueItemSpec>,
    ttl_secs: i64,
    now: i64,
) -> Vec<(QueueKind, String)> {
    let existing_sets: HashSet<String> = if specs.iter().any(|s| s.kind == "set") {
        db.list_prime_sets()
            .unwrap_or_default()
            .into_iter()
            .map(|r| r.set_slug)
            .collect()
    } else {
        HashSet::new()
    };

    let mut out = Vec::with_capacity(specs.len());
    let mut seen = HashSet::new();

    for spec in specs {
        let slug = spec.slug.trim().to_string();
        if !is_valid_slug(&slug) {
            continue;
        }
        let Some(kind) = QueueKind::parse(spec.kind.trim()) else {
            continue;
        };
        let dedup_key = format!("{}:{slug}", kind.dedup_group());
        if !seen.insert(dedup_key) {
            continue;
        }

        if ttl_secs > 0 {
            let min_ts = now - ttl_secs;
            let already_fresh = match kind {
                QueueKind::Orders => db
                    .get_price_cache(&format!("orders:{slug}"), min_ts)
                    .ok()
                    .flatten()
                    .is_some(),
                QueueKind::OrdersWithStatsFallback => {
                    let max_rank = db
                        .get_catalog_item_by_slug(&slug)
                        .ok()
                        .flatten()
                        .map(|i| i.max_rank)
                        .unwrap_or(0);
                    let info = resolve_cached_valuation_price(
                        db,
                        &slug,
                        max_rank,
                        slug.ends_with("_relic"),
                        ttl_secs,
                    );
                    info.price_updated_at.is_some_and(|ts| ts >= min_ts)
                }
                QueueKind::Stats => db
                    .get_price_cache(&format!("stats:{slug}"), min_ts)
                    .ok()
                    .flatten()
                    .is_some(),
                QueueKind::PrimeSet => existing_sets.contains(&slug),
            };
            if already_fresh {
                continue;
            }
        } else if kind == QueueKind::PrimeSet && existing_sets.contains(&slug) {
            continue;
        }

        out.push((kind, slug));
    }

    out
}

async fn execute_task(app: &AppHandle, task: &QueuedTask) -> Vec<QueueItemSpec> {
    let db = app.state::<LocalDb>();
    let wfm = app.state::<Wfm>();
    let watch_poller = app.state::<WatchPollerState>();
    let now = now_unix();

    match task.kind {
        QueueKind::Orders => {
            if let Ok(orders) = wfm.fetch_orders(&task.slug, task.priority).await {
                if let Ok(encoded) = serde_json::to_string(&orders) {
                    let _ = db.set_price_cache(
                        &format!("orders:{}", task.slug),
                        "orders",
                        &encoded,
                        now,
                    );
                }
                notify_watch_for_slug(app, &db, &watch_poller, &task.slug).await;
            }
            Vec::new()
        }
        QueueKind::OrdersWithStatsFallback => {
            let intact_only = task.slug.ends_with("_relic");
            let min_ts = if task.ttl_secs > 0 {
                now - task.ttl_secs
            } else {
                now + 1
            };

            let mut ask_opt: Option<i64> = None;
            let cached_orders = if task.ttl_secs > 0 {
                db.get_price_cache(&format!("orders:{}", task.slug), min_ts)
                    .ok()
                    .flatten()
            } else {
                None
            };

            if let Some(entry) = cached_orders {
                if let Ok(orders) = serde_json::from_str::<serde_json::Value>(&entry.payload_json) {
                    ask_opt = min_ingame_sell_price(&orders, intact_only);
                }
            } else if let Ok(orders) = wfm.fetch_orders(&task.slug, task.priority).await {
                ask_opt = min_ingame_sell_price(&orders, intact_only);
                if let Ok(encoded) = serde_json::to_string(&orders) {
                    let _ = db.set_price_cache(
                        &format!("orders:{}", task.slug),
                        "orders",
                        &encoded,
                        now_unix(),
                    );
                }
                notify_watch_for_slug(app, &db, &watch_poller, &task.slug).await;
            }

            if ask_opt.is_none() {
                let stats_fresh = task.ttl_secs > 0
                    && db
                        .get_price_cache(&format!("stats:{}", task.slug), min_ts)
                        .ok()
                        .flatten()
                        .is_some();
                if !stats_fresh {
                    if let Ok(stats) = wfm.fetch_statistics(&task.slug, task.priority).await {
                        if let Ok(encoded) = serde_json::to_string(&stats) {
                            let _ = db.set_price_cache(
                                &format!("stats:{}", task.slug),
                                "stats",
                                &encoded,
                                now_unix(),
                            );
                        }
                    }
                }
            }

            // Keep inventory_items.platinum in sync if the item is currently in user's inventory.
            if let Ok(inv_rows) = db.list_inventory() {
                if let Some(inv_row) = inv_rows.into_iter().find(|r| r.slug == task.slug) {
                    let max_rank = db
                        .get_catalog_item_by_slug(&task.slug)
                        .ok()
                        .flatten()
                        .map(|i| i.max_rank)
                        .unwrap_or(0);
                    let resolved =
                        resolve_cached_valuation_price(&db, &task.slug, max_rank, intact_only, 600);
                    if resolved.platinum.is_some() {
                        let _ = db.upsert_inventory_item(
                            &task.slug,
                            inv_row.quantity,
                            resolved.platinum,
                            now_unix(),
                        );
                    }
                }
            }

            Vec::new()
        }
        QueueKind::Stats => {
            if let Ok(stats) = wfm.fetch_statistics(&task.slug, task.priority).await {
                if let Ok(encoded) = serde_json::to_string(&stats) {
                    let _ = db.set_price_cache(
                        &format!("stats:{}", task.slug),
                        "stats",
                        &encoded,
                        now_unix(),
                    );
                }
            }
            Vec::new()
        }
        QueueKind::PrimeSet => {
            let mut follow_ups = Vec::new();
            if let Ok(data) = wfm.fetch_set_items(&task.slug, task.priority).await {
                if let Some(arr) = data.get("items") {
                    let parsed = parse_wfm_catalog(arr, now);
                    let mut req = BTreeMap::new();
                    for part in parsed {
                        if part.slug != task.slug {
                            req.insert(part.slug, part.quantity_in_set.max(1));
                        }
                    }
                    if !req.is_empty() {
                        if let Ok(json) = serde_json::to_string(&req) {
                            let _ = db.upsert_prime_set(&task.slug, &json, now);
                        }
                        if let Ok(inv_rows) = db.list_inventory() {
                            let owned_map: HashMap<String, i64> =
                                inv_rows.into_iter().map(|r| (r.slug, r.quantity)).collect();
                            let have: i64 = req
                                .iter()
                                .map(|(p, &n)| owned_map.get(p).copied().unwrap_or(0).min(n))
                                .sum();
                            let total: i64 = req.values().sum();
                            if have > 0 && (total - have) <= 2 {
                                follow_ups.push(QueueItemSpec {
                                    kind: "orders_48h".to_string(),
                                    slug: task.slug.clone(),
                                });
                                for part_slug in req.keys() {
                                    follow_ups.push(QueueItemSpec {
                                        kind: "orders_48h".to_string(),
                                        slug: part_slug.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            follow_ups
        }
    }
}

fn parse_priority(raw: Option<&str>) -> Priority {
    match raw {
        Some("high") => Priority::High,
        Some("normal") => Priority::Normal,
        _ => Priority::Low,
    }
}

#[tauri::command]
pub async fn wfm_queue_status(
    queue: State<'_, WfmQueue>,
    wfm: State<'_, Wfm>,
) -> Result<WfmQueueStatusPayload, String> {
    Ok(queue.status(&wfm).await)
}

#[tauri::command]
pub async fn wfm_queue_enqueue(
    app: AppHandle,
    queue: State<'_, WfmQueue>,
    specs: Vec<QueueItemSpec>,
    scope: String,
    priority: Option<String>,
    origin: Option<String>,
    ttl_secs: Option<i64>,
) -> Result<WfmQueueStatusPayload, String> {
    let prio = parse_priority(priority.as_deref());
    let ttl = ttl_secs.unwrap_or(BACKFILL_STALE_SECS).max(0);
    Ok(queue
        .enqueue_specs(&app, specs, &scope, prio, origin.as_deref(), ttl)
        .await)
}

#[tauri::command]
pub async fn wfm_queue_set_active_scope(
    app: AppHandle,
    queue: State<'_, WfmQueue>,
    scope: String,
) -> Result<WfmQueueStatusPayload, String> {
    Ok(queue.set_active_scope(&app, &scope).await)
}

#[tauri::command]
pub async fn wfm_queue_set_paused(
    app: AppHandle,
    queue: State<'_, WfmQueue>,
    paused: bool,
) -> Result<WfmQueueStatusPayload, String> {
    Ok(queue.set_paused(&app, paused).await)
}

#[tauri::command]
pub async fn wfm_queue_clear(
    app: AppHandle,
    queue: State<'_, WfmQueue>,
    only_low: Option<bool>,
) -> Result<WfmQueueStatusPayload, String> {
    Ok(queue.clear(&app, only_low.unwrap_or(false)).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_deduplicates_upgrades_priority_and_prioritizes_active_scope() {
        let mut q = QueueInner {
            active_scope: "sets".to_string(),
            ..QueueInner::default()
        };

        assert!(q.enqueue_task(
            "abating_link".to_string(),
            QueueKind::Stats,
            "daily",
            Priority::Low,
            None,
            86_400,
        ));
        assert!(q.enqueue_task(
            "ash_prime_systems_blueprint".to_string(),
            QueueKind::Orders,
            "portfolio",
            Priority::Low,
            None,
            86_400,
        ));
        // Duplicate orders slug from "sets" upgrades Orders -> OrdersWithStatsFallback without inflating total.
        assert!(!q.enqueue_task(
            "ash_prime_systems_blueprint".to_string(),
            QueueKind::OrdersWithStatsFallback,
            "sets",
            Priority::Low,
            None,
            86_400,
        ));
        assert_eq!(q.wave_total, 2);

        // Enqueue a Normal priority task in inactive scope "inventory".
        assert!(q.enqueue_task(
            "mesa_prime_chassis_blueprint".to_string(),
            QueueKind::OrdersWithStatsFallback,
            "inventory",
            Priority::Normal,
            Some("f10"),
            600,
        ));
        assert_eq!(q.wave_total, 3);

        // 1st popped: Normal priority task regardless of active_scope
        let t1 = q.pop_next_task().unwrap();
        assert_eq!(t1.slug, "mesa_prime_chassis_blueprint");

        // 2nd popped: Low task belonging to active_scope ("sets")
        let t2 = q.pop_next_task().unwrap();
        assert_eq!(t2.slug, "ash_prime_systems_blueprint");
        assert_eq!(t2.kind, QueueKind::OrdersWithStatsFallback);
        assert!(t2.scopes.contains("portfolio") && t2.scopes.contains("sets"));

        // 3rd popped: remaining Low task in "daily"
        let t3 = q.pop_next_task().unwrap();
        assert_eq!(t3.slug, "abating_link");
        assert!(q.pop_next_task().is_none());
    }

    #[test]
    fn clear_pending_only_low_preserves_normal_and_adjusts_totals() {
        let mut q = QueueInner::default();
        q.enqueue_task(
            "abating_link".to_string(),
            QueueKind::Stats,
            "daily",
            Priority::Low,
            None,
            86_400,
        );
        q.enqueue_task(
            "ash_prime_set".to_string(),
            QueueKind::OrdersWithStatsFallback,
            "inventory",
            Priority::Normal,
            Some("f10"),
            600,
        );
        assert_eq!(q.wave_total, 2);

        let removed = q.clear_pending(true);
        assert_eq!(removed, 1);
        assert_eq!(q.wave_total, 1);
        assert!(!q.scope_stats.contains_key("daily"));
        assert_eq!(q.scope_stats.get("inventory").unwrap().total, 1);
    }
}
