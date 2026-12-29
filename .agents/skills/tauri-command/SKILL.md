---
name: tauri-command
description: >-
  End-to-end checklist for adding or modifying a local Tauri v2 command in
  Warframe Eye, spanning SQLite storage, the WFM priority rate-limiter, Rust
  command registration, TypeScript types, LocalBackend adapter, and unit tests.
  Use whenever implementing a new backend feature or changing an invoke contract.
---

# Adding or Updating a Tauri Command (Warframe Eye)

Keep Rust commands and the Svelte frontend strictly typed and aligned end-to-end.

## Checklist

1. **Storage (`src-tauri/src/db.rs`):**
   - Use parameterized SQLite queries (`params![]`). Never interpolate user input into SQL.
   - If the schema changes, bump `SCHEMA_VERSION` and add an idempotent migration block inside a transaction (`PRAGMA user_version = N`).
   - Add an in-memory unit test using `LocalDb::open_in_memory()`.

2. **Network requests (`src-tauri/src/wfm.rs`):**
   - Route **every** `api.warframe.market` call through `Wfm` with the right `Priority`:
     - `Priority::High` — direct user action (`F9`, manual lookup, orderbook, order mutation).
     - `Priority::Normal` — batch user refresh (`F10`/`F11`, Daily «Обновить цены», manual watchlist check).
     - `Priority::Low` — background polling (watchlist timer, lazy prime set fetch).
   - Validate slugs/IDs (`is_valid_slug`, `is_valid_order_id`) and cache responses in `price_cache` or `kv_cache`.

3. **Domain logic & command (`src-tauri/src/<module>.rs`):**
   - Return `Result<T, String>` with user-friendly Russian error messages where shown directly in UI.
   - Put pure algorithms (parsing, EV, scoring, formatting) in testable functions and add `#[cfg(test)]` unit tests.
   - Register the command in `tauri::generate_handler![...]` inside `src-tauri/src/lib.rs` (and any new managed state with `.manage(...)`).

4. **TypeScript contract (`src/lib/types.ts` + `src/lib/backend.ts`):**
   - Define exact matching interfaces in `src/lib/types.ts` (note: Tauri v2 maps Rust `snake_case` command args to JS `camelCase`, while JSON response fields stay `snake_case` unless renamed with serde).
   - Expose a typed method on `LocalBackend` in `src/lib/backend.ts`. Never call raw `invoke` directly from UI components.

5. **UI & State (`src/lib/store.svelte.ts` / `src/components/*.svelte`):**
   - Keep UI text in Russian and `/w` whisper messages in English.
   - Handle errors cleanly via `store.handleError(...)` or inline error states.

6. **Verify:**
   - Follow the `lint-and-verify` skill (`pnpm run lint:ts`, `pnpm run check`, `pnpm run build`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked --lib`).
