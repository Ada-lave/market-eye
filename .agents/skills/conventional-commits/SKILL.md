---
name: conventional-commits
description: >-
  Formats and validates normalized git commit messages with Conventional Commits
  prefixes and Warframe Eye project scopes. Use whenever staging changes, creating
  a git commit, preparing a release commit, or checking commit message history
  in this repository.
---

# Normalized Git Prefix Commits (Warframe Eye)

Use Conventional Commits for every commit in this standalone Tauri repository.

## Format

```text
<type>(<scope>): <subject>
```

- `<scope>` is optional for cross-cutting changes (`<type>: <subject>`).
- Add `!` before `:` for breaking changes (`feat(tauri)!: change local db schema`).
- Keep the header line **≤ 72 characters**, lowercase after `: `, imperative mood, no trailing period.
- Use English by default; add an optional body separated by a blank line only when the *why* is non-obvious.

## Allowed Types

| Type | When to use |
| --- | --- |
| `feat` | New user-facing feature or Tauri command |
| `fix` | Bug fix |
| `refactor` | Code restructuring without behavior change |
| `perf` | Performance improvement |
| `style` | Visual/CSS polish or code formatting without logic change |
| `test` | Adding or updating tests |
| `docs` | Documentation (`README.md`, `ROADMAP.md`, `CHANGELOG.md`, `AGENTS.md`, `CONTRIBUTING.md`) |
| `build` | Build system, packaging, Tauri bundle config |
| `ci` | GitHub Actions workflows (`.github/workflows/`) and linting config |
| `chore` | Maintenance, dependencies, release version bumps |
| `revert` | Reverting a previous commit |

## Recommended Project Scopes

Pick the narrowest scope matching the changed files:

| Scope | Paths |
| --- | --- |
| `ui` | `src/components/`, `src/App.svelte`, `src/app.css` |
| `store` | `src/lib/store.svelte.ts`, `src/lib/backend.ts`, `src/lib/types.ts` |
| `wfm` | `src/lib/wfm.ts`, `src-tauri/src/wfm.rs`, `src-tauri/src/wfm_presence.rs` |
| `tauri` | `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json` |
| `db` | `src-tauri/src/db.rs` |
| `catalog` | `src-tauri/src/catalog.rs`, `src-tauri/src/matcher.rs` |
| `relics` | `src-tauri/src/relics.rs`, `src/components/RelicsView.svelte`, `src/components/MyRelicsPanel.svelte` |
| `inventory` | `src-tauri/src/inventory.rs`, `src/components/InventoryView.svelte`, `src/components/PrimeSets.svelte` |
| `watchlist` | `src-tauri/src/watchlist.rs`, `src/components/WatchView.svelte` |
| `daily` | `src-tauri/src/daily.rs`, `src-tauri/src/daily_catalog.json`, `src/components/DailyView.svelte` |
| `market` | `src-tauri/src/market.rs`, `src/components/MarketView.svelte`, `src/components/MarketItem.svelte` |
| `ocr` | `src-tauri/src/ocr.rs` |
| `overlay` | `src/OverlayApp.svelte`, `src/ToastApp.svelte`, overlay window config |
| `ci` | `.github/workflows/`, `.oxlintrc.json`, `src-tauri/rustfmt.toml` |
| `deps` | `package.json`, `pnpm-lock.yaml`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` |
| `release` | Version bumps and releases (`chore(release): v2.3.0`) |

## Workflow

1. Inspect staged/unstaged changes with `git status --short` and `git diff --stat`. Verify `.env`, secrets, and `data/` are **not** staged.
2. Run `git diff --check`.
3. If unrelated changes are mixed (for example, a bug fix and an unrelated docs/CI update), split them into separate atomic commits when practical.
4. Draft the header and validate it with [validate_commit.py](./scripts/validate_commit.py):
   ```bash
   python3 .agents/skills/conventional-commits/scripts/validate_commit.py "ci(lint): configure oxlint and clippy checks"
   ```
5. Commit with the validated message.

## Examples

- `feat(market): add 90-day volume bar series to item drawer`
- `fix(ocr): calibrate 21:9 reward crop geometry for Windows OCR`
- `refactor(db): batch catalog id lookups below sqlite param limit`
- `ci(lint): configure oxlint and clippy checks`
- `docs(readme): document local SQLite storage and shortcuts`
- `chore(release): v2.3.0`
