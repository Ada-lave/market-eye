# Переход Warframe Eye в standalone Open-Source версию

Статус: `draft` · Обновлено: 2026-12-29

## Цель

Превратить Warframe Eye в полностью автономное (standalone) десктопное Open-Source приложение на базе **Tauri v2 + Rust + Svelte 5**:
- **Без торговых сигналов** — удаление ленты сделок, перепродажи/арбитража, скоринга и статистики прогнозов.
- **Без собственного сервера, регистраций и Telegram** — удаление Python-бэкенда, FastAPI/WebSocket, Telegram-бота, web-админки, инвайтов и TPM/DPoP-привязки устройств.
- **Прямая работа с публичными API** (Warframe Market v2/v1, WFCD Drop Tables, Warframe WorldState) и локальным хранилищем **SQLite** на машине игрока.
- **Чистый старт в новом публичном репозитории** под лицензией **MIT** в структуре **Pure Tauri** (всё приложение в корне репозитория).

## Решение

### Подтверждённые решения

1. **Вкладка «Рынок» (`MarketView`) — Вариант A.** Оставить поиск по каталогу WFM и карточку предмета (живой стакан `/v2/orders/item/{slug}`, графики 7/30/90 дней из WFM v1 `/statistics` с локальным кэшированием, добавление в «Желаемое» и быстрая продажа из «Инвентаря»). Глобальный треймап всего рынка убирается.
2. **Структура репозитория — Pure Tauri.** После удаления Python-бэкенда и web-админки содержимое `desktop/` переносится в корень репозитория (`src/`, `src-tauri/`, `tests/`, `package.json`, `pnpm-lock.yaml`, `vite.config.ts`, `tsconfig.json`, `index.html`).
3. **Лицензия — MIT.** В аудите npm-зависимостей и проверенных Rust-крейтов копилефт-лицензии AGPL/GPL не обнаружены (см. раздел «Аудит лицензий» ниже). Финальная проверка полного транзитивного дерева Rust-крейтов выполняется через `cargo-deny` / `cargo metadata` перед публикацией репозитория.
4. **История Git — новый публичный репозиторий.** Переход выполняется с чистым стартом без переноса приватной git-истории, с публикацией релизов через стандартный `GITHUB_TOKEN` в новом публичном репозитории.

### Целевая функциональность (100% локально в Desktop)

- **OCR-сканеры (`F9` / `F10` / `F11`) + автодетект `EE.log`** — `Windows.Media.Ocr` и опциональный `PP-OCRv5 ONNX`, прозрачный click-through оверлей, калибровка масштаба UI.
- **Реликвии (`F9`) и Мои реликвии (`F11`)** — журнал открытий, официальные таблицы дропов, живые цены наград, расчёт `EV Нетронутой` / `EV Сияющей`.
- **Инвентарь (`F10`) и Прайм-сеты** — локальный учёт прайм-деталей, оценка «платина vs дукаты», сборщик сетов (`Set Assembler`), массовое выставление на WFM.
- **Ордера WFM (ранее «Портфель»)** — прямое подключение к Warframe Market по локальному JWT (OS Keyring), управление ордерами, быстрое `-1/+1 пл.`, **Trailing Sell**, **Trailing Buy**, онлайн-статус WFM через WebSocket (`wfm_presence.rs`).
- **Желаемое (`WatchView`)** — локальный список до 50 предметов, фоновый опрос WFM по расписанию с учётом rate-limit, уведомления ОС + in-game toast + копирование `/w`.
- **Доход дня (`DailyView`)** — конвертеры Синдикаты → платина, Восфор (Arcane Dissolution EV) и Айя (Prime Resurgence через `worldState.php`) с локальным кэшированием цен.
- **Рынок (`MarketView`, Вариант A)** — поиск по каталогу WFM, живой стакан и графики истории цен за 7/30/90 дней.

### Что удаляется полностью

