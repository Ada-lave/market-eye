---
name: release
description: >-
  Prepares and validates an open-source release of Warframe Eye (version bumps
  across package.json, Cargo.toml, and tauri.conf.json, Cargo.lock sync,
  CHANGELOG notes, license audit, full lint/test checks, and tagging vX.Y.Z
  for GitHub Actions). Use when preparing a new release or release commit.
---

# Release Checklist (Warframe Eye)

Releases are built and published directly to GitHub Releases of this repository by `.github/workflows/desktop-release.yml` when a `v*` tag is pushed (no separate releases repo required).

## Steps

1. **Choose version (`X.Y.Z`):** follow SemVer.
2. **Bump version in all 3 manifests:**
   - `package.json` → `"version": "X.Y.Z"`
   - `src-tauri/Cargo.toml` → `version = "X.Y.Z"`
   - `src-tauri/tauri.conf.json` → `"version": "X.Y.Z"`
3. **Sync lockfile:**
   - Run `cargo test --manifest-path src-tauri/Cargo.toml --lib` once so `src-tauri/Cargo.lock` records the new package version.
4. **Update `CHANGELOG.md`:**
   - Move items from `## Unreleased` into `## X.Y.Z — <date>` (Russian, user-facing bullets).
   - Both `vite.config.ts` (in-app «Что нового») and `.github/workflows/desktop-release.yml` extract release notes from this exact heading format.
5. **License check (if dependencies changed):**
   - Run `cargo metadata --manifest-path src-tauri/Cargo.toml --format-version 1` and verify no AGPL/GPL crates were introduced.
   - Verify any new npm packages are compatible with MIT.
6. **Full verification:**
   - Run all checks from the `lint-and-verify` skill (`pnpm run lint:ts`, `pnpm run check`, JS tests, `pnpm run build`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked --lib`, `git diff --check`).
7. **Commit & tag:**
   - Validate the commit message with `conventional-commits`:
     `chore(release): vX.Y.Z`
   - Create annotated tag `git tag -a vX.Y.Z -m "Warframe Eye vX.Y.Z"`.
   - Ask the user before pushing (`git push origin main vX.Y.Z`).
8. **Post-release check:**
   - Confirm `Desktop Release` workflow succeeds, review the draft release notes, verify `latest.json` and signed `NSIS`/`MSI` assets are attached, and publish the release.
   - Required repository secrets: `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if encrypted).
