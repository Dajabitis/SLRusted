# SLForge · передача от 14 декабря 2026

## Публичный SDK: текущая ветка

Рабочий каталог `D:\SLRusted-events-expansion`, ветка
`feature/slforge-events-expansion`, база до смены интерфейса `f9b19464`.
Текущий HEAD проверяйте через `git rev-parse HEAD`. [Первый плагин](../../../slforge/README.md),
[контракт и миграция](../../SLFORGE.md), [проверенные результаты](../../../STATUS.md).
Старые каталоги, ABI и команды из заметок ниже не являются текущей инструкцией.

- Собирайте сервер, хост, SDK и плагины из одного среза. Managed ABI **22**,
  манифест **1**, 75 слотов Gameplay, 77 событий. Проверка поколения добавлена
  в `custom_item_unregister_type`. Фингерпринт таблиц `fnv1a64:7e64d02e966f7de4`
  не заменяет проверку версий и ручных структур.
- `Events.Player.Joined` доставляется при безопасной обработке очереди; в лобби
  приветствовать можно, выдавать предмет стоит только живому игроку.
  `Events.Player.Hurting` синхронно принимает решение по снимку. При включённом
  God Mode игровой код возвращается **до** этого обработчика.
- Снимайте активные плагины в контексте владельца, пока доступна игровая сессия.
  Не приравнивайте уничтожение процесса или выгрузку CLR без контекста игры
  к проверенной очистке активного мира. Rust-модули подключаются статически.