- **Python-бэкенд и бот:** `warframe_eye/` (включая `telegram/`, `api/`, `market/`, `domain/`, `services/`, `storage/`, `migrate.py`), `tests/`, `pyproject.toml`, `uv.lock`, `Dockerfile`, `compose.yaml`, `.dockerignore`, `.env.example`, `.env`.
- **Web-админка:** каталог `admin/`.
- **Серверные и сигнальные модули Desktop:**
  - `desktop/openapi.json`, `desktop/tools/openapi/`, скрипт `gen:api`, `src/lib/api.ts`, `src/lib/api-types.ts`, `src/lib/ws.ts`.
  - `LoginView.svelte`, `DealsView.svelte`, `DealInspector.svelte`, `DealToastCard.svelte`, `StatsView.svelte`.
  - `src-tauri/src/device_key.rs` и неиспользуемые криптозависимости (`p256`, а также `sha2`/`base64`/`getrandom`, если нигде больше не требуются).
  - Серверный режим `local` в `PortfolioView.svelte` (покупки из сигналов и запись продаж в серверную статистику).
  - В `SettingsView.svelte`: адрес сервера, Telegram, торговые сигналы, баланс/пороги перепродаж, тихие часы бота, чёрный список продавцов/предметов сигналов, кнопки «Выйти» / «Завершить все сессии».

### Этапы реализации

#### Этап 1. Локальное хранилище SQLite и расширение `wfm.rs`

- Добавить `rusqlite` с `features = ["bundled"]` (актуальная стабильная версия с crates.io) в `src-tauri/Cargo.toml`.
- Создать `src-tauri/src/db.rs` — инициализация `warframe-eye.sqlite3` (WAL) в `app_data_dir` и миграции таблиц:
  - `catalog_items` (кэш `/v2/items`: `id`, `slug`, `name_en`, `name_ru`, `ducats`, `vaulted`, `max_rank`, `tags`, `thumb`, `game_ref`, `parts_json`, `updated_at`);
  - `relic_drops` (кэш WFCD `relics.json`, TTL 24 ч);
  - `prime_sets` (составы прайм-сетов из `/v2/item/{slug}/set` с ленивым догрузом);
  - `price_cache` (кэш минимальных `ingame`-цен и 48h-статистики с TTL);
  - `inventory_items` (`slug`, `quantity`, `platinum`, `updated_at`);
  - `user_relics` (`slug`, `quantity`, `updated_at`);
  - `watchlist` (`id`, `slug`, `label`, `max_price`, `min_rank`, `variant`, `enabled`);
  - `kv_cache` (метаданные синхронизации, ротация Варзии `worldState.php`).
- Расширить `src-tauri/src/wfm.rs` публичными запросами через единый rate-limiter с приоритетами (~2.5 req/s + 429 cooldown): `fetch_catalog` (`/v2/items`), `fetch_set_items` (`/v2/item/{slug}/set`), загрузка `relics.json` (WFCD с фоллбэком на `drops.warframestat.us`) и `worldState.php`.

#### Этап 2. Перенос бизнес-логики из Python в Rust

Портировать алгоритмы из `warframe_eye/services/` в Tauri-команды с unit-тестами (`cargo test`):
1. **`catalog.rs` + `matcher.rs`** (из `warframe_eye/services/relics.py`): синхронизация каталога (TTL 24 ч), поиск по RU/EN/slug, нечёткий RU/EN-матчинг OCR-строк (нормализация кириллицы/латиницы, отсев UI-шума, распознавание Формы и количеств `2x`). Команды: `catalog_sync`, `catalog_search`, `catalog_lookup`.
2. **`relics.rs`** (из `relics.py` и `relic_catalog.py`): оценка наград реликвий (`F9`), синхронизация `relics.json`, парсинг кодов реликвий (`Лит/Мезо/Нео/Акси`), расчёт `EV Нетронутой` / `EV Сияющей`, CRUD в `user_relics` (`F11`).
3. **`inventory.rs` + `prime_sets.rs`** (из `relics.py` и `prime_sets.py`): оценка киоска дукатов (`F10`), сохранение/обновление/очистка `inventory_items`, сборщик Прайм-сетов (`delta = set_price - separate - missing_cost`).
4. **`watchlist.rs`** (из `watchlist.py`): CRUD списка желаемого + фоновая tokio-задача с антидублем, отправляющая событие `watch-alert` при `price <= max_price`.
5. **`daily.rs`** (из `daily.py` + встроенный `daily_catalog.json` через `include_str!`): расчёт Синдикатов, Восфора и ротации Варзии (Айя) с прогрессивным обновлением кэша цен из WFM `/statistics` и `/orders`.
6. **`market.rs`** (упрощённая замена `market_overview.py` — Вариант A): поиск по локальному каталогу, получение истории предмета за 7/30/90 дней напрямую из WFM v1 `/statistics` с кэшем в SQLite и живой стакан `/v2/orders/item/{slug}`.

