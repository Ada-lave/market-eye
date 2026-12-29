---
name: lint-and-verify
description: >-
  Runs the full linting, formatting, type-checking, unit testing, and build
  verification suite for Warframe Eye (TypeScript/Svelte with oxlint and
  svelte-check, Rust with clippy and rustfmt). Use after editing code, before
  committing, or when diagnosing CI failures.
---

# Lint and Verify (Warframe Eye)

Run all relevant checks from the repository root after editing code or before committing.

## Quick Full Check

```bash
pnpm run lint:ts && pnpm run check && node --experimental-strip-types tests/migrateStorage.mjs && node --experimental-strip-types tests/trailing.mjs && node --experimental-strip-types tests/listingQueue.mjs && node --experimental-strip-types tests/inventory.mjs && pnpm run build && cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings && cargo test --locked --manifest-path src-tauri/Cargo.toml --lib && git diff --check
```

## Individual Checks

| Command | Purpose |
| --- | --- |
| `pnpm run lint:ts` | `oxlint --deny-warnings src tests` (TS + `.svelte` `<script>`) |
| `pnpm run check` | `svelte-check --tsconfig ./tsconfig.json` (Svelte templates + TS 7) |
| `pnpm run lint:rust` | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` |
| `pnpm run fmt:rust` | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` |
| `pnpm run build` | Production Vite bundle |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib` | Rust unit tests (db, wfm, matcher, catalog, relics, inventory, watchlist, daily, market, ocr) |
| `git diff --check` | Trailing whitespace / conflict markers |

## Guidelines

- **Zero warnings policy:** Both `oxlint --deny-warnings` and `clippy -D warnings` must pass cleanly.
- **Formatting:** `src-tauri/rustfmt.toml` sets `max_width = 100` and `Unix` newlines. Only format files you actually touched when fixing formatting.
- **Windows-only code:** On Linux, `#[cfg(windows)]` branches in `src-tauri/src/ocr.rs` are not compiled; rely on the `rust-windows` job in `.github/workflows/ci.yml` for final Windows verification.
- **Do not disable rules globally** to hide real bugs. Use a narrow `#[allow(clippy::...)]` only when a helper signature is intentionally constrained (e.g., internal OCR geometry functions).
