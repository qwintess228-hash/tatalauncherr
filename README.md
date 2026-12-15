# Tata Launcher

Minecraft Java лаунчер на Tauri v2 + React + Tailwind.

## Сборка
1. Загрузите репозиторий на GitHub.
2. Actions -> Build Tata Launcher -> Run workflow (или `git tag v0.1.0 && git push --tags`). Готовый установщик `.exe` лежит в artifacts / Releases.

## Обязательно настроить
- **Microsoft-вход:** зарегистрируйте приложение в Azure (Entra ID), тип «Personal accounts», включите «Allow public client flows», добавьте секрет репозитория `MS_CLIENT_ID`. Приложению нужно одобрение Mojang для Minecraft API.
- **CurseForge:** ключ уже зашит как значение по умолчанию; можно переопределить секретом `CURSEFORGE_API_KEY`.
- **Автообновление:** `npx tauri signer generate -w key.txt`; публичный ключ вставьте в `plugins.updater.pubkey` и замените `YOUR_NAME` в endpoints (`tauri.conf.json`), поставьте `createUpdaterArtifacts: true`, приватный ключ добавьте в секрет `TAURI_SIGNING_PRIVATE_KEY`.
- Фон по умолчанию (`public/bg.jpg`) сгенерирован процедурно; замените его своим аниме/сакура-артом.

Локально: `npm install && npm run tauri dev`.