#### Этап 3. Очистка и перестройка Svelte-фронтенда

- Удалить `api.ts`, `api-types.ts`, `ws.ts`, `LoginView.svelte`, `DealsView.svelte`, `DealInspector.svelte`, `DealToastCard.svelte`, `StatsView.svelte`, `device_key.rs`.
- Создать типизированный локальный адаптер `src/lib/backend.ts` поверх `invoke(...)` из `@tauri-apps/api/core` и собственных TypeScript-интерфейсов в `src/lib/types.ts`.
- Упростить `src/lib/store.svelte.ts`: убрать `user`, `token`, `serverUrl`, `wsConnected`, `tradingSignalsEnabled`, `deals`, `portfolio`, `stats`, `exclusions`, `login*`; `bootstrap()` сразу открывает основной интерфейс и инициализирует локальную БД, синхронизацию каталога, инвентаря, реликвий, желаемого и (если задан WFM JWT) ордера + `wfm_presence`.
- Обновить `src/lib/modules.ts` (убрать `deals` и `stats`):
  - *Торговля:* Ордера WFM (`portfolio`), Желаемое (`watch`)
  - *Аналитика:* Рынок (`market`), Доход дня (`daily`)
  - *Сканеры:* Реликвии (`relics`), Инвентарь (`inventory`)
- Переработать `MarketView.svelte` под Вариант A (поиск + карточка предмета со стаканом, графиками 7/30/90д, добавлением в «Желаемое» и продажей из «Инвентаря», без глобального треймапа).
- Упростить `PortfolioView.svelte` (только WFM-ордера + Trailing Sell/Buy) и `SettingsView.svelte` (только локальные настройки: WFM JWT, WFM Presence, Trailing Sell/Buy, OCR и калибровка, `EE.log`, горячие клавиши, оверлей и уведомления, обновления).
- Переименовать/упростить `DealToastApp.svelte` → `ToastApp.svelte` (только `StatusToastCard`), обновить окно и конфигурацию в `src-tauri/tauri.conf.json` и `src-tauri/src/lib.rs`.
- В `src-tauri/src/lib.rs` оставить `keyring` только для WFM JWT (убрать привязку к `server_url` и команды `device_key`).

#### Этап 4. Pure Tauri в корне, CI/CD, лицензия MIT и документация

- Удалить `warframe_eye/`, `admin/`, `tests/`, `pyproject.toml`, `uv.lock`, `Dockerfile`, `compose.yaml`, `.dockerignore`, `.env.example`, `.env`.
- Перенести содержимое `desktop/` в корень репозитория (Pure Tauri layout).
- Обновить `.github/workflows/ci.yml`: оставить проверки фронтенда (`pnpm install --frozen-lockfile`, `pnpm run check`, JS-тесты, `pnpm run build`) и Rust (`cargo test --locked --lib`, проверка компиляции Windows) + проверку лицензий транзитивных крейтов (`cargo-deny` или `cargo metadata`); убрать Python/Docker/admin/OpenAPI-джобы.
- Обновить `.github/workflows/desktop-release.yml` и `plugins.updater.endpoints` в `src-tauri/tauri.conf.json` под новый публичный репозиторий с использованием стандартного `GITHUB_TOKEN`.
- Добавить `LICENSE` (MIT), `CONTRIBUTING.md`, `SECURITY.md` (и при необходимости `.github/ISSUE_TEMPLATE/`).
- Переписать `README.md`, обновить `AGENTS.md`, `ROADMAP.md` и `CHANGELOG.md`.
- Выполнить полный аудит на отсутствие приватных доменов, токенов, Telegram ID и внутренних ссылок перед первым коммитом в новый публичный репозиторий.

### Аудит лицензий

Проверены прямые и транзитивные npm-пакеты из `desktop/package.json` / `desktop/node_modules`, а также ключевые Rust-зависимости (`Cargo.lock` / crates.io):

| Компонент | Лицензия | Примечание |
| --- | --- | --- |
| `@tauri-apps/*` | `MIT OR Apache-2.0` | Совместимо с MIT |
| `svelte`, `vite`, `marked`, `svelte-check`, `@sveltejs/*` | `MIT` | Совместимо с MIT |
| `echarts`, `typescript` | `Apache-2.0` | Совместимо с MIT |
| `dompurify` | `MPL-2.0 OR Apache-2.0` | Можно использовать под `Apache-2.0` |
| `lightningcss` (транзитивный, build-time) | `MPL-2.0` | Только на этапе сборки |
| `pure-onnx-ocr` (crates.io) | `Apache-2.0` | Совместимо с MIT |
| `rusqlite` (планируется, crates.io) | `MIT` | Bundled SQLite — Public Domain (без `bundled-sqlcipher`) |

