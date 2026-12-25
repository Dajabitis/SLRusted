# SLRusted / SLForge — единая сборка и упаковка

Статус: рабочее описание единой сборки; первоначальная реализация велась в ветке `feature/unified-build`. Это не запись текущей приёмки.
Цель: воспроизводимая сборка всего проекта из одной Git-ревизии без ручного
копирования компонентов между worktree. Push, merge в `main` и публикация
релизов — только с отдельного разрешения владельца.

## 1. Источник истины

Историческая исходная интеграционная ветка: `integration/morning-15.0-pb2`
(на момент создания документа — `94636f0f`). В ней были объединены:

- Core + принятые Parity-исправления;
- SLForge NextGen (Greenfield Host, NextGen runtime/contracts);
- DX-инструменты и SDK;
- Benchmark-инфраструктура (только для разработки и тестирования).

Правило: собирать можно только из чистого рабочего дерева точного интеграционного
коммита, прошедшего соответствующее ревью. Текущий SHA определяется из приёмочной
записи, а не из исторического имени ветки. Сборка не копирует файлы из других
worktree и не требует ручного переноса артефактов.

Параллельные ветки для разработки самой системы сборки:
`feature/unified-build` (этот документ, `build.ps1`, `build.sh`) и отдельные
ветки компонентов. Принятые изменения интегрируются в разрешённую рабочую ветку после ревью и проверки.

## 2. Версии и ABI

- Продуктовая версия — один файл `VERSION` в корне (сейчас `0.1.0-alpha.5`).
  Она должна совпадать с `[workspace.package].version` в `Cargo.toml`.
  Все упакованные компоненты получают одну продуктовую версию в метаданных:
  `release-manifest.json` серверного комплекта, `sdk-manifest.json`,
  `devtools-manifest.json`, строку `--version` ядра, `InformationalVersion`
  .NET-сборок (если задаётся через общий `Directory.Build.props`).
- ABI/SDK-контракт — отдельная ось: generation 2 (`apiVersion: 2`),
  `SLForge.SDK` assembly/file version `2.0.0`, ABI fingerprint таблиц.
  Это не продуктовая версия; менять её можно только осознанно и с проверкой
  совместимости. В манифестах фиксируются оба значения.
- Сборка обязана проверять совместимость ABI до упаковки: единый шаг
  `abi-check` (NextGen contract identity gate, `GameTables`/`abi_records`
  сверка, required slots, fingerprint). Несовпадение — ошибка сборки.

## 3. Канонические источники компонентов (без дублей)

| Компонент | Канонический источник |
| --- | --- |
| Ядро Rust (slrusted и workspace) | `crates/*`, корневой `Cargo.toml`/`Cargo.lock` |
| Greenfield Host | `slforge/greenfield/SLForge.Host.Game` |
| CoreCLR-компоненты | `slforge/greenfield/SLForge.Host.Loader`, `SLForge.Host.Packages` |
| NextGen runtime/contracts | `slforge/nextgen/SLForge.NextGen.{Contracts,Runtime}` |
| C# SDK | `slforge/SLForge.SDK` (+ сгенерированный `SLForge.Counter`) |
| Анализаторы | `slforge/analyzers/SLForge.Analyzers` |
| Rust SDK | `crates/sl-plugin-api`, `crates/slforge-modules` (`slforge-export`), публичная поверхность `sl-game::slforge_sdk` |
| Dev Tools | `tools/slforge-cli`, `templates/plugins`, `slforge/SLForge.ManifestTool`, `tools/slforge-inspector`, `tools/slforge-inventory`, валидаторы `tools/slforge-nextgen` |
| Упаковка/проверка | `tools/release/package.py`, `tools/release/verify.py`, `tools/build/*` |

Запрещено создавать вторые копии SDK, runtime или ABI-описаний. Плагинные
примеры и шаблоны могут дублировать исходники плагинов, но ссылаются на один
и тот же собранный SDK.

## 4. Точки входа

Пользовательские команды (одинаковый набор фаз на Windows и Linux):

