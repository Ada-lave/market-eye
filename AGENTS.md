# Warframe Eye

Эти инструкции действуют во всём репозитории. Warframe Eye — полностью автономное (standalone) Open-Source десктопное приложение для Warframe Market на базе **Tauri v2 + Rust + Svelte 5**.

## Где искать код

| Путь | Что здесь находится |
| --- | --- |
| `src/` | Фронтенд на Svelte 5 + TypeScript + Vite (`App.svelte`, `OverlayApp.svelte`, `ToastApp.svelte`, `components/`, `lib/`) |
| `src/lib/backend.ts` | Типизированный адаптер `LocalBackend` поверх Tauri `invoke` |
| `src/lib/store.svelte.ts` | Единое состояние приложения (без серверов, аккаунтов и торговых сигналов) |
| `src/lib/wfm.ts` | Прямые вызовы авторизованных команд Warframe Market (JWT из OS Keyring) |
| `src-tauri/src/db.rs` | Локальное хранилище SQLite (`rusqlite` bundled, WAL, миграции `user_version`) |
| `src-tauri/src/wfm.rs` | HTTP-клиент WFM с приоритетной очередью (`High` / `Normal` / `Low`) и защитой от HTTP 429 |
| `src-tauri/src/catalog.rs`, `matcher.rs` | Синхронизация `/v2/items`, кэш цен/статистики и нечёткий RU/EN-матчер OCR |
| `src-tauri/src/relics.rs` | Награды реликвий (`F9`), таблицы дропов WFCD и расчёт EV (`F11`) |
| `src-tauri/src/inventory.rs` | Киоск дукатов (`F10`) и сборщик Прайм-сетов |
| `src-tauri/src/watchlist.rs` | Список желаемого (ручная проверка по кнопке) |
| `src-tauri/src/daily.rs` | «Доход дня» (Синдикаты, Восфор, Варзия) со встроенным `daily_catalog.json` |
| `src-tauri/src/market.rs` | Поиск по каталогу, живой стакан и история 7/30/90д |
| `src-tauri/src/ocr.rs` | OCR (`Windows.Media.Ocr` / `PP-OCRv5 ONNX`) и захват экрана |
| `tests/` | JS unit-тесты (`migrateStorage`, `listingQueue`, `inventory`) |
| `docs/plans/` | Планы архитектурных изменений и новых фич |

## Разработка и проверка

```bash
pnpm install --frozen-lockfile
pnpm run lint:ts
pnpm run check
node --experimental-strip-types tests/migrateStorage.mjs
node --experimental-strip-types tests/listingQueue.mjs
node --experimental-strip-types tests/inventory.mjs
pnpm run build
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
git diff --check
```

## Инварианты

- **Без серверов и телеметрии.** Все данные хранятся локально в SQLite; JWT WFM хранится только в OS Keyring.
- **Rate-limit WFM.** Все запросы к `api.warframe.market` идут через общий `RateLimiter` в `src-tauri/src/wfm.rs`.
- **Лицензии.** Проект распространяется под MIT. При добавлении npm/Rust-зависимостей проверяйте отсутствие несовместимых копилефт-лицензий (AGPL/GPL).
- **Интерфейс.** Текст интерфейса — на русском; команды `/w` используют английское название предмета.