- **AGPL / GPL** не обнаружены ни среди проверенных npm-пакетов, ни при полной проверке всех **703 транзитивных Rust-крейтов** (`cargo metadata`):
  - `Missing SPDX license field: []` (у всех крейтов указана лицензия).
  - Из copyleft/BSL присутствуют только `clipboard-win 5.5.0` (`BSL-1.0`), `error-code 3.4.0` (`BSL-1.0`) и `r-efi 5.3.0 / 7.2.0` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`, совместимо при выборе `MIT` или `Apache-2.0`).
  - Отдельно перед релизом убедиться, что скачиваемые пользователем веса `PP-OCRv5` не бандлятся в репозиторий.

### Риски и ограничения

- **Rate-limit Warframe Market (~2.5–3 req/s на IP):** нужна единая очередь с приоритетами в `wfm.rs` (высокий — `F9`/ручное действие, средний — `F10`/`F11`/«Доход дня», низкий — фоновый опрос «Желаемого» и Trailing Sell/Buy) и агрессивный локальный кэш в SQLite.
- **Холодный старт «Дохода дня»:** прогрев статистики ~30–100 предметов занимает ~15–40 сек в фоне — отображать прогресс и сохранять кэш на диске.
- **Совместимость `localStorage`:** сохранить ключи настроек OCR, хоткеев, оверлея и `trailing-sell` (`migrateStorage.ts`); устаревшие `server_url` и `deal_alert_settings` игнорировать/очистить.
- **Неуникальные названия и Windows-зависимости:** Linux-сборка не включает `windows`/`pure-onnx-ocr`, поэтому кросс-компиляция / `windows-latest` job в CI обязательна.

## Чеклист

- [x] **Этап 1:** добавить `rusqlite` (`bundled`), реализовать `db.rs` с миграциями и расширить `wfm.rs` приоритетным rate-limiter и публичными запросами (каталог, сеты, `relics.json`, `worldState.php`).
- [x] **Этап 2:** портировать `catalog.rs`, `matcher.rs`, `relics.rs`, `inventory.rs`, `prime_sets.rs`, `watchlist.rs`, `daily.rs`, `market.rs` в Rust и покрыть unit-тестами.
- [x] **Этап 3:** заменить `api.ts`/`api-types.ts`/`ws.ts` на `backend.ts`, переработать `store.svelte.ts`, `modules.ts`, `MarketView.svelte` (Вариант A), `PortfolioView.svelte`, `SettingsView.svelte`, `ToastApp.svelte`; удалить серверные/сигнальные экраны и `device_key.rs`.
- [x] **Этап 4:** удалить Python-бэкенд, `admin/` и Docker/env-файлы; перенести `desktop/` в корень репозитория (Pure Tauri).
- [x] Обновить `.github/workflows/ci.yml`, `.github/workflows/desktop-release.yml` и `plugins.updater.endpoints` под новый публичный репозиторий (`GITHUB_TOKEN`).
- [x] Выполнить полную проверку лицензий транзитивных Rust-крейтов (`cargo-deny check licenses` / `cargo metadata`) и добавить `LICENSE` (MIT), `CONTRIBUTING.md`, `SECURITY.md`.
- [x] Провести аудит на отсутствие приватных доменов, токенов, Telegram ID и внутренних ссылок.
- [x] Проверить `pnpm run check`, `pnpm run build`, JS-тесты (`migrateStorage`, `trailing`, `listingQueue`, `inventory`), `cargo test --locked --lib` (Windows-сборку проверить в CI на `windows-latest`).
- [ ] Проверить ключевые сценарии на чистом запуске без серверов/токенов: `F9`, `F10` (+ прайм-сеты), `F11`, «Желаемое», «Доход дня», «Рынок» (поиск + график 7/30/90д), «Ордера WFM» (JWT + Trailing Sell/Buy + Presence).
- [x] Переписать `README.md`, обновить `AGENTS.md`, `CHANGELOG.md`, `ROADMAP.md` (после ручной проверки перенести план в `docs/plans/archive/` со статусом `done`).