```
./build.ps1 -Tests               # Windows: сборка runtime + тесты + 3 комплекта для текущего RID + verify
./build.ps1                      # без тестов (быстрая пересборка ради упаковки)
./build.ps1 -StrictFixtures      # строгий fixture-gate для упаковки (нужны PB2 data)
./build.ps1 -Smoke -Data <dir> -SmokeProfile <file>   # smoke-запуск сервера из свежего архива на данных
./build.ps1 -E2E                 # plugin create/build/install/run через SDK kit
./build.ps1 -E2E -E2EData <dir>  # то же с явным каталогом world data
./build.ps1 -SkipSdk             # только серверный комплект
./build.ps1 -SkipServer          # только SDK и Developer Tools

./build.sh --tests               # Linux: то же самое (bash)
./build.sh --strict-fixtures
./build.sh --smoke --data <dir> --smoke-profile <file>
./build.sh --e2e
```

Фазы (общий `tools/build/pipeline.py`):
`preflight` → `tests` (опционально) → `slforge` (SDK generation, Host, CoreCLR,
NextGen, C# SDK, Rust SDK, встроенный `abi-check`) → `server` (release-сборка
ядра с `rapier-parallel` + серверный комплект) → `sdk` (SDK и Developer Tools) →
`verify` (архивы, sidecar-манифесты, checksums, allowlist/denylist) и опционально
`smoke` (запуск сервера из архива на данных). `--e2e` запускает плагинный
E2E на упакованном SDK. Clean-folder приёмка и независимый повтор выполняются
отдельными скриптами приёмки на готовых архивах.

Тяжёлые операции — по одной за раз (`--jobs 2` для cargo), только loopback,
без Central Server и публикации.

## 5. Сборка по платформам

- Core: `cargo build --release --locked --offline -p slrusted --jobs 2 --features rapier-parallel`
  (без `rapier-parallel` loopback-конфиг не работает — проверено при приёмке).
  Остальные крейты, нужные для SDK/инструментов, собираются `--locked --offline`.
- SLForge: `cargo run --locked --offline --jobs 2 -p slforge-modules --bin slforge-export -- ...`
  (генерация SDK), затем `dotnet publish` Host/NextGen/SDK под нужный RID;
  C# SDK/анализаторы — `dotnet build`; для Linux — WSL или Linux-раннер с
  `DOTNET_ROOT`/`PATH` из окружения.
- Dev Tools: Python CLI (`tools/slforge-cli`), `SLForge.ManifestTool`,
  анализаторы; шаблоны из `templates/plugins`.