- Используйте только `D:\SLRusted-build-cache\target` и `--jobs 2`, без параллельных
  тяжёлых сборок. Windows: существующие зависимости .NET 8, локальные данные
  15.0 и настоящий `nethost.dll`. См. [проверки](../../SLFORGE.md#проверка-публичного-sdk).
  Проверка SDK с имитированными вызовами и прогон через серверное ядро дают
  разные гарантии. Ни то ни другое не подтверждает приёмку клиентом.

## Архивный срез от 12 декабря 2026

Ниже сохранён контекст прежней ветки, а не указание переключиться на неё.

### Прежний стартовый каталог

Работай в **D:\SLRusted-alpha3**, ветка **codex/slforge-plugin-api**; базовый HEAD для отсчёта — `d99c2e7`, текущий уточняй `git rev-parse HEAD` (после checkpoint — несколько локальных коммитов, см. «Что реально проверено»). Цель ветки — SCP:SL 15.0.0 Public Beta / Alpha 5. В D:\SLRusted-new-main другой checkout.

**Реализация находится только в рабочей директории.** Коммита, push и тега нет. При переключении на эту ветку в другом checkout код не появится. Сначала выполни команды ниже. Учитывай новые файлы, которые не показывает обычный git diff. Если их нет, запроси исходный рабочий каталог. Не распаковывай v4 поверх текущей реализации, не запускай reset/clean.

~~~powershell
Set-Location D:\SLRusted-alpha3
git status -sb --untracked-files=all
git rev-parse HEAD
git diff --stat
Get-Item target | Select-Object FullName,Target
Get-PSDrive C,D
~~~

Прочитай AGENTS.md в alpha3, STATUS.md, PLAN.md, docs/ARCHITECTURE.md и [спецификацию SLForge](../../SLFORGE.md), особенно §§ 3, 4, 7–10. Владелец отдельно поручил начать SLForge в рабочей ветке. Статус Phase 2 не менялся. Для навигации сначала используй codebase-memory-mcp, обнови индекс alpha3 после правок. Общайся с владельцем по-русски, код и README пиши по-английски.

## Поручение владельца

Довести платформу для C# и Rust до удобства LabAPI и EXILED. Сохранять единое авторитетное состояние Rust, owner-thread, EventBus, ResourceGate и проверку поколений. Не переносить Unity, Harmony или вторую модель мира. Публичный SDK v4 ещё не опубликован, неудачные интерфейсы можно менять. Низкоуровневый ABI скрывать, контракты выводить из одного источника через slforge-export. После каждой подсистемы **собрать и протестировать её до перехода к следующей**. Нужны реальные сценарии с включённым и отключённым SLForge.

Исходники для сравнения на этой машине

- C:\Users\Finor\Downloads\SLForge-gameplay-api-v4.zip — входной пакет. Уже распакован в alpha3 и изменён.
- C:\Users\Finor\source\repos\EXILED\EXILED — Plugin<TConfig>, обработчики и EventArgs.
- D:\SCP14\SCPSL-Unity\Assets\Scripts\LabAPI\LabApi — LabAPI 14.1.3.
- D:\SCP14\1428\SCP-Secret-Laboratory-Decompilation\Assets\Scripts\Assembly-CSharp\LabApi\LabApi — LabAPI 14.2.8.
- Эти проекты использовались выборочно для изучения формы API. Правила игры и значения проверяй по локальным DLL, схеме и данным **15.0**. Не копируй декомпиляты, приватные данные, ключи или логи в Git.

## Состояние кода

В alpha3 до этой работы уже были CLR-хост, базовый ABI 2, модули, генератор сервисов, EventBus, ResourceGate и handles. Интегрирован пакет v4. Его наличие не означает проверки всех операций. Дополнительно к v4 сделаны общий источник контрактов, генерация таблиц, проверка расхождений и сквозной игровой тест.

| Где | Что смотреть |
|---|---|
| crates/slforge-inprocess/src/abi_records.rs, abi_tables.rs, production.rs | 19 структур и 97 функций в PlayerApiV1 (7), GameplayApiV1 (75, включая Custom Effects и broadcast/damage/raycast/hitboxes/center_of_mass/raycast_players), WorldApiV1 (15). Rust-типы объявляются макросами. Отдельно согласуются расширения базового ABI. |
| crates/slforge-modules/src/bin/slforge-export.rs | Режим --game-tables создаёт slforge/SLForge.SDK/GameTables.g.cs. Не редактируй результат вручную. Тест managed_game_tables_match_host сверяет текст генерации. Базовые вызовы, часть событий и enum ещё описаны вручную. |
| crates/slrusted/src/slforge.rs, crates/slrusted/src/slforge/gameplay.rs, crates/slrusted/src/slforge/world_api.rs, main.rs | Runtime, выдача и очистка контекста в command_with_game_api, проверки handles, Rust-операции и обработка очереди. Живой доступ только в разрешённой фазе. |
| crates/sl-game/src/session.rs, session/admin.rs, admin_toys.rs, pickups.rs, crates/sl-net/src/world.rs | Изменения v4 в игровых операциях и адресной репликации. Отдельно проверить очистку объектов и поведение без плагинов. |
| crates/sl-plugin-api/src/lib.rs, crates/slforge-inprocess/src/resources.rs | Rust EventBus, RoleChangeCompleted, группы подписок, PluginEpochs, ResourceGate. Полного общего жизненного цикла двух языков пока нет. |
| slforge/SLForge.InProcess/PluginManager.cs, EntryPoint.cs | Загрузка из теневой копии, проверка кандидата, unload/reload, попытка повторной активации старого кода при ошибке. Состояние и побочные эффекты автоматически не откатываются. |
| slforge/SLForge.SDK/Plugin/Plugin.cs, Plugin/OwnerQueue.cs, Plugin/Commands.cs | Виртуальные обработчики, Plugin<TConfig> (метаданные Name/Author/Version, scoped Log, конфиг), RunOnServerAsync(Action). Очередь на экземпляр, максимум 64 задания. Stop отменяет ожидающие задания. Не блокируй owner-thread ожиданием задачи, не передавай async void. Фоновые задачи целиком не контролируются. Команды: Context.Commands/Plugin.Commands, регистрация привязана к экземпляру/поколению. |
| slforge/SLForge.SDK/ (папки Features/Players, Features/Roles, Features/Items, Features/Effects, World, Events, Plugin, Native, Exceptions; namespace по папке `SLForge.SDK.<Folder>`, EntityHandle в корне, GameTables.g.cs в корне SDK) | Player с Role/Stats/Inventory/Effects/Movement, Item/Firearm/Effect фасады, Door/Pickup/AdminToy/Room — identity-фасады поверх *Snapshot. ClientWorld и World API требуют дополнительных проверок; специализированные роли и перезарядка — только при появлении ABI. |
| Команды (LocalAdmin-интеграция, SLFORGE.md §7.4) | Rust: PluginCommandAttempt на EventBus; miss-dispatch в RA/server-console/client-console/Query (`crates/sl-game/src/admin/mod.rs`, helper `plugin_command`). Managed: HostPluginCommand + PluginManager.PluginCommand, built-in всегда выигрывает, первый загруженный плагин выигрывает среди плагинов. Permission-гейт подключён (builtin-имя, unknown=fail-closed). |
| tools/slforge/ | local_admin.py и test_local_admin.py пришли из пакета. В этом проходе не проверялись. |

## Что реально проверено на Windows

- Коммиты этой ветки: `67c3234` checkpoint v4, `14bb571` переработка объектной модели и папок, `6be1e50` команды плагинов, `e8a223f`/`4bfad9b`/`082bf5e`/`4f32cd9`/`fca1275` — два круга ревью с исправлениями (incarnation/хэндлы/ABI-handshake/service-pending/shared/shutdown, identity-фасады, Try-контракт, scheduler, broadcast, permissions, namespace-split, NativeV1→Native, cross-world хэндлы, tagged ABI-вызовы), `a6b4d28` очистка объектов плагина + typed BeforeDamage + Damage/Raycast API, `63da2f3` Rust-модули на общей шине, `f2d7036` пример HelloPlugin + README. Push не делался.
- **Проверено на этой машине:** 200 утверждений SDK на имитации ABI (`dotnet run slforge/tests/SLForge.SDK.Tests`); `managed_game_tables_match_host`; LiteNetLib interop 2 passed с `SL_MANAGED` на Dedicated 15.0; `cargo fmt --check`; адресные sl-game тесты (`spawn_flags`, `slforge_role_inventory_effect_lifecycle` — в тесте исправлена проверка резерва: сначала выдаётся FSP-9, т.к. `reserve_ammo_of` видит только переносимые стволы; `plugin_command_attempt_dispatches_on_miss_only`). Полный workspace и строгий Clippy ещё не перезапускались на этом HEAD — не объявлять зелёным.
- **Сквозной тест прошёл повторно** — `managed_gameplay_round_trip` (ручной эквивалент run-gameplay.ps1, т.к. PS 5.1 ломается на stderr cargo): pending work при reload/unload/load, C# назначает Scientist, одно событие роли, здоровье 73, затем Rust dispatch команды `roundtrip-hello` до C# handler'а с ответом. Офлайн; клиентскую репликацию и все операции World API не доказывает.
- Примеры Weather/Unified требуют генерацию Counter SDK (`$(SLForgeCounterSdk)`, шаг run-unified.ps1) — без неё не собираются, к SDK-перемещениям отношения не имеет. Пример `examples/HelloPlugin` собирается напрямую и покрывает typed events/commands/scheduler/broadcast.
- **Ночной прогон (HEAD после `a72fc5c`):** workspace clippy `--locked --workspace --all-targets -D warnings` — чисто; `cargo fmt --check` — чисто; SDK-тесты 228 PASS; managed round-trip PASS (включая unload-assert). Полный workspace без `sl-bot`: **2163 passed / 5 failed / 5 ignored**. Все 5 падений — `slrusted/tests/server_ops::config_hot_reload_during_an_active_round` и 4 теста `smoke.rs`, одна причина: тест-клиенты шлют захардкоженную preauth-версию 14.2.9, сервер 15.0 отвечает `VersionMismatch (3)` (видно в серверном логе), challenge не приходит. Код preauth/версий SLForge не трогал — предсуществующее расхождение тест-клиентов с данными 15.0, не регрессия. `sl-bot --test load` (2 теста) падает по той же причине (`no preauth challenge`). Strict-режим по oracle-фикстурам отдельно не гонялся: без них strict обязан падать, а не зеленить.
- **Раунд качества SDK/ABI (HEAD после `ca157ea`):** `76ba986` единый EventChannel (COW-снапшоты, staged rollback), PlayerIncarnationIdentity, очередь EffectStateChanged в effects store; `9a2d0f8` layout-пины; `8a889cf` кэшированные error-делегаты + бенч; `46af76d` генерация layout-проверок/манифеста/fingerprint + `--game-tables-check`; `c86a208` sentinel-safe BeforeDamage + victim identity, липкий Cancel, lease диспетчера, tombstones подписок, interest-dirty flush, MANAGED_ABI_VERSION=3; `3e61932` PlayerDied в kill_with_drops, PlayerHealed в set_health, Hypothermia только через store, BeforeDamage до death-saves; `ca157ea` committed-bool в цепочке ролей (escape/SCP-1509 гейты), TagScope, CI-шаги. **Проверено:** SDK-тесты 255 PASS; бенч канала 0/1/10/100 = 30/58/330/965 ns, 0 B/event (staged 1/10 = 107/391 ns) — числа только канала, не PluginManager end-to-end; `cargo fmt --check` чисто; workspace Clippy чисто; managed round-trip PASS; workspace без sl-bot **2170 passed / 6 failed / 5 ignored** — 5 прежних preauth (14.2.9 тест-клиенты) + `item_templates_match_official_server` (пустые имена в извлечённых items.json против oracle DLL — данные, не SLForge). `--game-tables-check`: чистый PASS, ручная правка GameTables.g.cs даёт exit 1, регенерация восстанавливает. Известные остатки: PlayerHealed не видят прямые записи здоровья в части SCP/item-обработчиков; fingerprint только диагностика (warn), base GameApi не в манифесте; Native*-структуры событий — ручные зеркала (пинятся тестами и static ctor EntryPoint); Linux x64 runtime не проверялся.
- **Ловушка окружения:** target — symlink на `C:\Users\Finor\SLRusted-alpha2-validation\target`. После распаковки zip mtime старых файлов вводили cargo в заблуждение (stale rlib без plugin_* методов). Лечение: обновить mtime у изменённых .rs (или `cargo clean -p <pkg>`; в этот раз clean снёс ~55 GiB кэша — место на C: освободилось, общий кэш второго агента придётся пересобирать). Не запускать два cargo параллельно.
- Локальные журналы в %TEMP% (slforge-*.log, rt-*.log). Не включать в коммит. Клиент и Central Server не запускались.

- **Раунд расширения событий (feature/slforge-events-expansion от e409714):** typed Connection события, полное покрытие PlayerHealed, ItemPickedUp/Dropped/Selected/Removed + ItemUse lifecycle, ShotFired/AttachmentChanged/Reload lifecycle всех механизмов, Door/Elevator/Locker, RoundStarted/Ended/WaveSpawned/WarheadStarted/Detonated, AbilityUsed для всех SCP. MANAGED_ABI_VERSION поднят до 10 (NativeDamage victim fields, NativeRoleChanged reason, NativeItemEvent/ItemUse/ShotFired/AttachmentChanged/ReloadEvent/WorldEvent/RoundEvent/AbilityUsed). **Проверено:** strict workspace **2347 passed / 0 failed / 5 ignored** (incl. sl-bot), round-trip PASS, SDK 270 assertions, listener-гейты interest bits расширены до 21 события. Осталось: cancellable Before* для pickup/door/use/shot, AdminToy/Landline/Generator/Tesla/decontamination события, per-ability payload, PlayerHealed для прямых stat-записей прочих обработчиков.
## Ближайшие шаги в порядке выполнения

1. **Команды: help и динамические права.** Permission-гейт уже подключён (builtin-имена, fail-closed). Осталось: записи плагин-команд в help/дамп команд и подключение `register_permission` для кастомных имён (аллокатор ужесточён, но не подключён к resolver'у).
2. **Plugin-manager операторская поверхность.** Структурные `slforge list/info` через host ABI (сейчас list печатается в stderr), enable/disable с персистентностью, metadata.json по scope с SHA-256 (локальная установка/удаление; онлайн — только с подтверждением в духе LocalAdmin). См. SLFORGE.md §7.4.
3. **Логи плагинов.** Sink из managed в Rust Logger + файлы `SLForge/logs/<port>/`, `log tail`, ротация/Retention ServerLogs. Сейчас Plugin.Log пишет в Console.Error мимо Rust-логгера.
4. **Следующие события по реестру.** Player lifecycle и RoleChanged уже типизированы; осталась типизированная подписка BeforeDamage (сейчас virtual-only) и новые семейства (Item/Damage/Door/Round) — каждая вертикаль: Rust точка, managed args, тест. Не делать Firearm/Role-специализации без ABI-подпитки.
5. **Общий жизненный цикл C# и Rust.** Согласовать PluginEpochs, группы EventBus, отмену задач и очистку ресурсов при ошибке, выгрузке и замене. Публичный Rust SDK и горячая замена нативного кода остаются незавершёнными; границу нативной загрузки — по §7 до реализации.
6. **Закрыть проверки.** Полный strict workspace + Clippy на финальном HEAD, отключённый SLForge (нет CLR/фоновой работы), reload round-trip с двойными подписками/командами, reconnect incarnation в RoundTrip. После каждого этапа актуализировать STATUS и SLFORGE.md; клиентские сценарии — в CLIENT_QA_REQUIRED.md.

## Команды воспроизведения

PowerShell из alpha3. Запускать последовательно, при ошибке остановиться и разобрать её. Использовать текущий target, который на этой машине ведёт на C:\Users\Finor\SLRusted-alpha2-validation\target. Контролировать оба диска. Полная линковка может занять десятки минут.

~~~powershell
$env:CARGO_BUILD_JOBS = '2'
$env:SL_MANAGED = 'C:\Program Files (x86)\Steam\steamapps\common\SCP Secret Laboratory Dedicated Server\SCPSL_Data\Managed'
$nethost = 'C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
Test-Path "$env:SL_MANAGED\Northwood.SCPSL.dll"
Test-Path $nethost
cargo test --locked --jobs 2 -p litenet --test interop
cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- --game-tables
cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- --game-tables-check
cargo test --locked --jobs 2 -p slforge-modules -p slforge-inprocess
dotnet run -c Release --project slforge/tests/SLForge.SDK.Tests
$env:SLFORGE_BENCH = '1'; dotnet run -c Release --project slforge/tests/SLForge.SDK.Tests; $env:SLFORGE_BENCH = $null
./slforge/tests/run-gameplay.ps1 -Nethost $nethost
./slforge/tests/run-inprocess.ps1 -Nethost $nethost
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 2
~~~

run-inprocess.ps1 включает дополнительный release-бенчмарк. run-gameplay.ps1 сам включает строгий режим для выделенного сценария. Для полного строгого прогона отдельно настрой остальные fixtures по docs/OPERATIONS.md. Не ослабляй проверки для получения PASS.

Не запускай клиент. Не останавливай процессы без согласования. Не меняй main и теги, не делай push без разрешения. При подготовке коммита проверь каждый новый файл, включая сгенерированные привязки и тесты. Не добавляй data/, архивы, игровые DLL, декомпиляты, ключи и результаты локальных запусков.

## Архив: SLForge на f9b19464 (Custom Effects поверх 18625870, до ABI 22)

- 77 типизированных событий: ID 74–77 занимают последние четыре бита маски u64. Для следующего события нужен второй блок с версионированием, а не переиспользование существующих битов.
- Managed ABI **21**, GameplayApiV1 **75** слотов, fingerprint `fnv1a64:25dfe5b38367c677`. Пересобрать SDK и хост вместе.
- Custom Effects: [контракт и примеры Rust и C#](../../SLFORGE.md#53-custom-effects-implemented-server-extension-2026-12-14). Одна регистрация типа переживает перезапуск раунда, но живые экземпляры и таймеры не переносятся. Проверка реального использования предмета и регенерации: `sl-game --test custom_items` и `slforge/tests/run-gameplay.ps1`.
- Консоль: `slforge list | info <id> | status | costs | load <dir> | enable <dir> | disable <id> | reload <id> | unload <id> | drain` (enable/disable — алиасы без персистентности).
- Известные предсуществующие падения strict workspace (не ночные регрессии, подтверждено на 4fa4bf6): effects schema count 78≠77 и oracle layouts — лечатся alpha5sync-данными; ntf_flight оба теста — нет deployment-настроек в локальных identities.json (нужна регенерация данных владельцем); guard loadout timing (348.94 vs 349.0) — ds-sync timing.
- Воспроизведение gate: `cargo fmt --all -- --check`, workspace clippy `-D warnings`, strict workspace (env см. выше в файле), `dotnet run -c Release --project slforge/tests/SLForge.SDK.Tests` (375 assertions), `slforge/tests/run-gameplay.ps1 -Nethost <dotnet packs path>`, bench `SLFORGE_BENCH=1 dotnet run -c Release --project slforge/tests/SLForge.SDK.Tests`.
