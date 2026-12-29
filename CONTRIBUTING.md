# Руководство для контрибьюторов / Contributing

Спасибо за интерес к Warframe Eye! Это полностью автономное Open-Source десктопное приложение на базе **Tauri v2 + Rust + Svelte 5**.

## Требования

- Node.js 22+ и `pnpm` 12+
- Rust `stable`
- На Linux для сборки Tauri: `webkit2gtk-4.1`, `gtk3`, `libappindicator`
- На Windows для OCR: стандартный `Windows.Media.Ocr` (опционально можно скачать модели `PP-OCRv5` прямо из настроек приложения)

## Локальный запуск и проверка

```bash
pnpm install --frozen-lockfile
pnpm run check
pnpm run build
pnpm run tauri dev
```

Unit-тесты фронтенда и Rust:

```bash
pnpm install --frozen-lockfile
pnpm run lint
pnpm run check
node --experimental-strip-types tests/migrateStorage.mjs
node --experimental-strip-types tests/trailing.mjs
node --experimental-strip-types tests/listingQueue.mjs
node --experimental-strip-types tests/inventory.mjs
pnpm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib
git diff --check
```

## Правила PR

- Держите изменения сфокусированными и покрывайте новую логику в `src-tauri/src/` unit-тестами.
- Соблюдайте общий rate-limiter Warframe Market через `src-tauri/src/wfm.rs` (`Priority::High / Normal / Low`).
- Не добавляйте центральные серверы, телеметрию, регистрацию или сбор пользовательских данных.
- Проверяйте совместимость с MIT при добавлении новых зависимостей.
- Для форматирования коммитов используйте Conventional Commits.