- Результаты сборки складываются в `artifacts/build/<rid>/` (не коммитятся).
- .NET-сборки: `dotnet publish -c Release -r <rid> --self-contained false`.
  Native-компонент SLForge использует nethost/hostfxr; self-contained приложения
  этот API не поддерживает. На целевой машине требуется совместимый .NET 8 x64.
  Требуемый framework и версия фиксируются из runtimeconfig в `slforge/manifest.json`
  и `release-manifest.json`. Обычный FDD-комплект не содержит отдельную установку .NET.
  Опциональный private kit включает проверенный официальный runtime своего RID
  (текущий квалифицированный вход 8.0.34), manifest и лицензии. При упаковке
  передаются оба параметра private runtime archive/receipt, в пример конфигурации
  записывается `dotnet_root = "slforge/dotnet"`. Явно выбранный отсутствующий или
  некорректный root приводит к отказу SLForge, без перехода на глобальный runtime.
  Private kit остаётся FDD, не SCD. См. [подробности](../tools/build/README.md).
  .NET 8 снят с поддержки Microsoft 10.11.2026
  ([официальный lifecycle](https://learn.microsoft.com/en-us/lifecycle/products/microsoft-net-and-net-core),
  [.NET 8](https://dotnet.microsoft.com/en-us/download/dotnet/8.0)); это промежуточный
  контур совместимости, не разрешение production-развёртывания.
- Воспроизводимая .NET-сборка: SDK ровно 8.0.428, как в `slforge/global.json`
  (rollForward disable, allowPrerelease false). SDK нужен для разработки/сборки,
  не равен runtime. Windows Developer Mode требуется для строгих CLI symlink-тестов
  без elevation, а не для запуска сервера. Для Linux x86-64 проверяются системные
  зависимости и права исполнения; минимальная версия glibc и матрица дистрибутивов
  пока не квалифицированы.

## 6. Комплекты поставки

Один нативный прогон выпускает три архива соответствующего RID: серверный, SDK и
Developer Tools. Windows/Linux — отдельные прогонки; список ниже охватывает оба RID.

1. `SLRusted-v<ver>-windows-x86_64.zip`
   — `slrusted.exe`, `slforge/` (host payload для win-x64, `nethost.dll`,
   `plugins/README.md` (только документация; плагины в штатных AppData scopes), `payload-manifest.json`), launcher,
   `slrusted.example.toml` (с включённым `[slforge]`), `INSTALLATION.md`,
   `CHANGELOG.md`, `LICENSE-NOTICE.txt`, `THIRD-PARTY-NOTICES/`,
   `release-manifest.json` (секция `slforge` с ABI и версией).
2. `SLRusted-v<ver>-linux-x86_64.tar.gz` — то же для Linux (`libnethost.so`).
3. `SLForge-SDK-v<ver>.zip` — C# SDK DLL/XML, сгенерированная контрактная
   сборка, анализаторы, Rust SDK (исходники крейтов и/или публичные артефакты),
   документация, `sdk-manifest.json`.
4. `SLForge-DeveloperTools-v<ver>.zip` — CLI `slforge`, шаблоны,
   ManifestTool, инспектор/инвентарь, валидаторы контрактов, документация,
   `devtools-manifest.json`.

Для каждого архива рядом в `dist/` пишется sidecar `<имя>.json`; общий
`SHA256SUMS.txt` и `release-manifest.json` собираются шагом `verify`.
Готовые архивы никогда не перезаписываются молча.

Не входят в комплекты: `data/` (закрытые ассеты), приватные ключи,
`benchmarks/` и `slforge/lab/` (остаются инфраструктурой разработки),
`experiments/`, тестовые фикстуры.

## 7. Проверки

- `abi-check`: generation 2, fingerprint, GameTables/abi_records, слоты.
- Tests: принятые наборы; при `-StrictFixtures` — строгий fixture gate;
  без данных — явная маркировка `NOT RUN` (не тихий PASS).
- Package verify: распаковка, сверка allowlist/denylist, SHA-256,
  соответствие `release-manifest.json` коммиту и версии, отсутствие
  `data/`, ключей, bench/lab.
- Smoke: `slrusted --version`, запуск сервера на loopback, чтение конфигурации;
  clean-folder install в новую пустую директорию.
- Plugin E2E: распаковать `SLForge SDK`, создать плагин из шаблона, собрать
  его против **экспортированного** SDK, установить в чистую установку сервера,
  запустить сервер в default-config, убедиться, что плагин загружен и его
  команда/событие работает; зафиксировать raw-логи и `plugin.json`.

## 8. Воспроизводимость

- Требуется чистый Git HEAD; записывается commit SHA.
- `cargo --locked --offline`, `dotnet` без внешних пакетов (или с
  зафиксированным NuGet-кэшем), `SOURCE_DATE_EPOCH` для архивов.
- Детерминированный порядок файлов и timestamps в архивах (как в
  `tools/release/package.py`).
- Итоговые `SHA256SUMS.txt` и `release-manifest.json` в `dist/`.
- Повторная сборка из той же ревизии на той же платформе должна давать
  те же архивы (кроме окружения/toolchain-версий, которые фиксируются).

## 9. Ограничения

- Никаких push/merge-main/release без отдельного разрешения.
- Не интегрировать непроверенные изменения; NextGen уже принят (Stage 4
  ACCEPTED, bounded) и присутствует в интеграционной ветке.
- B2 не интегрировать. Stage 4 не переоткрывать без причины.
- Тяжёлые процессы — по одному (файл `Locks/HEAVY-LOCK.md` в координации).
