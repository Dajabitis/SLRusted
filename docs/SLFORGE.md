# SLForge — единая спецификация API, событий и расширений SLRusted

> **Current alpha contract (2026-12-21):** this long-form reference predates the typed-only
> cleanup and still describes legacy virtual hooks, `PluginNotifications` and manifest
> `apiVersion: 1`. For the current contract start with
> [SLFORGE-CURRENT.md](SLFORGE-CURRENT.md) and
> [SLFORGE-BREAKING-CLEANUP.md](SLFORGE-BREAKING-CLEANUP.md).

ABI 22: [раздельные замеры Rust, C# и полного моста](archive/slforge/SLFORGE-DAMAGE-MEASUREMENTS.md).
[Обёртки нативных модулей](archive/slforge/SLFORGE-NATIVE-WRAPPER-PLAN.md) пока только в плане.

## Публичный SDK: с чего начать

Для первого плагина откройте [короткую инструкцию](../slforge/README.md) и
[HelloPlugin](../slforge/examples/HelloPlugin/HelloPlugin.cs). В каталоге примера
уже есть проект .NET 10 и `plugin.json`. Для Rust начните с
[шести реализаций](../crates/sl-game/tests/slforge_sdk/plugins.rs) и
[`sl_game::slforge_sdk`](../crates/sl-game/src/slforge_sdk.rs).
Сценарии: приветствие, изменение и отмена урона, инъектор с индивидуальной
дозой, периодическое кровотечение, команда с правами и взаимодействие с картой.
[Текущие результаты](../STATUS.md) относятся к конкретному срезу, не к планам ниже.

**Как перенести обычный плагин.** В EXILED и LabAPI вы подписывались на статические
`Joined` и `Hurting`. В SLForge подписки принадлежат конкретному экземпляру
плагина. Сохранять `IDisposable` нужно только для досрочной отписки. В
`Plugin<TConfig>` используйте `OnPluginEnabled` после загрузки `settings.jsonc`.
Типизированный `Config` живёт до следующей активации. Если конфигурация не читается,
загрузчик пишет ошибку и берёт значения по умолчанию. `SaveConfig()` сохраняет изменения явно.

| Задача | Обычный C# | Что важно при переносе |
|---|---|---|
| Поприветствовать | `Events.Player.Joined(ev => ev.Player.Broadcast("Welcome!", 5))` | Сообщение, затем длительность в секундах, как в LabAPI, а не в обратном порядке, как в EXILED. Обработчик выполнится в ближайшей безопасной фазе сервера, если это всё ещё тот же игрок, а не новый участник в переиспользованном слоте. Готовность инвентаря не гарантируется. |
| Изменить решение | `Events.Player.Hurting`, `ev.Damage`, `ev.IsAllowed = false` | Синхронно, до применения. `ev.Player` здесь **снимок**, а не объект для записи. Ошибка откатывает изменения этого обработчика; чужую отмену снять нельзя. Не масштабируйте `-1` (мгновенная смерть). При включённом God Mode сервер возвращается до события: такой запрос никогда не достигает `Hurting`. |
| Найти игрока | `Player.Get(int)`, `Player.Find(text)`, `Player.TryGet`, `Player.List` | Число — ID игрока в Remote Admin. В строке приоритет у такого ID, затем у единственного точного имени, затем у однозначного префикса, без учёта регистра. `Get` требует результат, `Find` возвращает `null` при пустом вводе, отсутствии или неоднозначности. Это не `LabAPI.Get(userId)`. |
| Обратиться ко всем | `Server.Broadcast(text, 5)` или `Server.TryBroadcast(text, 5)` | `Server.Players` и `Player.List` дают снимок с хостом и ещё не готовыми игроками, без dummy. `Server.PlayerCount` запрашивает только число, не создавая список. Это не число авторизованных или живых игроков. |
| Изменить состояние | `player.Heal(25)`, `player.Damage(10)`, `player.Inventory.Add(ItemTypeId.Medkit)` | Прямое присваивание `player.Health` не заменяет лечение или урон. Результат `Damage` означает смерть, а не успешность вызова. |
| Работать с картой | `Map.Doors`, `Map.Rooms`, `Map.Pickups`, `door.TryGetRoom` | Снимки, а не живые словари. Читайте один раз за обход. У двери одна необязательная привязка, не список всех смежных комнат. `room.TryGetDoors` различает устаревшую комнату и пустой список. |
| Выдать команду | `Commands.RegisterAdmin`, `AdminPermission.Broadcasting`, `ctx.Args` | Права проверяет хост до вызова. `TryPostToOwner` подтверждает только принятие работы в очередь. «В очереди» не означает «доставлено». |

**Три уровня, одна игра.** Для повседневных задач достаточно публичных классов и
обработчиков из примеров. Более сложные сценарии используют снимки, сервисы и
планирование (§7). В фоновую задачу переносите значения, не живой мир. Учитывайте
`LifetimeToken`; для применения результата вернитесь через `RunOnServerAsync`,
проверьте, что адресат актуален. Не ждите эту задачу синхронно на игровом потоке.
Для очистки ресурсов в работающем мире явно выгрузите плагин в безопасной фазе,
пока игровая сессия существует. Завершение процесса не равно вызову обработчиков
очистки, а после выгрузки отложенные действия плагина не выполняются.
Старые подписки `Events.Player.JoinedSnapshot` и `Events.Player.Hurting` доступны, но это
не повод регистрировать один эффект дважды. Таблицы, указатели и проверка поколений
остаются на стороне хоста (§10). Доверенный код плагина не изолирован песочницей.

**Rust.** Модуль реализует `Plugin::register`: `cx.on_joined` передаёт
`&mut Game` и типизированного игрока, `cx.on_hurting` даёт ограниченное решение.
Для поиска используйте `game.player(id)` или `game.player_named(name)` (единственное
точное имя, ASCII без учёта регистра, без поиска по префиксу). Отсутствие — `Option`,
ошибка операции — `Result`. [Интеграционный пример](../crates/sl-game/tests/custom_items.rs)
показывает подключение: владелец создаёт `Plugins`, загружает статически связанные модули,
вызывает `drain` после завершения игровой операции и снимает регистрации до уничтожения
сессии. Это явное подключение в хосте, не автоматический поиск Rust DLL и не фоновый
опрос каждого тика.

## Alpha 5 integration · managed ABI 22

Rebuild SDK, host and plugins from this checkout. `HostAbiContract` calls the loaded SDK before `StartHost`. The SDK verifies record and table offsets, including the seven base slots. Rust checks the required number of ordered names and signatures against the compiled declarations for each extension. A larger native table may have a trailing extension. Missing negotiation, invalid sizes and same-size permutations fail before dispatch. The global fingerprint remains diagnostic. Hosts predating this handshake require a rebuild even if they report version 3.

`Hitboxes` exports the static pose with current scale and role offsets. `CenterOfMass` returns the player capsule center. `RaycastPlayers` uses current animation matrices when available. `PlayerHealed` covers the central health setter, while direct stat writes may bypass it. A failed lifetime callback cannot interrupt generation cleanup. Explicit private-visual destruction and recipient departure clear tracked entries.

**Исходная редакция (исторический срез, уточнения выше и в §§ 5, 10):** 2026-12-12, v2 (сверка 15.0 DLL; C# + Rust; live plugin lifecycle) · **Целевая игра:** SCP:SL 15.0 / Alpha 5 · **Состояние:** частично реализовано на ветке `codex/slforge-plugin-api` по прямому поручению владельца (managed host, negotiated Player/Gameplay/World API, typed events, plugin commands с permission-гейтом, hot reload); §§3–9 ниже — целевой контракт, где прямо не помечено EXISTS. Gate §9 относится к ещё не начатым этапам.

**Решение владельца:** сохраняем Rust-ядро и существующий SLForge. C# и Rust — два полноценных языка плагинов. C# — удобный путь для обычного моддинга; Rust — полноценный публичный SDK и путь к производительным нативным расширениям, включая будущие динамические плагины. Типизированный API, события, правила и адресная репликация должны покрывать обычные и продвинутые задачи без необходимости модифицировать ядро или ставить Harmony-патчи. Горячая установка и замена обоих видов плагинов во время раунда — целевой контракт; физическая выгрузка кода имеет отдельные ограничения (§7.1). Горячая загрузка и выгрузка, удобная документация, ограниченная по нагрузке фоновая работа и предсказуемая совместимость являются обязательными свойствами будущего SDK. Новые моддинговые работы начинаются только после закрытия Phase 2 и отдельной команды владельца. Текущий статус миграции ведётся в [STATUS](../STATUS.md), порядок общих работ — [PLAN](../PLAN.md), критерии клиентской приёмки — [CLIENT_QA_REQUIRED](../CLIENT_QA_REQUIRED.md).

**Навигация:** §1 — фактический фундамент, сравнение и двухъязычная архитектура (§1.4); §2 — цепочки native API; §3–4 — контракт SDK и события; §5–6 — правила и адресная сеть; §7–8 — общий live lifecycle C#/Rust, rollback, native ABI, async, производительность; §9 — план P0–P8; §10 — действующие команды и установка; приложения A–D — поимённые реестры.

## Alpha 5 overnight parity · interest mask 512 and RoundStarted (2026-12-14, EXISTS in this checkout)

- The optional SetEventInterestSink512 export publishes eight 64-bit words. Word zero keeps the ABI 22 family gates and the other words are reserved. Hosts without that export use the ABI 22 u64 sink. Dispatch checks one atomic word.
- RoundStarted (event 29, interest bit 16) fires once after role assignment. Both the typed subscription and the virtual handler receive PlayersSpawned. The earlier gameplay prototype used a timestamp before assignment and reused bit 2, which ABI 22 assigns to PlayerDied. Rebuild RoundHooksPlugin and migrate timestamp consumers before loading.
- **Measured dispatch cost** (SDK channel only, Release, this machine, `SLFORGE_BENCH=1`): plain dispatch 34 ns/event with 0 subscribers, 61 ns with 1, 339 ns with 10, 1022 ns with 100; staged `BeforeDamage` dispatch 111 ns (1) / 515 ns (10); zero managed allocation per event in all rows. The Rust→C# `ffi-bench` round-trip (same machine, Release, 10^6 iterations, canonical `run-inprocess.ps1` against the production build with the real `nethost.dll` from the `Microsoft.NETCore.App.Host.win-x64` pack): Rust→Rust identity 0.83 ns/call, Rust→C# identity 4.20 ns/call, Rust→C#→Rust probe 14.2 ns/call, C#→C# identity 1.32 ns/call, C#→Rust callback 9.1 ns/call; zero managed allocation on the benchmarked C# thread. (An earlier `GetProcAddress failed` was an operator error: `hostfxr.dll` passed where `nethost.dll` belongs — libloading cannot find the `get_hostfxr_path` export in hostfxr.dll.)
- **PatchRegistry next steps (design, not implemented patching).** `PatchRegistry` (`crates/slforge-inprocess/src/resources.rs`) already orders declarations by `(order, id)`, validates epoch freshness, rejects conflicts, and activates only at owner-thread boundaries. The path forward without touching the owner thread or the ABI: (1) `NativePatch` declarations stay data-only (target identity, order, epoch, resources) until a verified patch backend exists — activation remains a no-op that logs; (2) `NativeTranspiler` declarations join the same registry with an IL-transform descriptor validated at load (size/order/conflict rules already in `PatchDeclaration`); (3) generated C# wrappers for Rust modules should be produced from the same GameTables codegen that already emits `GameTables.g.cs`, treating each native table slot as an append-only, name-checked export — no reflection over Rust internals. None of this may change PluginManager lifecycle semantics or the negotiated tables' prefix ordering (`sdk_table_prefix_is_ordered_and_append_only`).
- **Compatibility research (no converter started).** Appendix A–D already enumerate LabAPI/EXILED event and API surfaces for 14.2.x and 15.0. The mapping question for a future `SLForge.Compatibility` layer is mechanical: most EXILED/LabAPI events correspond one-to-one to existing `Session` dispatch points (damage, role change, death, heal, effects, connection), so an adapter would be a table of (framework event → SLForge typed event + argument mapping), not a reimplementation. Harmony patches found in EXILED/LabAPI assemblies cannot be carried over mechanically — each targets a vanilla method that SLRusted already reimplemented in Rust; those need per-method manual mapping to dispatch points, and some (client-only or Unity-lifecycle hooks) have no server equivalent at all. Recommendation: build the adapter only after the typed-event surface covers the RP-developer checklist in §5, and generate its mapping table from the appendix registries rather than by reflecting over framework DLLs at runtime.

## 0. Как читать этот документ

- **EXISTS** — реализация найдена в переданном дереве SLRusted; не утверждение о прохождении актуальных тестов.
- **PARTIAL** — инфраструктура или похожий путь существует, но нужный публичный контракт либо семантика не готовы.
- **DESIGN** — предлагаемая спецификация, не существующий класс/метод SDK.
- **VERIFY-15** — вывод по 14.x или EXILED необходимо сверить с актуальными 15.0 DLL, schema, native поведением и исходниками интеграционного HEAD.
- **CLIENT-QA** — требуется оригинальный клиент; без его проверки не обещаем эффект. **TODO** в приложениях — строка инвентаризации, не готовая реализация.

Три уровня доказательства: (1) декларация API, (2) реальный вызов из игровой логики и последующее использование аргументов, (3) наблюдаемое поведение/регрессия. Уровень (1) никогда не считается доказательством (2)/(3). Приложения A–D — пофайловый/декларативный индекс выбранных поверхностей, с первичной маршрутизацией по имени; разделы 2–9 содержат вручную рассмотренные цепочки и проектные решения. Для каждой строки перед реализацией обязателен точный контракт по шаблону §4. Не поручать агенту механически реализовать тысячи строк индекса или скопировать C# код в Rust.

### 0.1. Источники и пределы проверки

| Снимок | Что использовано |
|---|---|
| `14.1.3_Scripts.rar` | 3 749 извлечённых `.cs`; игровой код `Assembly-CSharp/`, отдельное дерево `LabAPI/LabApi/`; исторический ориентир |
| `14.2.8_Scripts.rar` | 3 889 `.cs`; игровые методы и LabAPI в `Assembly-CSharp/LabApi/LabApi/`; ближайший предоставленный читаемый C# эталон |
| `SCPSL_Data.rar` | `LabApi.dll` 1.2.0.0 и `Northwood.SCPSL.dll` из предоставленной 15.0 Public Beta Early: metadata и прямые IL-вызовы (приложение D) |
| `EXILED.rar` | 1 130 `.cs`; `EXILED/EXILED.props` задаёт версию 9.15.0 по умолчанию, net48, Harmony 2.2.2; это не подтверждение HEAD upstream или актуальной совместимости 15.0 |
| `SLRusted-alpha3-documentation-cleaned.zip` и исходный переданный RAR | Локальный исходный срез Rust, SDK, host, генератор и docs; пользователь опубликовал документационный коммит `3b9d819` на `feature/scpsl-15.0-migration`. ZIP не содержит полной Git-истории; не приписывать ему произвольный HEAD. |

SHA-256 входных архивов:

```text
14.1.3_Scripts.rar  e569361a489b5215700a90d1fc98ec8c2886c121c07ba4c06aeffcf69483d40b
14.2.8_Scripts.rar  fb7057076e26f9961fb91a3cb59e8bcc17bfb5121f1d650296ae1866509eecdd
EXILED.rar          33207aaaf56af700a19807243b8183fdaea5c20a71e62e79cdfd1bbaa3890f2e
SLRusted-alpha3-documentation-cleaned.zip  03ea8edcf093be387e40cb3ffd1f890e909c1667f7dd4aa1692923c26be3776b
```

Проверка статическая: извлечены тексты `.cs`, project/props/targets, Markdown и лицензия; не запускались Unity, EXILED, LabAPI, SLRusted, CLR или сборки. Не было отдельного полного semantic review каждого тела метода, каждого IL Transpiler и всех типов; реестры A–C получены текстовым проходом; D — разбор таблиц ECMA-335 и размеров инструкций CIL. Это не полная декомпиляция 15.0 и не проверка всех side effects. Версии 14.1.3 и 14.2.8 не доказывают идентичность 15.0. Новые механики SCP-953, ChaosCar, новые UI/сетевые сообщения включаются как задачи по существующему Rust 15.0, а не как якобы присутствующие в старом LabAPI. Перед изменениями использовать реальные DLL 15.0 (`Northwood.SCPSL.dll` и фактическую сборку LabAPI), соответствующие schema/assets, оригинальные серверные traces и актуальный интеграционный SHA. Для 14.2.9 — свои DLL; исторические Unity проекты владельца `D:\SCP14\SCPSL-Unity` и `D:\SCP14\1428\SCP-Secret-Laboratory-Decompilation` не подменяют актуальный эталон. Публиковать только собственные реализации и документацию, без игровых DLL, исходной декомпиляции, приватных данных/дампов. В корне предоставленного `EXILED.rar` находится LICENSE CC BY-SA 3.0; не копировать реализацию/IL в SLForge без отдельного анализа лицензии и условий. Индексы фиксируют имена и места для независимого проектирования. В документ не включены DLL, тела декомпилированных методов, сторонние реализации, оригинальные игровые данные и патчи. Перед публикацией владелец сверяет политику распространения даже для приватного репозитория.

В редакции v2 повторно прочитаны `PluginManager.cs`, `slrusted/src/slforge.rs`, соответствующий console owner loop в `main.rs`, `slforge-inprocess/src/resources.rs`, `slforge-modules/src/lib.rs` и `production.rs` из того же исходного ZIP. Реестры A–D сохранены побайтно относительно предыдущей редакции; новое сканирование LabAPI/EXILED не выполнялось. Дополнения v2 — спецификация и инженерные предложения; код, ABI и тесты не изменены, ни один live-reload тест здесь не запускался. Нужен свежий HEAD перед реализацией.

## 1. Целевая модель и существующий фундамент

### 1.1. Что сохраняем

| Компонент | Статус и фактическая граница | Источник в Rust/SDK |
|---|---|---|
| Единственный игровой мир | EXISTS. `Session` владеет gameplay, `World` — сетевыми объектами; не переносить состояние в C# | `crates/sl-game/src/session.rs`, `crates/sl-net/src/world.rs` |
| In-process CLR | EXISTS. .NET 10, hostfxr/nethost, C ABI; host optional, default off, не IPC и не sandbox | `crates/slforge-inprocess/src/production.rs`, `slforge/SLForge.InProcess/EntryPoint.cs` |
| Контракты и генератор | EXISTS. `Contract`, `Method`, `Parameter`, `Dto`, `EnumType`, `Event`, `GameApp`; SDK генерируется для зарегистрированных сервисов | `crates/slforge-modules/src/lib.rs`, `src/abi.rs`, `src/bin/slforge-export.rs` |
| Rust EventBus | EXISTS. `subscribe`, `subscribe_with_priority`, `subscribe_scoped`, `new_group`, `unsubscribe_group`, `dispatch`; scoped Weak lifetime, group cleanup, priority/registration order | `crates/sl-plugin-api/src/lib.rs` |
| Реальные события | EXISTS: ConnectionOpening (typed, staged/cancellable), ConnectionOpened/Closed (typed), PlayerAdded/Joined/Leaving, BeforeDamage, BeforeRoleChange, RoleChangeCompleted (+change_reason), PlayerDied, PlayerHealed (центральный set_health + прямые heal-записи SCP/item путей), EffectStateChanged (очередь store), ItemPickedUp/ItemDropped/ItemSelected/ItemRemoved, ItemUseStarted/Activated/Completed/Cancelled, ShotFired, AttachmentChanged, ReloadStarted/Completed/Cancelled, DoorInteracted, ElevatorUsed, LockerToggled, RoundStarted/RoundEnded, WaveSpawned, WarheadStarted/WarheadDetonated, AbilityUsed (все SCP-роли через единый диспетчер сабрутин). Все — typed `IPluginEvents` + legacy virtuals, interest-gated без лишних CLR-crossing. Осталось расширить: cancellable Before* для pickup/door/use, reload-детали по механизмам учтены частями, AdminToy/Landline/Generator/Tesla события, per-ability payload сверх индекса | `sl-plugin-api/src/lib.rs`, `sl-game/src/session.rs`, `session/admin.rs`, `effects.rs`, `inventory.rs`, `pickups.rs`, `firearms/*`, `session/firearms.rs`, `slrusted/src/main.rs`, `Events/` |
| C# dispatch | EXISTS. Единый `EventChannel<T>`: copy-on-write отсортированные снапшоты (перестройка только при смене подписок), dispatch без блокировки и аллокаций в канале, lease на запись (хендлер не стартует после Dispose/Clear ни с одного потока), гард вложенного dispatch. Staged: per-handler capture/validate/restore — бросающий или невалидный хендлер откатывается частично, Cancel липкий и коммитится даже при невалидных полях шага; virtual — аналогично. Бенч канала (1/10/100 подписчиков): ~58/330/965 ns, 0 B/event (SLFORGE_BENCH=1) | `slforge/SLForge.SDK/Events/PluginEvents.cs`, `slforge/SLForge.InProcess/PluginManager.cs` |
| Game API | EXISTS: база ABI 2 (`EntityHandle`, TryGetPlayer, TryGetObject, Health/SetHealth, Exists) + negotiated расширения PlayerApiV1 (7), GameplayApiV1 (75, включая Custom Effects и broadcast/damage/raycast/hitboxes/center_of_mass/raycast_players), WorldApiV1 (15) — version+size handshake; расширения принимают append-only таблицы большего размера (копируется известный префикс), база — только точно свой размер. 19 ABI-записей / 97 полей генерируются из Rust-источников с автоматической проверкой размеров, alignment и оффсетов каждого поля (`VerifyGeneratedLayout`), плюс манифест+fingerprint контракта (диагностика). Контекст owner-thread только в owner-командах, не в event-dispatch | `slforge/SLForge.SDK/Native/Game.cs`, `crates/slforge-modules/src/bin/slforge-export.rs`, `crates/slrusted/src/slforge.rs`, `slforge/gameplay.rs`, `slforge/world_api.rs` |
| Контекст и идентичность | EXISTS: токены, проверка thread/reentry, generation/epoch, `AccessDeclaration`, command graph permit | `slrusted/src/slforge.rs:30–60,146–369`; тесты с 1310 |
| Hot load/unload/reload | EXISTS. `PluginManager.Load/Unload/Reload`, collectible ALC; reload: shadow-copy + Prepare кандидата при живом старом, затем UnloadCore→Activate; при провале активации — свежая активация старого кода (состояние не откатывается); при активных dependents unload отклоняется | `PluginManager.cs`; console Runtime.command |
| Пакеты, конфигурации, модули | EXISTS. `plugin.json`, scoped folders, dependency order, shared contracts, `LoadOrCreateConfig<T>`, Rust/managed services | `PluginManager.cs`, `SLForge.SDK/Plugin.cs`, `SLForge.SDK/Services.cs`, `sl-config` |
| Учёт стоимости плагина | EXISTS. `CostRegistry`, `CostSnapshot` calls/total/max/rejections/dropped records, bounded 512 keys, optional sink token. Не реализованные по умолчанию per-plugin p95/p99/автопреemption | `slforge-inprocess/src/cost.rs`, `PluginManager.Measure`, `slrusted/src/slforge.rs:1130` |
| Network primitives | EXISTS. `World::spawn/destroy/on_ready/on_disconnected`, `send_rpc/send_target_rpc`, cached packed entity states; нет готового общего C# overlay/ClientWorld | `sl-net/src/world.rs:670,751,845,876,900,920,1134` |
| Runtime preparation | EXISTS. owner-thread и существующие dependency graph, worker pool, snapshots/epochs и tick profiling; не разрешение запускать Game API на workers | `slrusted/src/tick_runtime.rs`, `sl-dependencies`, `sl-worker-pool`, `sl-scheduler`, `sl-net/src/thread_snapshot.rs` |

Принципиальная архитектура:

```text
Client / operator / native rule / plugin command
  -> validated intent on owner-thread
  -> existing authoritative subsystem (Session / Inventory / Doors / World)
     -> optional typed before/rule hook: bounded input, validated output
     -> authoritative commit once, native invariants and side effects
     -> after notification (immutable result)
  -> normal replication + optional typed visual overlay per recipient

SLForge SDK (.NET 10, handles / DTOs / commands / scoped resources)
  <-> existing versioned ABI + generated contract bindings
  <-> Rust EventBus / service registry / owner command dispatcher
  -> optional worker jobs (snapshots only) -> bounded owner command queue
```

**Никаких общих `&mut Session`, указателей на игровые структуры, Unity `ReferenceHub`, C# `GameObject`-копий мира, произвольных native pointers.** Нативный Rust модуль — доверенный расширитель с полноценным публичным контрактом (§1.4); C# плагины получают проектируемую поверхность API, а не все внутренние поля. Код SDK может иметь удобный фасад, но все сетевые и игровые проверки остаются на Rust.

### 1.2. Чем отличаются LabAPI и EXILED на практике

| Слой | LabAPI (14.2.8) | EXILED (предоставленный 9.15.0) | SLForge target |
|---|---|---|---|
| Источник события | Игровой C# метод создаёт EventArgs и вызывает `*Events.On*` | Часть через LabAPI, часть через Harmony prefix/postfix/transpiler, часть через native callbacks | Нативная точка принятия решения в Rust, один канонический hook |
| Аргументы | Реальные wrapper/Unity объекты, mutable properties | Wrappers, mutable args, собственные события и кастомные helpers | Snapshot + строго перечисленные изменяемые поля или decision DTO |
| Доступ к объектам | Wrappers вокруг существующего игрового C# объекта | Богатые wrappers/extension methods, raw native Base | Handles, read DTO, validated commands; не CLR зеркало игрового IL2CPP/Mono кода |
| Dispatch | `Events/EventManager.cs`: invocation list, try/catch отдельно, общий args object | `Event{T}.cs`: sync и coroutine handlers, приоритеты, pooled snapshots списка | Existing Rust order + explicit managed priorities, staged per-handler decisions |
| Patch lifecycle | Нативные вызовы не требуют Harmony для своих событий | `Patcher.Patch(event)`: выбирает `EventPatchAttribute`, поддерживает patch-by-event; отдельные Generic/Fixes | Нулевая необходимость патчить Rust для объявленных hooks; отдельный core feature для отсутствующей возможности |
| Загрузка | `Loader/PluginLoader.cs`: Assembly.Load(bytes), discovery/enable | `Exiled.Loader/Loader.cs`: Assembly.Load(bytes), reload lifecycle | Existing collectible ALC, транзакционная reload и scoped cleanup — DESIGN |
| Async | Не считать наличие MEC многопоточностью | `BlendedInvoke/InvokeAsync` вызывают `Timing.RunCoroutine`; это coroutine scheduling, не доказательство worker thread | Snapshot workers + bounded commands; cancellable hooks синхронные |
| Fake network | Обёртки над существующей игрой | `MirrorExtensions`: dirty bits/serializers/target RPC/EntityState | Typed schema-aware overlay, отдельный lifecycle; не reflection над Unity |

Объём: LabAPI 343 событийных объявления в 14.1.3 → 377 в 14.2.8 (+34 без исчезновения ключей по этому проходу) → 417 полей `LabEvent` в 15.0 (44 новых ключа, 4 исчезнувших); EXILED 292 найденных статических Event-свойства, 320 файлов патчей Events/Generic/Fixes плюс отдельный CustomItems patch. Не складывать 417+292 как требуемое число событий: есть перекрытие, несовместимые фазы, внутренние события, client-only случаи и механики, которым лучше правило, свойство или команда.

### 1.3. Что изменилось в LabAPI 15.0 — фактическая сверка бинарников

**Обновление 14.12.2026.** Нижеследующий индекс D относится к архиву Public Beta Early,
а не к установленной сейчас паре DLL. Установленный `Northwood.SCPSL.dll` (SHA-256
`0A27E90CC12C3C1545EB43E5EAAA4FEA746791BB412C89290EBC88587247F3AA`) ссылается на
`LabApi.dll` **2.0.0.0** (`BB45433C498060DBECD3DD7C3E4BDB5E710D815E05381CCF7B13F11991DB407A`).
Точечно проверены метаданные: статические поля `PlayerEvents.Joined/Hurting/UsedItem`,
`PlayerHurtingEventArgs.Player/Attacker/IsAllowed`, `Map.Rooms/Doors/Pickups`,
`StandardDamageHandler.KillValue = -1f` и `StatusEffectBase.ServerSetState(intensity, duration, addDuration)`.
Это сверка имён и константы, не полный повтор IL-индекса и не утверждение о порядке
диспетчеризации. В локальных 14.1.3 и 14.2.8 это ещё CLR-события
(`Events/Handlers/PlayerEvents.cs`). У EXILED `HurtingEventArgs.Amount` и `IsAllowed`
подсказывают форму простого решения, но `CustomItem.TrackedSerials` разработчику
SLForge вести не нужно: принадлежность экземпляра проверяет сервер.

В предоставленной сборке `LabApi.dll` AssemblyVersion **1.2.0.0**. Метаданные `Northwood.SCPSL.dll` ссылаются именно на неё. В 15 группах `LabApi.Events.Handlers` обнаружено 417 публичных статических полей `LabEvent`/`LabEvent<T>`, а не прежних CLR `event`. Тип `LabEvent` наследуется от `System.Object`, а `LabEvent<T>` — от `LabEvent`; метаданные подтверждают `Add`, `Remove`, `Invoke`, `op_Addition`, `op_Subtraction`, `GetPriority` и `GetSortedHandlers` (последние два в базовом типе). Это свидетельство новой структуры подписок; точный порядок приоритетов, exception policy, allocation/caching semantics и допустимые сигнатуры нужно проверять по телам методов. Не переносить 14.2.8 EventManager как готовую семантику нового SDK.

Индекс D перечисляет все 417 ключей, типы аргументов и 491 прямой IL-вызов для 412 ключей в `Northwood.SCPSL.dll`. Статически просмотрено 28 129 методов с IL body; проверка границ инструкций не выявила несовпадения размера тела. Пять ключей без прямого вызова в этой DLL: PlayerEvents.SearchedAmmo/SearchedArmor, ServerEvents.PickupCreated/PickupDestroyed/PluginsEnabled. Возможны вызовы из самого LabAPI или других сборок; не считать их отсутствующими. 8 CLR EventDef в InteractableToy учитываются отдельно.

| Изменение по ключам | Следствие для SLForge |
|---|---|
| `PlayerEvents.Leaving`, `HitregApplyingDamage` | Разделить уход/очистку и пост-отключение, а также фазу hitreg и общий damage pipeline. Не объединять с BeforeDamage без семантической сверки. |
| `DoorDamaging`/`DoorDamaged`: из ServerEvents в PlayerEvents | Проверить передаваемый инициатор и случаи без игрока, не дублировать событие при наличии compatibility alias. |
| SCP-079: AUX, lost signal, scan lifecycle, filters, map toggle, speaker | Дополнить `scp079` ресурсными и фазовыми событиями. Не превращать каждый tick расхода AUX в дорогой managed callback. |
| SCP-096: отдельные player/door/window attack pre/post; SCP-106 attack; SCP-049-2 stare time; SCP-939 request cloud | Специальные ability hooks отдельно от общего урона; trace точного owner method и validation. |
| CASSIE: queue/play/finish/cancel/clear вместо старой пары Announcing/Announced | Отдельный жизненный цикл объявления и очереди; не обещать старой паре эквивалент без проверки. |
| Elevator/WaypointToy player и pickup added/removed; thrown keycard door interaction | Учитывать смену waypoint-relative состояния, cleanup и actor/item custody; наблюдения не заменяют solver или весь Game API. |
| SCP-953, ChaosCar | В этом metadata-реестре нет отдельных Handler-групп для них. Это не значит, что никакие общие события не применяются; проектировать typed contracts по актуальным игровым методам и существующему Rust после Phase 2, а не ждать полной матрицы LabAPI. |

Приоритет референсов: 15.0 реальные методы и фактические данные → 14.2.8 для исторической семантики → EXILED 9.15.0 для выявления потребностей моддинга. P0 должен обновлять только реально выбранные контракты по точному текущему SHA, используя уже собранный индекс, а не повторять исследование целиком. Полное сравнение 15.0 EventArgs (setter, inheritance, cancellation, mutable state) пока не выполнено: индекс D содержит точные типы и call sites, но не обещает готовый контракт каждого поля.

### 1.4. Два языка, одна платформа — обязательное архитектурное решение владельца

**C# и Rust — оба first-class направления SLForge.** C# удобен для обычных авторов SCP:SL-плагинов, Rust для нативных сервисов, алгоритмов и игровых расширений; выбор языка не должен искусственно ограничивать доступ к поддерживаемому gameplay API. Это не два SDK с независимыми моделями мира. Плагины на обоих языках получают одну семантику событий, решений, команд, идентичности, прав доступа, сетевой видимости и жизненного цикла. Отличаются представление типов, способ вызова и физический loader. LabAPI/EXILED — источники требований к возможностям, не шаблон реализации.

```text
C# plugin / managed module      Rust plugin / linked Rust module
SLForge.SDK + CoreCLR          typed Rust facade / dynamic C ABI adapter (DESIGN)
              \                  /
        shared contract catalogue + service registry
        shared event/rule dispatch + epoch-scoped resources
        shared owner-thread command and snapshot interfaces
                         |
                Session + World (one truth)
```

| Путь | Сейчас (по переданным исходникам) | Цель |
|---|---|---|
| C# plugin/module | `PluginManager`, collectible ALC, load/unload/reload, managed services | Стабильный SDK, транзакционная активация, typed events/rules, snapshot jobs |
| Статически связанный Rust module | `GameModule`, `GameApp::register_module`, `register_builtin_modules` в `slforge-modules/src/lib.rs`; `Runtime::start` регистрирует builtins | Typed public Rust contracts и scoped activation/deactivation; обновление скомпилированного кода требует новой сборки и перезапуска |
| Динамический Rust plugin | Отдельный произвольный DLL/SO loader не найден | Версионированный C ABI, Rust SDK façade, динамическая загрузка/замена и логическое отключение по §7.1.4; физический unload отдельная квалификация |
| Гибридный пакет | Rust/managed services и генерация контрактов существуют; Weather/UnifiedPlugin — реальный ориентир | C# игровая логика и Rust вычисления через стабильные типизированные сервисы; одинаковые lifecycle/epoch и dependency checks |

Один контракт — stable ID, revision, types, field mutability, phase, authority, resource accesses, errors и documentation. Rust API использует типизированные функции/traits, но их реализация для динамической библиотеки — адаптер над C ABI; C# генерируется существующим `slforge-export`. Не экспортировать `&mut Session`, `Vec`, `String`, `Box`, trait objects, references и Rust layout через границу DLL/SO. У статически связанных доверенных внутренних модулей могут быть более низкоуровневые internal hooks, но публичный Rust SDK не должен требовать зависимости от приватных crates ядра. Смысл public contract и регрессия едины для обоих языков.

Общий registry принадлежит ядру. Managed `PluginManager` остаётся адаптером CLR и не должен стать единственным владельцем общей идентичности. Rust host lifecycle coordinator использует существующие ресурсы, не создаёт параллельный EventBus, отдельную очередь игровых изменений для каждого языка или второй GameApp. Прямые статически связанные вызовы допустимы только при сохранении проверок, scoped ownership и фаз. На старте оба backend опциональны: отключение CLR не должно блокировать Rust-плагины после появления независимого native loader; наличие C#-плагинов не требует загрузки произвольного native DLL. Реализация после Phase 2, не сейчас.

## 2. Как именно игра предоставляет API: вручную проверенные цепочки

Пути LabAPI ниже относительно `Assembly-CSharp/LabApi/LabApi`; пути игровых методов относительно `Assembly-CSharp` 14.2.8. Номера строк относятся только к извлечённому тексту. Это исторические ориентиры; в Phase P0 сверить действительный 15.0 метод, состояние и порядок side effects.

| Сценарий | Наблюдаемый native вызов | Что нужно реализовать у нас |
|---|---|---|
| Урон | `PlayerStatsSystem/PlayerStats.cs:154` — Hurting после god/spawn protection и role processing, затем ApplyDamage, Hurt. `Dying` вызывается уже после результата Death; Death после KillPlayer. | Не добавлять второй `BeforeDamage` на каждом оружии. Сохранить существующий `Session::deal_damage` hook, дополнить его контекстом, отделить attempt/resolved/death. Не обещать полный rollback `Dying`. |
| Mutable handler | `Events/Arguments/PlayerEvents/PlayerHurtingEventArgs.cs` имеет публичный setter DamageHandler; показанный `PlayerStats.DealDamage` использует локальный `handler` после event, а не `e.DamageHandler`. | Поле публичного setter не гарантирует, что replacement работает. Публиковать только реально прочитанные поля и тестировать замены. |
| Смена роли | `PlayerRoles/PlayerRoleManager.cs:153`: ChangingRole, проверка IsAllowed, чтение e.NewRole/ChangeReason/SpawnFlags, init, SendNewRoleInfo, ChangedRole. | `Session::change_role_inner` и связанные entrypoints; полный byte flags, роль/причина, spawn vs spectator, не обходить проверку registry, не нарушить death/953. |
| Выстрел | `InventorySystem/Items/Firearms/Modules/AutomaticActionModule.cs:612` — ShootingWeapon после cocked/bolt/busy/ammo checks, до `BacktrackData.ProcessShot`; ShotWeapon после. DoubleActionModule:514, PumpActionModule:500, DisruptorActionModule:379 также вызывают. | Hook до irreversible ammo/animation/shot commit в соответствующих action modules. `Session::fire` уже может быть слишком поздним для отмены самого выстрела. Отдельно hit и damage. Correct rejection/resync. |
| Dry fire | `AutomaticActionModule.cs` рядом с ShootingWeapon — separate DryFiring/DryFired, bolt/state/RPC/resync. | Отдельный тип действия, не трактовать пустой выстрел как ammo damage. |
| Подбор | `InventorySystem/Searching/ItemSearchCompletor.cs:92` — PickingUpItem; cancel снимает InUse; success добавляет inventory, уничтожает pickup, вызывает PickedUpItem. `Scp244SearchCompletor.cs:31` — special path. | `Pickups::start_search/update`, `Inventories::collect/collect_from_locker`; before search и before transfer разные hooks. Cancel снимает busy/lock, native invalidation; serial не дублировать. |
| Выброс | `InventorySystem/Inventory.cs:858` — DroppingItem в игровом inventory path. | `Session::on_drop/on_drop_ammo`, `Pickups::drop_item_with_state`; отдельно forced drop on death и normal G; проверить native этап каждого типа. |
| Дверь | `Interactables/Interobjects/DoorUtils/DoorVariant.cs:203,395` — InteractingDoor. В обычной ветви проверяются allow interaction/locks, читается e.CanOpen; отдельные lock paths и `OnInteractedDoor(canOpen:false)`. | `Doors::interact_with_feedback/interact`, `try_pry_gate`, `scp079_interact`; различать запрет interaction, разрешение доступа, изменение state, denied feedback. Lock policy не отключает hard protocol/auth checks. |
| Обёртки | `Features/Wrappers/Player.cs` связывает `ReferenceHub` с wrapper через Dictionary; доступны Inventory, Items, Ammo, RoleBase, эффекты, position и т.п. | Эргономика похожая, но `Player` в SDK — façade над generational handle. Не импортировать Unity/ReferenceHub. Read/query batch для частых свойств. |
| Loader | `Loader/PluginLoader.cs:87–129` читает DLL/PDB bytes, resolves resources, создаёт instances; enable отдельно. | У нас уже есть ALC и manifest, не заменять loader ради поверхностной совместимости. |

### 2.1. Что именно добавляет EXILED

| Источник | Наблюдение | Решение SLForge |
|---|---|---|
| `Exiled.Events/Events.cs:96–107,146–157` | Явные подписки/отписки на LabAPI ReloadingWeapon, UnloadingWeapon, SendingHitmarker, SCP127 talking/experience, ProjectileExploding | Адаптеры должны использовать один Rust hook, не вызывать две копии события. |
| `Exiled.Events/Patches/Events/Player/InteractingDoor.cs` | Harmony Transpiler в `DoorVariant.ServerInteract`; добавляет ветку события на lock path, `CanInteract` vs `IsAllowed`, согласует LabAPI | Предоставить понятную policy access + cancellation + denied reason до native commit; не делать IL patches. |
| `.../Player/ChangingRoleAndSpawned.cs`, `DyingAndDied.cs`, `Hurting.cs` | Отдельные патчи жизненного цикла/урона/спавна | Семантические контракты по отдельным этапам; сверка конкретных патчей перед переносом совместимости. |
| `.../Item/`, `.../Scp*/`, `.../Map/` | Патчи специфических способностей/действий, которыми общий Player API не управляет | Типизированные action/rule hooks в модуле владельца механики; каталог B. |
| `Exiled.Events/Features/Patcher.cs` | Harmony instances, registry UnpatchedTypes, lazy patch-by-event и PatchAll | Fast path без подписчиков нужен в Rust, но не динамическое изменение machine code. |
| `Exiled.Events/Features/Event{T}.cs:232–341` | Merge sync/coroutine handlers by priority, pooled arrays, try/catch | Предсказуемый порядок и immutable notifications, раздельные sync/async контракты; не запускать coroutine с живыми mutable args после commit. |
| `Exiled.API/Extensions/MirrorExtensions.cs:897–980` | FakeSyncVar пишет target EntityStateMessage с нужными dirty bits, включая base/derived AdminToy segments; FakeTargetRpc собирает payload, component index и hash; ResyncSyncVar отмечает dirty bit | Existing codecs/schema и World, explicit one-shot vs persistent override, no arbitrary reflection. |
| `Exiled.CustomItems/API`, `Exiled.CustomRoles/API` | Самостоятельные высокоуровневые библиотеки над общим API | Собственные registries и lifecycle на существующих item/role contracts. Не переносить игровые C# классы. |

Generic и Fixes не автоматически нужны как события. Каждый patch классифицировать: **Event** (наблюдение/решение), **Rule** (заменяемый алгоритм), **Command** (явная операция), **Invariant** (исправление ядра, а не API), **Adapter** (совместимость старого плагина), **Not applicable** (Unity/клиентский объект не существует в Rust). Приложение B перечисляет 320 файлов, но конечная классификация каждого динамического patch — задача P0, не готовая карта семантики.

## 3. Публичный API: форма, доступ и правила

Частично EXISTS (SDK в `slforge/SLForge.SDK/`, namespace по папкам): `Player.Role/Inventory/Effects/Movement/Stats`, `Heal/Damage/TryHeal/TryKill`, Inventory Add/Give/Select/Remove/Clear/GiveAmmo, `Role.TrySet(RoleSpawnFlags)`, Effects TrySet/Disable/Clear, Pickup Spawn/Destroy, Firearm read + `TrySetAttachments`, Door/Room/Round/Warhead/AdminToys, `Broadcasts.TrySend`/`Player.SendBroadcast`, ограниченный `ClientWorld.TrySpawnPrimitive`. DESIGN остаются: ApplyDamage/SetShield/SetStamina, item Drop/Move, firearm reload-actions, ability activation, SSS settings, Hint/Subtitle/CASSIE, SetNickname/SetScale/SetGravity, Rules/Jobs-фасады (§3.1). Внутренние Rust paths — кандидаты с проверенными символами для основных операций; не менять их имена без необходимости.

### 3.1. Слои и ergonomics

| Слой | Предлагаемый C# интерфейс | Правило |
|---|---|---|
| Lifecycle | `Plugin`, `PluginContext`, `Subscriptions`, `Lifetime`, `Logger`, `Services` | существующий Plugin/Context расширить, не ломать текущий host ABI 2 и plugin manifest API 1 |
| Query | `Players.Get/TryGet/All`, `Player.ReadSnapshot`, `World.Query`, `Rooms.All` | cheap scalar допустим на owner context, коллекции snapshot/батч, не выдавать live dictionaries |
| Commands | `Player.Teleport`, `SetRole`, `GiveItem`, `ApplyEffect`, `Damage`, `Door.SetOpen`, `Pickup.Destroy` | authoritative command через владельца подсистемы, с reason/result, без ручной записи сырых таблиц |
| Events | `Events.Player.Joined` (отложенная доставка), `Events.Player.Hurting` (синхронно), низкоуровневые `Events.Player.RoleChanged/PlayerAdded/PlayerJoined/PlayerLeaving` (явный переход через `RunOnServerAsync` для живого мира) | одна canonical source, привязка к plugin generation; typed идут перед legacy virtual |
| Rules | `Context.Rules.Register<T>(rule, priority)` | явная композиция или exclusive provider; deterministic fallback |
| Visual | `Player.ClientWorld`, `Visuals.For(audience)`, `SyncOverrides`, `Rpc.Send` | schema-driven safe allowlist, адресная репликация, не авторитетное изменение |
| Workers | Managed-эквивалент: `Plugin.RunOnServerAsync/TryPostToOwner/RunEvery/RunOnce` + `LifetimeToken` (очередь 64, drain ≤8/0.5ms); Rust `CommandQueue` bridge не подключён | immutable snapshots, bounded resources, owner-thread application |
| Custom | `Commands.Register(name, handler, permission)` — EXISTS (permission-гейт host-side, поверхности: RA/server console/client console/Query); `Plugin.CustomItems.Register(id, appearance)` — EXISTS (единый серверный реестр в Session: тип + владелец + поколение, инстанс = native serial + process-unique generation, состояние переживает drop/pickup/locker/914/death-drops, destroy идёт через штатные removal-funnel'ы, unload/reload владельца уничтожает инстансы, handles старого поколения отклоняются; C#-фасад `CustomItems`/`CustomItemInstance`/`CustomItemType`, Rust — Session API + probe-модуль в тестах); `CustomRoles/Settings.Register` — DESIGN | стабильные scoped IDs; teardown/round lifecycle; stock client совместимость ограничена (appearance — ванильный ItemType) |

### 3.2. Обязательная карта классов, свойств и методов (первые релизы SDK)

| Группа | Чтение / properties | Команды / methods | Состояние / Rust owner |
|---|---|---|---|
| Player/Identity | Handle, ConnectionId, NetId, PlayerId, AuthState, UserId (разрешённый), Nickname, IsAlive, Team, Role, Room | TryGet, Snapshot, SendHint/Broadcast, SetNickname, SetRole, Teleport, SetScale, SetGravity | PARTIAL handle/health; `players.rs`, `player.rs`, `session.rs`, `session/movement.rs` |
| Stats/Damage | Health, MaxHealth, HumeShield, ArtificialHealth, Stamina, LastDamage | Heal, SetHealth (explicit semantics), ApplyDamage, Kill, SetShield, SetStamina | PARTIAL health get/set; `damage.rs`, `stats.rs`, `hume_shield.rs`, Session |
| Inventory | Items, CurrentItem, Ammo, Capacity, item serial + incarnation, slot, custody | Give/Remove/Select/Drop, SetAmmo, Clear, Move/Transfer | DESIGN C#; `inventory.rs`, `pickups.rs`, Session |
| Item/Pickup | ItemType, Serial, Owner, Quantity, Weight, Position/Rotation/Velocity, IsLocked | Spawn, Destroy, Transfer, SetLocked, SetTransform/Impulse (authoritative) | DESIGN; lifecycle handle generation, serial reuse, `Pickups`, `Inventories` |
| Firearm | `firearms/mod.rs::on_command_with_context`, `update_with_context_into`; `automatic.rs`, `shotgun.rs`, `revolver.rs`, `disruptor.rs`; `session/firearms.rs::process_firearms`, `session/hitreg.rs::fire` | EXISTS (after-only): ShotFired на Effect::Shot воронке (до hitreg), AttachmentChanged в on_workstation_attachment_change (покрывает workstation и admin force), ReloadStarted/Completed/Cancelled через Effect::ReloadPhase из всех четырёх механизмов в их реальных точках перехода (включая shotgun STOP-cancel без double-complete). Cancellable before-shot/reload — TODO. |
| Effects | EffectId, Intensity, Remaining, Infinite, Source | Apply/Update/Remove, query effect states | DESIGN; `effects.rs`, Session; policy for expiry/refresh |
| Roles/Abilities | Native role type/flags, effective role, resources, cooldowns, targeted entity | SetRole with flags, ability policy/activation, set supported resource; fake appearance distinct | DESIGN; `roles.rs`, `session.rs`, `scp*.rs` |
| Map/Room | Handle, Zone, RoomName, Transform, local/world conversions, connected rooms | SetLights/Color, query point, safe spawn anchors | DESIGN; `map.rs`, `session/facility.rs`, `waypoints.rs`, `sl-mapgen`, `sl-world` |
| Door/Locker/Elevator | Open/TargetState, Locks, Permissions, Health, chamber occupancy, lift state/level | SetOpen, SetLock(reason), Damage/Repair, Interact, Call/Send elevator, add locker item | DESIGN; `doors.rs`, `lockers.rs`, `elevators.rs`; collisions follow native state |
| Objects/Toys/Ragdoll | Net identity, known prefab, transform, owner, subtype fields, pose availability | Spawn supported types, SetTransform, Destroy, SetMaterial, visual-only override | PARTIAL world & toy functions, no C# surface; `objects.rs`, `admin_toys.rs`, `session.rs`, `sl-net` |
| Round/Respawn | Phase, elapsed, locks, wave tokens/tickets, objectives | RequestStart/End/Restart, Lock, SpawnWave, supported influence rules | DESIGN; `round.rs`, `round_end.rs`, `respawn.rs`, `objectives.rs`, Session |
| Facility | Warhead state, decontam phase, Tesla, generator, intercom, pocket | Start/Stop/Lock allowed warhead, generator operations, lights, announcements, supported timers | DESIGN; facility modules; no bypass of client/protocol constraints |
| UI/Audio | SSS definition/response state, supported display/announcement identifiers | Register setting, SendHint/Subtitle/Broadcast/CASSIE, supported sound/RPC, DisplayKit after evidence | DESIGN; `sss.rs`, `session/sss.rs`, `cassie.rs`, `newbroadcast.rs`, `subtitles.rs`, `voice.rs` |
| Admin | Command issuer, local permissions, reason and target | Register command/permission, local moderation actions; verified auth/security not overridable | DESIGN; `sl-admin`, `sl-auth`, `session/admin.rs`, `slrusted/main.rs` |
| Server/Diagnostics | Version, GameVersion, TickId/Rate, PlayerCount, plugin cost/queue stats | scoped timers/jobs, safe plugin commands, own data/config; no process control by normal Game API | PARTIAL; existing telemetry, host services; design extension |

Distinguish current object existence from auth readiness, player role incarnation, map epoch and plugin generation. Handle equality and dictionary keys must not collide after reconnect, round restart, item serial wrap or unload. Keep durable user identity separate from transient entity and per-connection state. Invalid reads fail predictably; no silent zero values for invalid handle. SDK errors should be typed (`StaleHandle`, `InvalidArgument`, `NotReady`, `WrongThread`, `NotAllowedInCallback`, `Unsupported`, `QueueFull`, `Cancelled`, `Conflict`, `IncompatibleVersion`, `InternalError`). Try methods return explicit status; convenience methods may throw typed exceptions. Existing current status values remain compatible.

Properties vs commands: synchronous getters may be convenient, but per-property ABI roundtrips for a whole player list are expensive. Provide `PlayerSnapshot`, `InventorySnapshot`, `RoomSnapshot` and batch access with tick/epoch fields. Setter façade calls the same command as explicit method; no direct raw field writes. During `Before*`, read only provided snapshot/decision; defer general commands to a valid later context. A command requested from an after callback must not re-enter the currently borrowed subsystem.

### 3.3. Extending existing codegen, not reflecting Rust internals

`slforge-export.rs` already handles primitives long/int/double/float/bool/string, enums, records, `IReadOnlyList<T>`, typed service calls/events using `AbiReader/AbiWriter`. `Contract` is explicit, not automatic export of arbitrary Rust methods; generated DTOs use own schema. Existing JSON in codegen metadata/configuration is not the runtime binary call transport.

DESIGN: add stable contract IDs for Game API command/query, event ID + phase, revision, field ID/type/width/signedness/nullability/bounds, mutable/read-only policy, threading context, authority, documentation, since/deprecated version. Generate C# DTO, typed façade/dispatch, encoder/decoder, XML docs, optional Markdown summary from the same existing generator; Rust implementation explicitly registers checked methods. Extend existing type model for `uint`, `ushort`, stable handle, enum widths, vector/quaternion/color, optional and bounded arrays only after roundtrip tests. Do not equate Rust `usize`, enum discriminant, layout or padding with wire ABI. Preserve the current `AbiVersion==2` host export table; introduce negotiated additive extension (size/version/capability flags) or parallel new version table, with failure before unsafe calls if host/SDK disagree. Do not append function pointers to the current unversioned-size GameApi struct in a way that old clients read invalid memory. Use stable IDs across builds; never renumber on sorting. Explicit little-endian byte widths for binary payload. No JSON gameplay bridge, no codegen of Rust algorithms, no implicit raw ownership access.

Proposed build checks: deterministic generated files from same contract (hash comparison), changed contract ID/field layout -> compatibility check; Rust↔C# golden fixtures for min/max, nullable, empty/maximum list, UTF-8, endian, wrong length/version, unknown enum, stale handles; caller-owned bounded buffers; retry of insufficient output must not replay side effects (existing service cache tests cover base invariant; extend). Existing manifest-API-1 plugins on matching host ABI 2 must still load and act as before; keep legacy host ABI rejection fixture. Any incompatible migration requires owner approval. Keep manual façade small; source of truth is contract, no hand-maintained duplicate signatures.

## 4. Система событий: точные семантические правила (DESIGN)

### 4.1. Не один универсальный callback на всё

| Тип | Когда | Что разрешено | Thread / результат |
|---|---|---|---|
| Before / Decision | После проверки входа и до выбранного irreversible commit | Изменить только перечисленные поля, `Cancel(reason)`, без прямых nested mutations | owner-thread sync; validate result, commit once |
| After / Outcome | После успешного commit (или специальный завершившийся denied outcome) | Чтение результата и enqueue follow-up | sync read-only или async snapshot |
| Policy / Rule | В точке выбора алгоритма, например loadout/recipe/access | Возврат валидного decision; no arbitrary world mutation | owner-thread sync; baseline fallback |
| Lifecycle | Переход состояния: connected/joined/spawned/destroyed/reload | Семантика зависит от стадии; освобождение ресурсов | owner-thread; immutable IDs/handles, явная valid window |
| Sample / Stream | Movement, contact, voice, replication, metrics | Наблюдение/фильтр только там, где явно безопасно; sampled/batched | bounded notification, drop/coalesce policy documented |

Событие — контракт на действие, а не сетевой packet. Один выстрел может дать один Shot, несколько Hit, несколько Damage и ноль Death; dry-fire не Shot; packet re-send не должен вызвать дубликат gameplay hook. PlayerJoined не равно spawn, connection opened не равно auth success, PlayerLeaving не равно смерть. Для отменённых и denied операций не отправлять ложный success; при необходимости отдельный `ActionRejected`/`Completed(Result)` с reason и phase.

В Rust EventBus уже есть monotonic cancel, priorities, registration order, groups/scoped lifetimes. Расширить в C# единым registry, а не создавать параллельный несогласованный bus. Предложение: priority descending; tie — стабильный plugin ID и локальный registration sequence (для current virtual callbacks сохранить прежний порядок). Любая смена политики относительно существующего Rust bus должна быть явно проверена. Cancellation sticky, позже подписанные обработчики могут наблюдать факт отмены, но не оживлять операцию. Изменяемые поля staged per handler; если handler бросил исключение, вернул invalid value/handle/enum, discard именно его изменения; ранее принятые сохраняются. Следующий handler видит валидный staged результат и cancel state. Сигнал об ошибке не бесконечно повторяется; logs rate limited. Lifecycle mutations и subscription list changes применять на безопасной границе. Не удерживать managed callback pointer после plugin generation retirement.

Для современных before-event не давать живой mutable объект за пределами callback. EventArgs действуют только во время dispatch, сохранённый объект не изменит committed state. Async notifications — immutable DTO copy, ни cancellable async, ни ожидания I/O внутри синхронного hook. Owner-thread должен проверить всё перед commit, включая freshness, operation epoch, item custody, recipient rights, finite ranges, native guards. Не использовать плагины для отмены глобальных банов, обязательной auth validation, S&C/Central enforcement. Local policy, например reserved slots или door access, получает отдельную разрешённую поверхность, но не ослабляет hard invariants. Strict Vanilla без активных extensions должен сохранить поведение и сетевую трассу.

### 4.2. Шаблон обязательного контракта события для каждого агента

```text
ID / stable name / version / before-after-policy kind
Origin: exact 15.0 method(s) + evidence; existing Rust owner symbol(s)
Trigger: actor, source (client / admin / automatic / plugin / cleanup), phase, cardinality
Preconditions: authenticated/ready, entity + epoch, custody, role, range, cooldown
Input: handle + snapshot fields, original decision, read-only and mutable fields
Mutation: ranges, enum set, ownership, how consumer uses changed value
Cancel: exact rollback or no-op; already performed side effects; required response/resync
Commit: authoritative mutation point, replication, serial/lifetime, ordering
After: exact observed outcome, error/denied semantics, cardinality, payload
Thread: safe context, reentry policy, immutable snapshot or sync decision
Lifecycle: plugin unload/reload, round restart, entity disconnect/destroy
Tests: vanilla no listener, no-op listener, change each field, cancel, invalid input,
       thrown handler, priorities, duplicate packet, late join if relevant, replay + client QA
Status: TODO / implemented / focused test / native evidence / original client accepted
```

Do not mark a whole category Done when only one action is tested. For irreversible steps, introduce the hook at decision boundary rather than attempting rollback of already sent network traffic. If native semantics intentionally differ from a desired ergonomic event, name and document both (adapter for native ordering; explicit new `BeforeCommit` for atomic decision).

### 4.3. First concrete event families and canonical insertion points

Names here are proposed; `*` means pair Before/After where operation allows meaningful cancellation. Rust functions are observed in supplied source, but exact insertion line for new code must be selected by control-flow review on final SHA. Avoid applying patches to every entrypoint independently.

| Family / phase | Existing Rust anchor | Contract and critical acceptance |
|---|---|---|
| Connection / Authentication / Ready | `sl-net/src/server.rs` existing plugin bus; `slrusted/main.rs` PlayerAdded/Joined/Leaving (3024,3360,3702,3808 in snapshot); `sl-auth` | Preserve existing 3 connection + 3 player events; separate PreAuth observation, auth outcome, Ready, spawn and disconnect. Only local policy cancellation, no auth bypass; correct retries and scene reload. |
| Damage and heal | `Session::deal_damage` (7767), existing BeforeDamage at 7939, `damage::apply_damage`, `stats.rs`, `kill/kill_with_drops` (7114/7265) | EXISTS: BeforeDamage (sentinel-safe, victim+attacker incarnation identity, staged rollback, липкий Cancel) до death-saves; PlayerDied — единая точка kill_with_drops (все kill-пути, до RoleChangeCompleted); PlayerHealed — set_health + прямые heal-записи лекарств/конфет/cola/049-2/1507/marshmallow/gift/deadman (прямые stat-записи прочих SCP-обработчиков всё ещё обходят). |
| Role/spawn | `Session::set_role_with_flags_and_context`, `change_role`, `change_role_inner` (6068,6097,6124), `send_role_pack` | NewRole/Reason/SpawnFlags, position override only separate validated hook. Cancel before clear inventory/old-role teardown. Forced role/death/round transitions documented; SCP953 registry and ChaosCar role constraints. |
| Search / pickup | `Pickups::start_search`, `update`, `cancel`; `Inventories::collect/collect_from_locker/collect_pickup` | EXISTS (after-only): ItemPickedUp из collect_pickup (source: search/locker/914/escape-reclaim, pickup_net_id), очередь в Inventories с drain в Session. Cancellable BeforePickup — TODO (armor-swap ветка роняет старую броню до collect). |
| Drop / select / use | `Session::on_drop/on_drop_ammo/on_select_item`, `Inventories::consume`, item/medicine modules | EXISTS (after-only): ItemDropped (reason проброшен через всю цепочку: voluntary/thrown/death/disarmed/admin/role-change/armor-swap/capacity/914), ItemSelected (previous/new), ItemRemoved (consumed/admin/strip), ItemUseStarted/Activated/Completed/Cancelled для лекарств, SCP-330, SCP-268, SCP-1576. |
| Firearm | `firearms/mod.rs::on_command_with_context`, `update_with_context_into`; `automatic.rs`, `shotgun.rs`, `revolver.rs`, `disruptor.rs`; `session/firearms.rs::process_firearms`, `session/hitreg.rs::fire` | Decision before ammo/cooldown/shot commit in each mechanism, once per accepted shot; DryFire, ReloadStart/Progress/Complete/Cancel, Attachments. Hit/Damage use separate pipeline. Cancel packet corrections/no ammo decrement/animation stuck. Burst and repeated input, 127, 14/16 shell, client regression. |
| Grenade & projectiles | `session/grenade_actions.rs::on_throwable`, `release_primed_grenade`, `explode_grenade`, `explode_blast_prepared` | Start/throw/detonate before and immutable result; distinguish destroy/no explode and chain. Do not invoke arbitrary callback from physics worker. |
| Effects | `effects.rs::enable/change_state/set_state/disable/advance/reset/use_medicine` (все записи интенсивности идут через pending_changes очередь), `Session::enable_effect/update_effect_ticks`, drain в конце update и на entry points | EXISTS (after-only): EffectStateChanged ровно один раз на фактическое изменение интенсивности из любого пути (admin/plugin/SCP/item/expiry/role reset/medicine), без дублей и без событий по тику без изменения; forced Hypothermia зеркалится в store и идёт тем же путём. BeforeEffectChange с source/duration и cancellable-семантика — TODO. Disconnect очищает очередь; drain пропускает ушедшие соединения. |
| Movement | `session/movement.rs::update_movement_with_preparation/update_motor`, `Session::teleport`, `set_scale/set_gravity`, `motor.rs` | Teleport/scale/gravity and mode transition decisions; ordinary movement sampling opt-in, not blanket mutable hook in solver. Inputs finite/physics safe. |
| Door and map | `Doors::interact_with_feedback/interact`, `set_open`, `change_lock`, `apply_damage`, `repair`; `session/facility.rs::flush_door_ops_with` | EXISTS (after-only): DoorInteracted диспатчится в main tick только при фактическом переключении двери (opened=новое состояние); SCP-079 door ops идут мимо (отдельный путь, TODO). |
| Locker / elevator | `Session::locker_interact/elevator_interact_with_collider`, `elevators.rs::interact/set_destination/update`, `lockers.rs` | EXISTS (after-only): ElevatorUsed при принятом interact, LockerToggled с chamber/opened из LockerInteraction::Toggled; записи через Session pending queue с drain на update/entry points. |
| Round / waves | `Session::start_round`, `spawn_wave_now`, `force_spawn_wave`, `update_round_end`, `cancel_round_ending`; `respawn.rs` | EXISTS (after-only): RoundStarted после назначения ролей (players_spawned), WaveSpawned с committed count в конце spawn_wave_now, RoundEnded в точке lifecycle commit (winner wire value). Отмена escape-роли гейтит награды (committed bool). |
| Warhead / decontam / Tesla / generators | `session/warhead.rs::interact_warhead/update_warhead`, `session/decontamination.rs`, `session/tesla.rs`, `generators.rs` | EXISTS (after-only): WarheadStarted (panel/admin/prepared старты через pending queue) и WarheadDetonated (Detonate arm). Decontamination/generator/tesla события — TODO. |
| SCP914 | `session/scp914.rs::interact_scp914/update_scp914/set_scp914_recipes`, `scp914.rs` | ChangingKnob, activation, refining player/item/pickup, validated replacement recipe; serial/custody and deterministic RNG, cancel before consuming input. |
| SCP abilities (all roles) | owning `scp*.rs`/`session/scp*.rs` plus canonical damage/effect/role | EXISTS (after-only): AbilityUsed на едином входе on_subroutine_with_doors для всех ролей (включая 079/3114/flamingo ранние ветки) с role+subroutine index; детали эффектов способностей — через damage/effects/role воронки. Typed per-ability payload — TODO по мере надобности. |
| 15.0 SCP953 | `session/scp953.rs::on_scp953_subroutine/run_scp953_action/scp953_grapple_init/scp953_send_fate/send_scp953_late_join` | DESIGN slash/pounce/bewitch/essence/foxhunt/disguise/grapple; terminal notification snapshot (not mutation of pose). Gate: Phase2 Abandoned lifecycle verified before exporting. |
| 15.0 ChaosCar | `chaoscar.rs::validate_frame`, `Session::on_chaoscar_subroutine` (6791), existing role relay and session dispatch | DESIGN enter/exit/driver/passenger and state outcome; vehicle poses sampled. Verify original client's actual role/render and ownership; no arbitrary physics override. |
| SSS / Toys | `session/sss.rs::sss_on_response/sss_on_status/sss_activate`, `Session::spawn_admin_toy/interact_admin_toy` | Scoped setting IDs, verified value/range/recipient, InteractingToy, action result; teardown settings/toys and reject stale responses. |
| Voice / communication | `voice.rs`, `sl-voice`, `session/intercom.rs`, `cassie.rs`, `newbroadcast.rs`, `subtitles.rs` | Voice route policy before fanout with privacy/mute checks; avoid audio copies per listener; no auth bypass or hidden recording. CASSIE/broadcast/hint content before send, caps, client support. |
| Moderation / RA | `sl-admin`, `session/admin.rs`, `sl-auth`, `slrusted/main.rs` | Local commands/permissions, audit lifecycle; events cannot grant global moderator, central credentials, or suppress mandatory global restrictions. |

For SCP per-role planning: 049 attack/resurrect/sense; 0492 attack/consume; 079 camera/door/Tesla/tier/experience/energy; 096 target/rage/charge/attack; 106 stalk/teleport/pocket; 173 blink/observe/teleport/tantrum; 939 lunge/focus/mimic/cloud; 3114 disguise/strangle/slap; 127 talking/experience/regen; SCP items 018, 207/anti207, 244, 268, 330, 914, 1344, 1507, 1509, 1576, 1853, 2176, 2536, seasonal 559/956 etc. These are families, not assertions about exact 15.0 method names or cancellation support. Map exact native action in P0/P3 for each. Existing `Session::deal_damage`, effects, item custody and role change remain canonical downstream events.

## 5. Rules, custom gameplay и отсутствие необходимости в Harmony

### 5.1. Правило — явная точка замены алгоритма

Обычное before-event изменяет подготовленное действие; Rule выбирает алгоритм/результат. Не добавлять десяток событий с огромным mutable context вместо конкретной точки выбора. C# provider возвращает DTO, которое Rust принимает или отклоняет, затем штатная реализация выполняет единственный commit. По умолчанию вызывается оригинальный Rust алгоритм. В `Strict Vanilla` (предлагаемый профиль, не существующий гарантированный режим) вмешательство в игровую семантику выключено; расширенные правила разрешаются только в отдельно согласованном Extended профиле. Установка расширения не является разрешением на подключение к официальному Central Server. Проверка production policy остаётся отдельной задачей.

| Правило (DESIGN) | Данные на входе / результат | Rust точка применения и ограничения |
|---|---|---|
| `IDamageRule` | Source, Kind, role/effect context, damage input; validated multiplier/value/policy | `deal_damage`, не отменяет обязательные security/protocol guards; порядок modifiers зафиксировать, не менять существующую семантику молча |
| `IRoleAssignmentRule` | Candidates, allowed roles, round mode, team constraints, deterministic RNG context; role selection | round start/respawn в `Session`, `roles.rs`; результат валиден в registry, fallback vanilla; не отправлять роль, которой клиент не знает |
| `ILoadoutProvider` | Native role, spawn flags, allowed item types; item/ammo list | role spawn и inventory; limits, unique serials, no partial grant |
| `ISpawnPointRule` | role, zone, map snapshot, native candidate points; validated transform | `spawnpoints.rs`, `Session::change_role_inner`; physics, finite coordinates, rotation and flags |
| `IInventoryLimitRule` | owner/role/category/context; bounded capacity/limit | `Inventories::category_limit/ammo_limit/can_collect`; клиентские hard limits остаются, не обещать > stock client slots |
| `IFirearmRule` | action kind, weapon snapshot, requested mode; typed damage/rate/spread/ammo policy | owning firearm state machine; accepted shot, chamber, reload, correction и client constraints |
| `IScp914RecipeProvider` | Knob, input item/custody, mode, seeded draw; valid outputs | `scp914.rs`, `session/scp914.rs`; transactional input/output, serial policy, native probabilities baseline |
| `IDoorAccessRule` | door, actor, lock reasons, native permission result; decision and feedback reason | `Doors::interact*`; explicit gameplay permission override, not global auth bypass, avoid resurrecting invalid request |
| `IRoundEndRule` | alive/team/round snapshot, native outcome; continue/end result | `Session::update_round_end`; only safe phases; timeout/invalid returns default |
| `IRespawnWaveRule` | faction, tickets, wave composition, spawn snapshot; bounded plan | `respawn.rs`, `spawn_wave_now`; deterministic vanilla fallback |
| `IEffectRule` | actor, effect, source, requested duration/intensity; transformed value | `effects.rs`; expiry/reset invariant; no arbitrary client effect IDs |
| `IScpAbilityRule` | native ability enum, actor incarnation, target candidates, cost/cooldown; accept/adjust | role owner module; validate ability and cooldown; terminal grapple state not arbitrary transform replacement |
| `IVoiceRoutingRule` | channel, sender, valid receiver candidates; subset or allowed local routing | voice routing, preserve privacy/mute/moderation; no automatic voice capture |

Single-writer rules (role assignment, recipe provider) use an explicit exclusive provider per scope or reject conflict; composable rules (damage multipliers, allowed limits) declare deterministic priority order, input/output validity, baseline/short-circuit. Do not select different provider by hash-map iteration. For RNG-sensitive rules generate inputs at same phase as baseline or separate deterministic stream; missing/no-op rules cannot consume random draws. Rules must be cheap; heavy inference/generation uses cached immutable plans prepared beforehand, not synchronous I/O in owner-thread.

### 5.2. Custom Items (EXISTS) и Custom Roles (DESIGN)

Рабочий пример: [инъектор](../slforge/tests/FixturePlugin/MedicalInjector.cs) и
[его Rust-вариант](../crates/sl-game/tests/slforge_sdk/plugins.rs). В C# наследуйте
`CustomItem`, задайте постоянные `Id` и `Appearance`, необязательное имя `Name`.
В `OnEnabled` запланируйте регистрацию `OnServerReady(() => CustomItems.Register<MedicalInjector>())`.
Выдавайте в безопасной фазе: `player.Inventory.Add<MedicalInjector>("dose:7")`.
Состояние относится к данному предмету, а не к общему объекту определения. В
`OnUsed(ItemUsedEvent ev)` читайте `ev.State`: это копия при использовании, даже если
к моменту обработки предмет уже израсходован. Поиск по старому серийному номеру не нужен.
Другой плагин может подписаться через `OnItemUsed<MedicalInjector>`. В примере эффект
реагирует на использованный тип, а не на успешный разбор конкретной дозы.
В Rust используйте `cx.custom_item::<T>()`, `cx.on_item_used::<T>(...)` для наблюдения,
`player.inventory().add_custom::<T>(game)`
и `item.set_state(game, value)`. В обоих случаях регистрация и состояние принадлежат
серверу; внешний вид остаётся штатным. Дальнейшие цели для ролей и совместимости ниже
не являются перечнем уже поддержанных функций.

EXILED имеет отдельные `Exiled.CustomItems/API` и `Exiled.CustomRoles/API`; это надстройки над обычным API, а не повод создавать второй сервер. Реестр custom definitions keyed by stable plugin ID + local key/version; native item/role remains actual client-visible type. For custom item, separate definition and instance identity (native serial + incarnation); preserve state on drop/pickup/locker/914, transfer inventory on death, removal/reconnect, no alias when serial wraps. Metadata may persist by explicit plugin-owned versioned storage, never by stale handle. Hooks register use/shot/effect/custody policies and lifecycle events. Base item selection must match actual supported prefab; cannot invent client item enum/model. Existing confirmed 14.x keycard icon experiment is a capability to revalidate, not proof of arbitrary images/first-person model swapping in 15.0.

Custom role is a server-side logical role attached to valid native role; define base type, allowed team/faction semantics, loadout, stats, ability rules, respawn/score participation, death cleanup and client visibility policy. A custom role need not require changing network role ID. Fake appearances do not change authoritative collision, team, health, role action permissions or damage. For client UI/protocol limits prefer supported base-role appearance and existing messages, or clearly mark client mod required. Do not introduce unknown client roles or illegal network values. A plugin unload needs a deterministic disposition of its instances: remove temporary items/roles, convert to documented vanilla base or owner-approved handover. Never leave custom role referencing dead callback. Round lifecycle resets instance state; durable configuration stays.

Proof scenario: 2 players, one custom medkit using stock supported item, pickup/drop/transfer, effect, cancel use, death, 914 policy, reload/unload and round restart, repeated same serial reuse. Second scenario: custom base human role, assign/loadout/health, death/escape/respawn, late join; plugin unload converts/cleans state without unknown client enum. Real stock-client checks before promise.

### 5.3. Custom Effects (implemented server extension, 2026-12-14)

**Основной API.** [Bleeding](../slforge/tests/FixturePlugin/Bleeding.cs) задаёт
`TickInterval = 0.5f`. Регистрируйте `CustomEffects.Register<Bleeding>()` в
`OnServerReady`. После использования инъектора
`ev.Player.Effects.Apply<Bleeding>(duration: 1.25f, intensity: 2)` создаёт независимый
экземпляр. Поведение задают `OnApplied`, `OnTick` и `OnRemoved`, без обязательной
скорости лечения. Для регенерации вызывайте `Player.Heal` в собственном `OnTick`.
`Has<Bleeding>()` отвечает, есть ли хотя бы один экземпляр. `Remove<Bleeding>()`
снимает все экземпляры типа у данного игрока и возвращает их число; для одного
сохраните результат `Apply` и вызовите `Remove()` на нём. В `OnRemoved` проверяйте
`TryGetPlayer`, не обращайтесь к состоянию уже удалённого эффекта. Поля класса
принадлежат одному экземпляру. Если время вышло до первой обработки в очереди,
поведение не запустится. Для запущенного эффекта очередь может доставить последний
тик уже после истечения времени: используйте захваченную интенсивность и локальные
поля. Ручное снятие или смена роли отменяет ожидающие тики.
В Rust реализуйте `CustomEffect` с `TICK_SECONDS` и `on_tick`; через
`cx.custom_effect::<T>()` и `player.effects().apply::<T>(game, duration, intensity)`
используется тот же реестр, не второй таймер.

**Advanced: совместимость с прежним API.** Указанная ниже скорость HP/s относится
к низкоуровневому контракту. Обобщённые методы выше передают ноль; для них это не
настраиваемая часть публичного поведения. Не включайте оба пути лечения одновременно.

One owner-thread `sl_game::Session` store serves Rust modules and managed
plugins. This is not a vanilla status slot. A custom type never allocates a
client effect ID or modifies the client schema. Use the existing health API
for regeneration; use separate, supported visual APIs if presentation is needed.

* Registration: unique UTF-8 token (same validation as Custom Items), at most
  1,024 registered types. Register once from owner work; dispose by matching
  registration generation. Explicit type removal or unloading its owner
  removes the live stacks. Static Rust modules pair unregister with
  `Session::unregister_custom_effect_owner`; managed removal is automatic in
  the owner-context unload/reload command. This is not a dynamic Rust loader.
* Apply to a living player. Each application adds an independent stack;
  enumerate by player + type in application order, or refresh one by its
  generation. Maximum 128 instances per player, 16 KiB UTF-8 state per
  instance, no NUL. Intensity 0..10,000 is a plugin-defined value, **not**
  a multiplier for the explicit 0..1,000 HP/s rate. Duration (0, 3,600] s;
  tick interval [0.05, 60] s. Non-finite or out-of-range values are rejected.
* Time is the simulation clock. Updating parameters replaces remaining time
  without resetting the tick cadence or retroactively changing accrued HP.
  At most one tick callback per stack per update; late frames coalesce, but
  healing is settled only through the deadline, including any fractional
  tail. A final due tick precedes expiry. Removal is not an extra heal.
* Apply dispatches `BeforeCustomEffectApplied` (74, cancellable with validated
  intensity, duration and rate), then `CustomEffectApplied` (75) only on
  success. `CustomEffectRemoved` (76) carries the captured player identity and
  cause; `CustomEffectTicked` (77) carries remaining time. Bits 60..63 exhaust
  the current 64-bit managed interest word. Further flags need a versioned
  second word; never wrap or alias a bit.
* Death/role change, disconnect or identity replacement, manual removal,
  expiry, owner unload and round replacement invalidate instance handles.
  Round replacement transfers only effect definitions; old-generation
  instances and timers are not retained. The ID of a connection alone is
  insufficient to authorize a deferred action.

Advanced C# plugin owner work (e.g. queued from an `ItemUseCompleted` subscription
after matching the spawned Custom Item serial). Register the type separately,
once, using `CustomEffects.Register("demo:regen", 0.5f)`. Live API calls are
not allowed during raw event dispatch; defer and revalidate the captured identity. Prefer the public `OnUsed` example above for new code:

```csharp
var identity = e.IncarnationIdentity;
_ = RunOnServerAsync(() =>
{
    if (!identity.TryResolve(out var player)) return;
    if (CustomEffects.TryApply(player, "demo:regen", 1, 4, 5, "tonic", out var effect))
        effect.TryExtend(1);
});
```

Rust owner work after validating the queued player's incarnation:

```rust
// Register once at module activation:
session.register_custom_effect_type("demo:regen", "demo", 0.5)?;
// At completion:
if session.plugin_player_incarnation(conn) == incarnation
    && let Some(g) = session.apply_custom_effect(
        conn, "demo:regen", 1.0, 4.0, 5.0, "tonic", players, server)
{
    session.update_custom_effect_params(conn, incarnation, g, 1.0, 5.0, 5.0);
}
```

For a typed Rust effect, keep the exact handle returned by
`player.effects().apply::<T>(game, duration, intensity)` or delivered to its
callback. Call `effect.extend(game, 1.0)?` to add one simulation second to
that stack, like C# `effect.TryExtend(1)`. Other stacks, intensity, native
healing rate, opaque state and tick cadence stay unchanged. Owner-thread and
generation checks still apply: expiry, role change, disconnect or unload cannot
turn an old handle into a new stack. Extending an existing handle does not
enumerate or grant access to any other plugin's effects.

Executable examples with real item use, HP assertions and lifecycle checks:
`crates/sl-game/tests/custom_items.rs` (`RegenProbe`) and
`slforge/tests/CustomItemsFixture/CustomItemsFixture.cs` with
`crates/slrusted/src/slforge.rs::managed_custom_items_round_trip`.
Use the .NET 10 x64 **nethost.dll**, not hostfxr.dll, with
`slforge/tests/run-gameplay.ps1 -Nethost <path>`. Build SDK and host together.

## 6. Network API, Fake RPC / SyncVar, ClientWorld

### 6.1. Current Rust primitives and destination design

`crates/sl-net/src/world.rs` already handles known objects/observers, net ID assignment, spawn and ready, destroy and disconnect, observer-specific initial payload, targeted RPC, packed entity state and tick cache. `sl-proto/src/schema.rs`, `templates.rs`, `values.rs` own schema/template/value information. `mirror-proto` owns codec/message contract. `sl-game/src/distribution.rs` and role/FPC paths own role/position visibility, `admin_toys.rs` and Session own supported toys. Before codegen changes inspect actual schema for 15.0 component order, nested base/derived segments, owner-vs-observer serialization, dirty masks, RPC function IDs, dynamic payload codecs, sync object operation sequence. A name match alone is insufficient. EXILED `MirrorExtensions` fake sync uses reflected masks and writer; Rust has a better basis for typed generated schema contracts. Do not duplicate network world or new global serialization pipeline.

| API (DESIGN) | Semantics | Candidate location |
|---|---|---|
| `Rpc.Send<T>(entity, audience, typedRpc, args)` | one-shot existing client RPC to authorized, ready, observing recipient. Validate prefab/behaviour/arg length/type; default actual observers. No raw remote function name/string or arbitrary payload in default SDK. | existing `World::send_rpc/send_target_rpc`, schema binding in `sl-proto`, command in SLForge |
| `Visuals.SetOnce(entity, field, value, audience)` | explicit temporary client state; later normal replication can replace; document it | typed entity state serializer, not global `World` mutate |
| `Visuals.Override(entity, field, value, audience, lifetime)` | persistent server-side *visual overlay* on normal state per recipient; return token | scoped overlay index keyed by world epoch/entity gen/component/field/recipient gen/plugin gen |
| `OverrideToken.Dispose()` | remove own layer; send next winning layer or current authoritative value (not stale old snapshot) | owner-thread cleanup and targeted state |
| `ClientWorld.Spawn(prefab, transform, audience)` | known client prefab, allocated collision-free net identity, visual-only, not registered as ordinary gameplay entity/physics by default | integrate World identity/observer/lifecycle contract, separate namespace/logical registry, no second authoritative world |
| `ClientEntity.Update/SetAudience/Destroy()` | per-recipient state, initial spawn/update/hide/destroy; known lifecycle only | World integration + plugin scoped resources |
| `Player.Appearance` | dedicated typed role/position/name/scale view where native client supports it | existing role visibility/distribution, schema; not generic override of every gameplay field |

Separate three concepts: (a) authoritative `SetOpen` changes game and network; (b) persistent fake `DoorVisual.TargetState` affects chosen clients only and may cause apparent collision mismatch, so label visual, restrict when client prediction/collision affected; (c) real object with custom observer set may have authoritative gameplay and collision; policy must explicitly declare physical semantics. ClientWorld visual entities should not become valid pickup, damage target, interactable or ownership-command source automatically; any supported interaction has separately validated server handler, distance, identity and recipient policy. Do not allow arbitrary client code, executable content, local files/registry access or network messages that violate security. Stock client understands only built-in serialization and assets. No arbitrary mesh/texture upload promise merely because Mirror contains serializer.

### 6.2. Persistent overlays: critical algorithm

- Store authoritative state untouched. At initial spawn and delta preparation, compute recipient-effective field from current authoritative value + active scoped overrides. Define conflict policy stable by priority, then registration/token order; highest wins. Clear by token or plugin scope; no blanket removal of another plugin's layer. Membership change removes former receiver's view safely.
- Base replication cache may serialize once and clear dirty bits once per object. Do not reserialize/reclear shared dirty state for each recipient; compose read-only per-recipient plans/deltas from snapshot and overlay changed set. Share identical payload only when view content and lifecycle are identical. On overlay create/change/remove mark that recipient's view dirty, not global field. Unrelated authoritative updates must not reset an active overlay; authoritative field changes while overridden are masked only for that recipient. On removal restore latest value. Test base/derived behavior groups and SyncObject full/delta cases; first slice only scalar supported SyncVar, SyncObject separate work.
- Maintain receiver-known spawn state and epoch. Never send state/RPC before spawn or to unready/removed connection; spawn/delta order per reliable channel. Late join is explicit audience policy (`FixedConnections`, `CurrentAndFutureAuthenticated`, `Predicate` evaluated safely on owner) not implied by old connection ID. Reconnect defaults no inheritance unless a durable authorized audience policy says so. On role change/entity destroy/world reset clean stale handles, queues and overlays; plugin unload removes owned overlays and visual entities before old generation dies.
- Bounds: per-plugin objects/overrides/recipients/bytes per tick and payload length; no unbounded per-recipient dictionary. Quota errors returned to plugin. Inflight requests versioned and dropped if plugin generation, object generation, world epoch or connection generation changes. Replication baseline no-plugin must not allocate per recipient or alter packet order. Do not let worker threads call World or serializers with mutable state; prepare view snapshot safely and commit on owner.

### 6.3. Minimal network acceptance (P5)

Use a supported primitive/light toy from real 15.0 schema; 2 ready clients A/B, plus reconnect and late join C. Spawn visual object visible only A; B and C never receive unintended spawn/RPC/EntityState. Update transform/color; normal authoritative unrelated update occurs; override persists, then clear restores latest base; test second plugin layer and unloading first/second; test wrong target/type/oversized payload rejected; despawn on plugin unload, round reset and disconnect, no command access from unobserved object. Original client sees expected result (and no unadvertised collisions), no cross-recipient payload leak, exact expected packets with strict schema fixture. Test target RPC separately one-shot; no external Central Server. Then expand to actual DisplayKit, AdminToys, UI, visual effects and audio based on supported fields. `SendFakeSyncObject` and arbitrary state scripts are **not** first slice.

## 7. Hot lifecycle, async runtime, plugins developer experience

### 7.1. Hot lifecycle — загрузка и замена на работающем сервере

**Обязательное свойство проекта:** операторы могут установить, включить, обновить, отключить и удалить поддерживаемый плагин в ходе раунда, не перезапуская SLRusted, не меняя map epoch и не разрывая подключения сами по себе. Для обоих языков это единый lifecycle contract. Горячая замена всего ядра, CLR/SDK host, протокола и игровых DLL сюда не входит. Плагин, который сам запрашивает restart или меняет игровое состояние, может сознательно изменить раунд; это не эффект loader. Не обещать zero downtime произвольному коду.

#### 7.1.1. Что реально работает и чего не хватает

| Механизм / точка интеграции | Фактическое состояние переданного дерева | Требуемое изменение (DESIGN) |
|---|---|---|
| `slrusted/src/slforge.rs::Runtime::start` | При выключенном `settings.enabled` возвращает None; создаёт GameApp, linked builtins и запускает CLR; `attach` подписывает host на EventBus | Отделить общий lifecycle от запуска CLR; независимый native backend. Для первой версии включение C# host по-прежнему при старте; hot CLR bootstrap не обещать |
| `Runtime::command` / `command_with_game_api` | `slforge list/costs/load/reload/unload`; синхронный host command; Game API публикует owner-context на время команды, затем очищает | Lifecycle requests с request ID, отдельные prepare/commit; ограничить live mutation при подготовке, не удерживать context между тиками/await |
| `slrusted/src/main.rs`, блок обработки console `trimmed.starts_with("slforge")` | Вызов `command_with_game_api` в owner loop | Использовать этот вход для enqueue/accept, выбрать явную safe commit фазу после окончания активных borrow и dispatch, до следующего канонического gameplay dispatch; не переносить Session на другой поток |
| `PluginManager.cs::Load` (137+) | Проверяет manifest API 1, ID, зависимости; создаёт collectible ALC, экземпляр, Context; `OnEnabled` затем `plugins.Add`; при исключении cleanup scope и запрос unload | Не публиковать новые subscriptions/services/resources до атомарной активации. Legacy OnEnabled остаётся поддержанным, но не обещать ему полную staging rollback |
| `PluginManager.cs::Reload/Unload` (177–195) | Reload = Unload → Load. Dependents блокируют unload, старый экземпляр удаляется до OnDisabled; finally Remove + ALC.Unload. Нет отката при ошибке новой DLL | Prepare first, scope quiescence, commit generation swap, controlled rollback либо Disabled |
| `PluginManager.cs::CheckLifecycle` | Owner thread и `dispatchDepth == 0`; lifecycle внутри callbacks запрещён | Распространить на оба backend, проверять native calls, leases и graph; отложить запрос из callback |
| `PluginManager.cs::Remove/Context.Get/Register/LoadShared` | Удаляет services/abiServices по scope; `Get<T>` может вернуть реальный объект сервиса; shared assemblies закрепляются в SDK ALC и требуют совпадения имени/hash | Epoch-aware service proxy для новых контрактов; не давать долгоживущие ссылки на provider; immutable shared contract versions, проверка конфликтов до commit. Не обещать очистку произвольных legacy references |
| `PluginLoadContext` | `AssemblyDependencyResolver`, shared contract lookup, dependency directory probing, загрузка unmanaged dependencies | Пакет с неизменяемым содержимым, shadow copy, явная политика managed+native dependency lifetime; ALC unload не доказывает освобождение всех unmanaged ресурсов |
| `resources.rs::PluginEpochs` | `register`, `reload`, `unregister`, `enter/leave`, `is_current`; reload/unregister отказывают при in-flight | Использовать как authoritative epoch registry, добавить staging/quiescing admission без преждевременного `reload`; epoch retired не оживлять |
| `resources.rs::CommandQueue/BackgroundResults/PatchRegistry` | Owner-affine staging, current epoch checks, `discard_epoch`, commit-only drain; PatchRegistry хранит declarations, не ставит машинные hooks | Подключить к lifecycle, завершать requests явным результатом при discard, ограничить commit batch, scoped typed rule registration |

Номера строк относятся к архивному снимку, не к будущему HEAD. Условие текущей горячей C# загрузки — managed host включён и исправен. Путь запуска host и shared DLL не обещаем обновлять на лету. Текущий Rust linked module не является динамическим DLL/SO-плагином. Новые команды/статусы/функции ниже — DESIGN, не инструкция к уже установленному серверу.

**Alpha 5 `352f1943`, static review:** production `Runtime::start` supplies linked
`CounterModule` and `SceneModule` to `native::Linked`; dependency ordering,
registration rollback and reverse-order retirement are already present.
`GameApp::unregister_module_with_bus` removes scoped subscriptions and refuses
removal with dependents. The separate Rust SDK `Plugins::load/unload<P>` uses
compile-time plugin types and scoped cleanup; it is not connected to a native
package loader. In Rust-only mode the console supports status/list, not native
load/reload/unload. Managed ABI 22 belongs to the existing C# bridge and is not
a stable Rust trait-object or shared-library ABI. These are source observations,
not new runtime test results.

Implementation plan, subject to a separate authorization: (1) specify and
version a separate C-compatible native plugin contract, with size/version
negotiation, opaque generation handles and bounded data; retain managed ABI 22;
(2) validate immutable packages and dependency graphs before executing plugin
code, then stage registrations without gameplay authority; (3) at an owner
safe point quiesce the old generation, atomically publish the new one and revoke
its old callbacks, commands and service leases; (4) pin retired libraries until
all in-flight calls and owned work are demonstrably finished, defaulting to
process-lifetime pinning if physical unload is not qualified; (5) qualify
failed activation, duplicate events, stale handles, cleanup, dependent and
independent plugins, round changes and both platforms before exposing operator
commands. The detailed lifecycle and acceptance matrix below remain the design,
not an implementation or a promise to unload arbitrary native code safely.

#### 7.1.2. Общая машина состояний, admission и транзакция обновления

```text
Discovered -> Validated -> Prepared (not visible)
                               |
                       owner safe point
                               v
                          Active(epoch N)
                               |
             request reload / unload / disable
                               v
                    Quiescing (admission closed)
                               |
                  no in-flight owner callbacks
                               v
                 Commit new epoch OR keep old
                      |                  |
                 Retired N           Active N
                      |
           Cleanup -> RetiredPinned / Reclaimed
```

`Faulted`/`Disabled` — явные исходы с причиной. Одна lifecycle-транзакция на plugin ID или dependency closure; конкурентные reload requests объединяются только при совпадении ожидаемого package digest, иначе Conflict. `request_id`, plugin ID, old/new package digest, old/new epoch, target build, phase/result и длительность записываются без секретов. Публикация поколения — линеаризационная точка owner-thread. `Prepared` не принимает live Game API, callbacks, commands или jobs. Подготовленный кандидат имеет staging transaction ID, не active epoch. Не использовать два current epochs у одного slot. При rollback после retirement старый код может активироваться заново **только с новым поколением**, иначе старые queued commands снова стали бы действительными. До retirement можно сохранить прежнее поколение, если оно реально остаётся активным и не произошло необратимых teardown действий.

Порядок операции `reload` (для native/managed единый, различается backend):

1. Accept: проверить полномочия оператора, expected active epoch, ID, lifecycle locks, очередь. Ответ Accepted не равен Applied. Новые запросы из event/callback/worker только enqueue, never wait synchronously.
2. Prepare: копирование пакета, вычисление hash, проверка manifest/version/ABI/platform/dependencies/разрешённых путей и доступного места вне критического тика. Не исполнять произвольный plugin init на worker с игровым контекстом. Загрузка CLR/OS library может выполнять пользовательский код; metadata validation не является sandbox. Все затраты loader измерить; большие/небезопасные операции не обещать выполнить в бюджет одного тика.
3. Stage: создать новую изолированную версию, проверить contracts, подготовить staged registrations и state migration. Пока старый активен — не дать новому принимать события, регистрировать живые сервисы или изменять мир. Новый SDK предоставляет `Prepare/Activate/Deactivate` (имена предварительные) с ограниченным контекстом; `OnEnabled/OnDisabled` legacy bridge имеет более слабую гарантию, описанную ниже.
4. Quiesce: на owner safe point закрыть admission старого поколения в общий registry, остановить выдачу leases/callbacks, исключить новые timers/jobs/commands. In-flight synchronous owner callbacks должны уже закончиться (иначе отложить запрос). Для scoped tasks отмена кооперативная; ожидание, I/O и GC вне owner tick. Пока gate закрыт, механика использует проверенный vanilla fallback; для обязательной эксклюзивной custom rule предусмотреть запрет mid-round reload либо явный safe conversion. Не оставлять полусостояние.
5. Capture & validate: если нужен handoff, получить bounded versioned state DTO и проверить миграцию в candidate scope. Не передавать объекты старого ALC, native pointers, delegates, raw handles или незавершённые tasks. Уточнить состояние зависимых сервисов и ресурсов после quiesce. При невалидном состоянии — отказ до commit, старый пакет сохраняется.
6. Commit: после повторной проверки epoch/graph/schema, без callback reentry атомарно заменить активный registry view и generation для всей транзакции. `PluginEpochs::reload` сейчас меняет generation немедленно; вызывать только на фактической границе. Публиковать только проверенные staged registrations, вернуть результат ошибки для stale commands. Живые игровые команды candidate применяются обычным validated owner pipeline после commit; невозможный результат не откатывает уже прошедшие тики. Старый lease не может вызвать новый provider по случайно повторённому адресу.
7. Retire: отозвать старые handles/leases, удалить event/rule/command registrations, timers, queues, overlays; завершить ожидающие операции `Cancelled/PluginRetired` ровно один раз. Важно: `discard_epoch` сейчас возвращает число удалённых записей; нужна корреляция request IDs и completion records, иначе C# Task/Rust Future останется висеть. Cleanup использует отдельный budget/priority lane, не блокируется очередью плагина. После commit старый callback не может вернуться к миру.
8. Reclaim: запрос ALC.Unload или logical native retire; наблюдать outstanding references/jobs/library leases. Состояние `RetiredPinned` означает код в памяти без права выполнять gameplay; `Reclaimed` только по наблюдаемому доказательству backend. Пакеты сохраняются для ручного rollback до установленного лимита; не удалять загруженные файлы и не крутить GC на игровом потоке.

Гарантия транзакции распространяется только на host-owned registry, staged registrations, проверенные handoff и ещё не исполненные команды. Произвольные файловые/сетевые side effects, пользовательские потоки, unmanaged init/cleanup и уже исполненные игровые действия не откатываются. Legacy `OnEnabled` может иметь side effects и вызывать live APIs: для старых плагинов разрешить совместимый режим с preflight и явным restore previous package / Disabled, без ложного обещания atomic rollback. Для нового transactional contract запретить обычный Game API на prepare, staged registration не становится видимой раньше commit. Если ошибка после retirement, восстановление из старых bytes — новый epoch и отдельный activation; при невозможности восстановления — Disabled/Faulted и vanilla fallback либо согласованный переход custom state. Не автоматически повторять необратимый `OnEnabled`.

#### 7.1.3. C# backend: не переписывать рабочий загрузчик

Сохранить `PluginManager`, `PluginLoadContext`, `Plugin`, `SLForgeModule`, manifest API 1, host ABI 2 и действующие console commands; расширять через negotiated capability/новый контракт. Для новых lifecycle contracts выделить staging context и active context, общий registry Rust выдаёт epoch. Список `Ids` и managed virtual dispatch меняется только на owner boundary; не допускать новый callback во время swap. Runtime callbacks Rust host остаются один раз зарегистрированы; не заново attach на каждом reload, поскольку это может дать duplicate events. При пустых subscribers использовать fast path после отдельной проверки существующего attach semantics.

Shadow-copy каждой версии: копировать весь package closure (entry DLL, deps.json, private dependencies, native dependencies и необходимые resources) в отдельный неизменяемый staging directory, а не только entry DLL. Не менять существующие DLL на диске in-place: на Windows загруженные assemblies/native DLL могут удерживать file handles. Перед загрузкой проверять хеши, readiness marker и отсутствие изменившихся файлов; пути не выходят за разрешённые roots. SDK/shared assemblies не копируются как отдельная type identity в каждый ALC: проверять `AssemblyName` и hash, несовместимая shared contract версия требует side-by-side спроектированного контракта либо перезапуска host. `LoadShared` сейчас публикует shared assembly до завершения plugin load; предусмотреть preflight и считать уже загруженную shared assembly необратимой host-level операцией, а не обещать её rollback.

После удаления scope не хранить plugin `Type`, `Assembly`, instance, exceptions с сильной ссылкой на тип, delegates и task continuations в default ALC или Rust FFI tables. Возврат `Context.Get<T>` реального provider object у legacy API может удерживать старый ALC: новые proxy хранят service ID/version/lease, не instance; legacy dependents reload вместе или отказ. Убирать event subscriptions к static host events и регистрации service callbacks, отменять timers, jobs, async enumerators и cancellation registrations. `AssemblyLoadContext.Unload()` лишь инициирует cooperative unload. WeakReference на ALC/instance проверять вне критического тика, диагностический GC только по команде/в тесте; активные unmanaged dependencies и thread stacks могут требовать дополнительной проверки. CoreCLR сам по себе не перезагружается на каждый плагин. Если пользовательский callback завис на owner-thread, даже queued unload не может его прервать; необходима операторская процедура восстановления процесса.

#### 7.1.4. Rust backend: горячие native plugins без нестабильного Rust ABI

Отдельные классы: linked `GameModule` (EXISTS) остаётся быстрым trusted extension, compile-time код не меняется при reload; его логическую регистрацию можно сделать scoped в будущем. Dynamic native plugin (DESIGN) — обычный Cargo `cdylib`, Windows x64 DLL / Linux x64 SO, SDK façade, host-owned descriptor и C ABI. Не загружать EXILED Harmony или Rust trait object из внешнего dylib. Реализация native loader нужна отдельно от CoreCLR, но использует те же lifecycle/registry/epochs. На первом этапе trusted native packages и только поддерживаемые OS/arch; native loader не считается безопасной песочницей. Динамическая библиотека получает доступ ко всему процессу в принципе, поэтому только доверенный код и добровольное соблюдение контракта.

Предлагаемый ABI (конкретные имена и layouts фиксировать после P0; это не существующий ABI 2 CLR):

```c
/* Illustrative native contract, not current exports. */
int32_t slforge_native_query(uint32_t requested_abi,
                             SlForgeNativeDescriptor *out,
                             uint32_t out_capacity);
/* Descriptor: struct_size, abi_major, abi_minor, capabilities,
   opaque plugin context and C function pointers for prepare/activate/stop/destroy,
   bounded byte-buffer input/output. Host API table similarly negotiated. */
```

Детали обязательны до первой реальной DLL: `#[repr(C)]` только для ABI structs, `extern "C"` calling convention, integer widths, explicit lengths/nullability, size/version negotiation, alignment и layout fixtures C/Rust для обеих платформ. Только opaque context принадлежит соответствующей библиотеке; host никогда не освобождает plugin allocator память через другой allocator. Caller-owned buffers или парные alloc/free строго с владельцем; данные копируются в host-owned память до освобождения lease. Не передавать Rust references, futures, vtables, `Result`, `Vec`, panic payload и async closures между бинарниками. Service calls использовать existing contract binary codec; payload schema version отдельно от loader ABI. Зафиксировать Rust toolchain/SDK crate compatibility для исходников, но не считать совпадение toolchain гарантией Rust ABI. Перехватывать Rust unwind внутри export boundary где возможно (`catch_unwind` + status); panic=abort, access violation, UB, deadlock и foreign unwinding не спасаются этой схемой. Нельзя обещать безопасное исполнение произвольной библиотеки.

Native package: отдельный `kind=native` (предлагаемое additive manifest поле; отсутствие = legacy managed), platform/arch, entryLibrary file name, plugin version, required native ABI range, SDK contract revision/capabilities, service dependencies, digest. Пакет неизменяемый, уникальный путь по content hash и generation; не обновлять загруженную DLL на месте. До загрузки проверить metadata файла, hash, зависимости и scope; descriptor query после загрузки не доказывает отсутствие побочных эффектов OS initializer. Использовать OS loader локально с проверенной политикой поиска библиотек, без произвольного URL и небезопасного поиска по cwd/PATH. Не разрешать пользовательскому вводу клиентской сети выбирать библиотеку. Сервисные и event function pointers хранятся только в runtime-owned record с обязательным library lease на вызов; копировать их в долгоживущий объект без lease нельзя. Не выгружать library пока существует pointer/opaque context/worker, связанный с её кодом.

Hot reload native — сначала load candidate из нового пути, negotiate ABI, stage, затем общий commit swap. Старый generation теряет право участвовать в игре, worker завершает/кооперативно отменяет выполнение, `stop`/`destroy` освобождают ресурсы только при отсутствии in-flight использования. Никаких принудительных остановок потоков, перепрыгивания со стека или вызовов `FreeLibrary`/`dlclose` на работающем коде. Учитывать TLS destructors, callbacks из внешних библиотек, signal handlers, native thread-local данные, глобальные allocator state, function pointers в других плагинах и OS loader refcounts.

**Рекомендуемая политика первого релиза:** hot activation/deactivation/replacement поддерживаемых Rust-плагинов, но retired DLL/SO по умолчанию остаётся pinned до выхода процесса. Это логическая выгрузка, не освобождение машинного кода. Ограничить количество/объём pinned generations, предупредить оператора заранее, при превышении отказать в следующем reload с `RestartRequired`; не накапливать библиотеки бесконечно. Начальные лимиты согласовать после измерения на реальных пакетах (не фиксировать как доказанную безопасную величину). Опциональный физический unload рассматривать только после qualification: все leases/context/threads/registrations уничтожены, documented native dependency/TLS restrictions выполнены, repeated load/unload tests на Windows и Linux; даже тогда OS может оставить mapping. Не гарантировать выгрузку произвольного cdylib. Это позволяет получить удобный горячий Rust workflow до решения самого рискованного этапа.

#### 7.1.5. Ресурсы, мир и состояние при reload/unload

У каждого API-ресурса identity `(plugin slot, generation, resource id, scope)`; scope process/round/connection/role/item, в зависимости от контракта. Registry хранит host-owned данные и cleanup policy, не сам игровой мир. `PluginLifetime` — предлагаемая общая композиция существующих epoch/event groups/resource gates, не отдельный competing scheduler. На retirement ресурсы очищаются idempotently; оператор может выбрать только разрешённую политику handoff, не вручную перепривязывать указатели. Cleanup должен учитывать, что карта/игрок уже могли исчезнуть.

| Ресурс | Disable/unload | Reload с совместимым handoff |
|---|---|---|
| Events/rules/commands/services | Stop admission; remove tokens/group; unregister provider; invalidate leases; typed vanilla fallback | Atomic swap registration view; no duplicate callback, deterministic order; consumers get new epoch-aware proxy |
| Timers, async tasks, commands, results | Cancel scoped jobs; reject new work; queued noncommitted requests complete Cancelled/PluginRetired; discard stale completions | Новый generation создаёт свои jobs; старые результаты не переносятся автоматически |
| ClientWorld, Fake SyncVar/RPC | Destroy owned visual entities to actual recipients; remove overlays and restore latest authoritative value (not cached old vanilla value); late join no retired objects | Transfer only stable compatible typed descriptors under owner transaction, otherwise clean+recreate; update recipient masks/identity |
| SSS / DisplayKit / UI | Remove supported settings/elements, subscriptions and per-client mappings via native protocol; unsupported cleanup delays reload or denies it | Stable scoped IDs only if schema compatible; no stale input callbacks |
| Custom roles / items / objects | Do not blindly delete real players/items. Explicit migrate-to-vanilla, destroy plugin-owned temporary object, finish active mechanic or defer to safe round boundary | Stable registration IDs + versioned state migration; validate inventory/role/round invariants before activation |
| Modifications of ordinary health/position/gameplay | Already committed changes are history, not automatically reverted | State remains; new generation reads snapshot; explicit authoritative commands if owner requests change |
| Config/data/logs | Durable per-plugin storage remains; close host-tracked handles; no automatic deletion | Versioned state/config, backup, bounded migration; stage config changes where possible; no persistent raw game pointer |

For state handoff: distinguish session/round ephemeral DTO from persistent user config; include schema ID/version, max size, epoch and compatibility predicate, handle serialization only as stable logical identifiers with re-resolution. Capture must be quick; heavy migration off-thread on owned bytes, then validate again at commit; if world changed reject or recompute rather than freezing entire server. Optional `CaptureState`/`RestoreState` does not serialize arbitrary plugin heap. Plugins that cannot safely stop mid-action advertise `RoundBoundaryOnly` / `RestartRequired`; operator sees reason, never silently reloads entire server.

#### 7.1.6. Dependency graph, installation and live developer workflow

Shared coordinator owns one DAG across Rust and C# plugin IDs and service contracts. Extend existing dependencies to version ranges + explicit service dependencies, reject cycles, missing/duplicate providers and incompatible contract identity before activation. Consumer→provider references use epoch-aware host proxies; same-language direct instance references only legacy mode with conservative dependency lock. Default: current behavior deny provider unload/reload while dependent active, unless compatible stable proxy swap was qualified; `--cascade` explicit. For cascade compute closure, stage every package and validate versions, reverse-topo stop admission/deactivate, topo activate, publish one coherent registry view. If any stage fails before commit discard all candidates; after retirement restore compatible previous packages with fresh epochs or mark affected closure Disabled. Unrelated plugins remain unaffected. No partial publish or automatic internet downloads. Do not retain obsolete provider pointers through callbacks/futures. Cross-language example: C# Weather UI uses a Rust terrain/forecast service, reload Rust implementation with same versioned contract and proxy while C# consumer stays active only after tested lease-safe swap; otherwise cascade or deny.

Proposed package workflow (existing global/port installation preserved): build outside server package root, copy complete package to staging, validate, publish immutable version with ready marker, issue operator command. Staging and cache paths configured under existing SLForge directory and separated from plugin data/config; preserve global/port precedence and reject ambiguous duplicate IDs. No duplicate Cargo targets. A file watcher optional, off by default, watches ready-marker/manifest digest rather than DLL write, debounce/coalesce, validates entire package, queues request; never reloads from watcher thread. If package copy interrupted or locked, keep currently running version. Operator sees active vs staged version and last error.

| Console command | Status | Expected behavior |
|---|---|---|
| `slforge list`, `slforge info <id>`, `slforge status`, `slforge costs` | EXISTS | Detailed list/info/status text queries (managed HostCommandText, ABI 16; текущий managed ABI — 22) and cost attribution |
| `slforge load <directory>` / `enable <directory>`, `slforge reload <id>`, `slforge unload <id>` / `disable <id>`, `slforge drain` | EXISTS for C# | Keep syntax; enable/disable are load/unload aliases without persistence; transactional backend for new contracts, native support after its loader qualification |
| `slforge prepare <directory>` / `slforge activate <request-id>` | DESIGN | Validate candidate without changing live registry; explicit activation after prepare |
| `slforge reload <id> --cascade` | DESIGN | Explicit validated dependent closure transaction |
| `slforge rollback <id>` | DESIGN | Retained previous immutable package; new epoch, never resurrect retired handles |
| `slforge status <id>` / `slforge requests` | DESIGN | Per-plugin operation/state, active/retired generation, pending tasks, resource counts, reason for refusal |

End-to-end C# iteration: edit/build plugin, publish completed staged version, reload by ID while two players remain connected; observe new event logic without replaying past events. Rust iteration: build `cdylib` from supported SDK, stage new digest, same command; old code pinned if necessary. Neither changes server executable or main branch. Optional dev CLI (`dotnet` template / Cargo example) can automate package staging and request submission using authenticated local operator interface later; not remote execution or unrestricted upload. Manual operator approval for production activation. No requirement for the plugin author to restart a round just to test a supported plugin.

#### 7.1.7. Fault policy and concrete qualification matrix

| Case | Required observable invariant |
|---|---|
| Cold managed/native backend disabled | No plugin runtime startup/callback work; native-only operation not dependent on CLR after separation |
| Live install C# then Rust in same round | Existing connections, entity IDs, round epoch and independent plugin state unchanged; each new event receives exactly one callback |
| Active N → N+1, supported compatible plugin | Candidate hidden until commit, no double handler; old generation cannot issue command afterward; new effect observed |
| Broken package, wrong ABI/arch, missing dep, duplicate ID, cycles | Refused before live change; old generation still active; precise failure |
| Prepare/activate/disable throws or returns error | Host remains alive for cooperative faults; staged resources removed; documented old-active/new-active/Disabled outcome, no half-active registry |
| Two simultaneous requests / reload within callback | Conflict or queued; no dispatch reentry, no lock order deadlock |
| Old job completes after retirement; queued command stale | Completion returned exactly once, no mutation and no leaked waiter; next generation can work |
| Reload during join/disconnect/scene restart | Validate map/connection/role incarnation; safe-point ordering; no stale resources delivered to new player |
| Custom item in inventory or active custom role | Approved handoff/conversion or refusal; no lost unrelated items, broken role or orphaned authoritative state |
| Two-client visual overlay and custom UI | Old overlay removed or transferred; vanilla latest value restored, late join/reconnect correct; stock client QA |
| C# ALC retained by managed reference / unmanaged dependency | Report RetiredPinned/Referenced; no live callbacks from retired scope; do not claim reclaimed |
| Native worker executing, outstanding lease or pinned limit | No physical unload; bounded memory policy/refusal and actionable status; no dangling pointer |
| Cross-language service dependency | C#→Rust and Rust→C# calls, provider hot swap/cascade/refusal, same contract and no stale provider handles |
| Repeated reload and soak | Proposed 100 managed reloads + 100 native logical replacements in isolated test with appropriately configured retention/rotation (if cap reached, refusal expected); measure RSS, ALC/loaded libraries, scoped resources, queue depth, p95/p99 tick, connections, round epoch. Do not demand physical unload in pinned mode |
| Deliberately non-cooperative plugin | Test only in disposable subprocess; demonstrate diagnostic limitations, no promises of in-process forcible recovery. Separate process restart recovery runbook |

First small gate before large API event expansion: live C# load/unload with actual host fixture + invalid update leaves working generation under new lifecycle; one statically linked Rust module uses same scoped registry. Next dynamic Rust sample cdylib supports one query/event/service and logical replacement (no full native SDK claim), mixed C#/Rust test verifies ordering and cross-language service routing. Use existing `run-inprocess.ps1`, `run-unified.ps1`, `tools/smoke/slforge-server-smoke.ps1` where applicable; extend rather than duplicate. Real Windows/Linux host, no missing fixtures as PASS. Client test only by owner. Performance budget §8.1; measure staging separately from commit, no waiting for I/O/worker/GC under owner borrow; if activation has unbounded user code, explicitly report possible tick stall. Full runtime hot-reload claim only for qualified contracts, language/backend/platform and selected resource classes. Not a claim that arbitrary untrusted plugins can be safely hot-swapped.

### 7.2. Async and parallelism

Use existing owner-thread, `sl-dependencies` graph and worker architecture; no direct multithread mutation of Session/World, no `unsafe Send` to expose them. C# .NET ThreadPool/tasks are available but API itself must authorize access. Keep game read/write context restricted, current `Runtime::command_with_game_api` creates/clears context around command; don't promise general game access during virtual event. DESIGN `ReadSnapshot` at safe point (tick ID, map/player incarnation, needed fields only), `Jobs.Run` with bounded plugin/global concurrency, cancellation token, snapshot, result object. `Dispatcher.PostAsync` uses a bounded thread-safe ingress (DESIGN), then existing owner-affine `CommandQueue`; worker never holds `Rc<ResourceGate>` or `&mut CommandQueue`. Owner drains at specified safe phase before replication/after existing prepare/commit boundary, never within an active mutable borrow. `BackgroundResults` also remains owner-affine; bridge owns copied bytes and validates epoch/size before admission and again before commit. Extend existing `drain_for_commit` (currently drains all) with bounded per-tick batch policy; keep deterministic ordering, cancellation and explicit completion. Commands may carry expected revision or compare-and-set conditions; validate again on execution, reject stale; no resurrection of retired handle. Return typed result; continuation runs outside critical owner callback. Do not block owner with `.Result`, `.Wait()`, `GetAwaiter().GetResult()` on command that needs owner. Cancellable before/rule hooks sync; only after notifications can be async, with immutable payload, bounded per-plugin/event queue and documented coalescing for samples. No dropped authoritative mutation silently: queue full returns error; notifications can coalesce/drop with metric. Separate priority lanes for essential cleanup and normal commands; scope cleanup not starved by saturated plugin queue.

Proposed API sketch (not existing):

```csharp
public sealed class ExamplePlugin : Plugin
{
    public override void OnEnabled()
    {
        Context.Events.Subscribe<BeforePickupTransfer>(e =>
        {
            if (e.Actor.Team == Team.Spectator) e.Cancel("invalid-role");
        });
        Context.Events.SubscribeAsync<RoundStarted>(async (e, ct) =>
        {
            var plan = await Context.Jobs.Run(e.MapSnapshot, ComputePlan, ct);
            await Context.Dispatcher.PostAsync(new ApplySpawnPlan(plan, e.MapEpoch), ct);
        });
    }
    public override void OnDisabled() { }
}
```

Rust has the same semantic contract, with an SDK façade over typed owned DTOs. Proposed Rust syntax (not existing API):

```rust
// Managed or native plugin scheduler owns the task lease, not the live world.
ctx.jobs().submit(snapshot, |input, cancel| {
    let plan = compute_plan(input, cancel)?;
    Ok(ApplySpawnPlan::new(plan))
})?;
// The result is a proposal, validated by the owner at Commit.
```

A native dynamic job must keep the corresponding library lease until its code and destructor have returned; retiring the epoch revokes its right to commit results, not its memory lifetime. Host-managed cancellation token is cooperative for both languages. Reserve outstanding work at admission (task count, input/output bytes, per-plugin/global concurrency); `BackgroundResults::plan` currently validates owned input and budget and allocates an ID but does not track actual outstanding workers, so add the ledger and release reservation exactly once on success/error/cancel. Distinguish accepted request, queued, running, completed, rejected, applied and stale. Record request IDs in host-owned completion table; resolve C# Tasks / Rust futures outside owner callback with no plugin continuation inline. Old generation cancellation and late worker completion race: one terminal outcome, never apply both. Cleanup remains possible with saturated normal queue. Background `budget_ns` is declared scheduling/accounting policy, not a way to interrupt arbitrary code. Use existing Rust worker pool for approved native workload; integrate .NET scheduling under global quotas instead of creating unconstrained parallel pools. For linked modules, use the same public contracts and retirement checks even when no FFI call is necessary. For in-process native calls, preserve leases during all cross-language service invocations and destruction of callbacks.

Here async work never accesses live `Player`/`World`; actual names/signatures to be generated after contract. Slow computation, cancelled task, fault, stale world/role, unload during work, worker queue saturation, out-of-order results, restart, server shutdown: all need focused regression. Repeat with no plugins to confirm baseline deterministic scheduling. Measure plugin CPU including worker usage separately from owner callbacks; avoid CLR ThreadPool starvation or oversubscription with existing Rust pool. Per-plugin budgets are policy and telemetry, not hard isolation. Long running in-process untrusted code cannot be forcibly interrupted safely; out-of-process sandbox would be a separate project, not current plan.

### 7.3. Developer experience: minimum viable production SDK

- Both languages first-class: C# `dotnet` template plus Rust Cargo example/SDK crate and dynamic `cdylib` package template after native loader qualification. Same generated semantic contract/docs and cross-language golden fixture; no duplication of gameplay APIs. For Rust use owned DTOs, typed handles and explicit `Result`/status; ordinary authors do not write unsafe FFI, raw callbacks or depend on private `Session` internals. Versioned SDK crate/package and native ABI compatibility independent of game release. Provide mixed C#/Rust service example using the same stable contract ID. Publish packages only with owner/licensing approval. Document logical retirement vs physical library unload and why linked module code cannot be hot replaced.
- C# package/assembly references versioned to SDK ABI; template project `dotnet new slforge-plugin` proposed, sample hello/event/custom item/async/network, XML docs/IntelliSense, generated changelog and compatibility matrix. Existing `slforge/examples/UnifiedPlugin`, `Weather.*` as real fixture reference. No need for game DLL refs for native SLForge plugin. Provide docs for event phases/cancellation and real code signatures generated from same schema. NuGet distribution only after license/release decision.
- Manifest current `id/entryAssembly/entryType/apiVersion/dependencies/sharedAssemblies`; extend optional compatible version ranges, plugin version, declared capabilities (feature policy, not sandbox), required game build/protocol profile. Failure clear before enable. Existing global/port installation and dependency resolution retained. No automatic updates from internet by default.
- Config: preserve `LoadOrCreateConfig<T>` JSON existing; typed defaults/validation, explicit reload/migration and backup, optional YAML adapter if demanded by actual ports. Per-plugin scoped logs, data path, versioned schema, no shared global mutable config. Plugin-level translation resources and configurable messages. Logging structured `{plugin_id,generation,operation,tick}`, bounded length/rate, no secrets.
- Commands: typed args/completion, player/server sender, local permission check, scope registration and cleanup, help and conflict error. Permission service separate from Northwood global rights. SSS: scoped setting identity, stable mapping per session, client-ready validation, no hidden tracking. Timers: simulation time vs wall-clock explicit, scoped cancellation, repeat missed-tick policy, no busy loop.
- Debug/test: lightweight in-memory test doubles for public interfaces and fake clock; separate real managed host fixture; headless Rust fixture for canonical state and replay; original client only owner. `slforge list` extended proposed status/gen/deps/last errors; `slforge stats` per-plugin event/command/job/queue/ALC cost; reload request/result log, no silent failures. No native debugging prerequisite for ordinary developer.

### 7.4. LocalAdmin integration: external supervision stays external, management moves in-process

SLRusted already speaks the official LocalAdmin wire contract: it accepts the `-batchmode -nographics -txbuffer/-rxbuffer -port -console -id` launch line, connects out to the manager's loopback TCP listener, sends colour-segmented log lines, answers the 5 s heartbeat, and reports round-restart/idle/exit-action control codes (16–23). The official LocalAdmin V2 can therefore supervise `slrusted` exactly like the game executable, including its restart limits and heartbeat hang detection. That policy deliberately stays in the external process: a server cannot restart itself.

What moves in-process is the management surface LocalAdmin's own `Commands/` + `PluginsManager/` provide around the process — operator commands, plugin-package bookkeeping, logging and configuration — because in SLRusted the "child" and the plugin host are the same binary:

- **Implemented (plugin commands vertical):** built-in command misses on the Remote Admin, server-console and client-console surfaces dispatch `PluginCommandAttempt` on the existing Rust EventBus (owner thread, synchronous). The managed host claims names registered per plugin instance/generation through `Context.Commands` / `Plugin.Commands` (aliases, disposal and unload cleanup included), with sender kind, connection ID and player incarnation for safe deferred resolution. Responses return through each surface's normal reply path; built-ins always win; handler exceptions are claimed with a failure response. Coverage: `sl-game` dispatch test, managed SDK registry tests, and the C# round-trip fixture invoking a handler end to end.
- **Permissions (implemented):** `Commands.Register(name, handler, permission)` takes a built-in Remote Admin permission name (ASCII-case-insensitive). Dispatch is two-phase: a permission query that never runs the handler, then a host-side bit check against the sender's effective mask (Console = all bits, player = group permissions with ExecuteAs masking, Query = handshake mask); unknown names and missing bits deny fail-closed. Commands without a permission are callable from every surface including the client console — set one for admin commands. Plugin commands are not yet listed in help/`commands` listings. **Next, in order:** (1) help/listings for plugin commands and dynamic permission registration (`register_permission` is hardened but unwired); (2) enable/disable persistence (today `enable`/`disable` are load/unload aliases without persistence) and local package metadata (`metadata.json` per scope with SHA-256 integrity, install/remove/maintenance from local files; no automatic downloads, any online install keeps the LocalAdmin-style trusted-code confirmation gate); (3) per-plugin log capture into the Rust logger and `SLForge/logs/<port>/` files, `log tail`, and ServerLogs rotation/retention; (4) stdin-EOF shutdown and a Windows console control handler. (`slforge list/info/status/costs/drain` already return data over the host ABI.)
- **Explicitly not mirrored:** LocalAdmin's TCP colour/heartbeat protocol as an internal API, its GitHub installer/updater and plaintext PAT storage, `laargs.txt`, and the line-format `config_localadmin.txt` wizard (SLRusted keeps TOML + vanilla `key: value` files with validated hot reload). An optional standalone watchdog binary in the LocalAdmin shape remains a separate, opt-in tool for hosts without systemd/docker restart policy.

## 8. Performance, compatibility and security gates

### 8.1. Hot path design and budgets

120 TPS configured means 8.333 ms nominal tick budget, not achieved steady-state throughput. Existing `CostRegistry` collects aggregate calls,total,max,rejections,dropped records (bounded keys); extend rather than add parallel profiler. Need per-phase and per-plugin bounded histograms for p50/p95/p99/max, owner wall time, queue depth/wait, overruns, worker CPU, bytes/s and RPC/EntityState count, allocations/GC, resident memory and live/retired ALC. Existing `slforge-inprocess/src/bin/ffi-bench.rs`, tick runtime/profiling/telemetry and `take_cost_snapshot()` are starting points, not proof of new API performance. Measure disabled baseline, enabled/no-plugin, no-op subscriber, real plugin, many subscribers, slow handler, high fanout and saturation; use same candidate SHA, schema, map seed, actual workload, OS/CPU settings, warmup/repeats. Separate Linux and Windows. Do not compare old performance audit numbers to new versions without controlled measurement.

Proposed acceptance budgets, to calibrate with owner after baseline (not currently measured): no subscriber/no active extension path must avoid managed call, args allocation and extra serialization; p95/p99 tick regression <= max(2% of baseline, 0.1 ms) in comparable no-op configuration; active reference fixture initially target owner plugin work <= 0.5 ms p95/tick, <= 1 ms p99/tick within total 8.33 ms nominal budget; measure overload behavior and report actual values, don't tune thresholds after seeing failed run. These are engineering starting targets, not release claims or hard timeouts. Avoid global fixed caps without measurement; choose per-event and global queue/resource caps, report policy and rejected counts. No arbitrary C# callback per contact/packet/position per frame; opt-in filters/interest masks and batched sampling. Existing managed dispatch currently loops plugin IDs even when most override nothing; add cached subscriber interest map before crossing ABI for new events and retain backwards compatibility with existing plugin overrides (detect at load, not reflection every tick). Preallocate/cached handler arrays/bitsets when subscription state changes, compact DTOs, no per-plugin reflection or JSON in hot path, avoid locks over arbitrary callbacks. No plugin can be forcibly preempted safely. Slow handlers logged/rate-limited, optional disable policy at next safe boundary; owner controls.

### 8.2. Compatibility targets (separate levels, no marketing shortcuts)

| Level | Target / gate |
|---|---|
| SLForge public SDKs | First-class C# and Rust source contracts, one semantic catalogue; C# `SLForge.SDK`, typed Rust façade, explicit independent managed-host and native-plugin ABIs, supported client features. Core priority. |
| LabAPI Source adapter | Optional convenience wrappers/names and events matching verified ordering; source rebuild without direct Unity/ReferenceHub dependencies. Cover actual selected plugins, not whole API by naming. |
| EXILED Source adapter | Map supported methods/events/custom roles/items; report unsupported API explicitly, do not implement Harmony/Unity internals by pretend types. |
| Legacy binary compatibility | net48 EXILED assemblies may contain UnityEngine/Assembly-CSharp/Mirror refs and Harmony IL. .NET 8 host alone cannot supply original game types/method bodies. No general promise; separate feasibility/licensing/project approval. |
| Native Rust module / dynamic plugin | Existing linked GameApp services; dynamic DLL/SO loader and native ABI are DESIGN (§7.1.4). Target live activation/replacement and logical retirement with pinned-library cap; physical unload separately qualified. Trusted extension only. |

Compatibility test set: choose 3–5 representative open/owner-authorized plugins (event-only, commands/config, custom item, custom role, fake visuals), record exact source/references, method and event demands. Build/port to SLForge native first, then optional adapter; each unsupported API maps to a concrete missing contract or deliberate NotSupported. Count ported and tested plugins separately; no claim 100% LabAPI/EXILED compatible. Do not ship EXILED or decompiled implementation without license review. No fake `ReferenceHub`/Unity engine emulator. Maintain native SDK stability even if adapter changes. User need not use native patches in typical supported cases; truly new mechanics may still require an intentional core feature (or client changes), not expose arbitrary unsafe memory as a shortcut.

### 8.2.1. NativePatch design (future, managed extension points — no code rewriting)

The owner-thread `PatchRegistry` (`crates/slforge-inprocess/src/resources.rs`) already
declares the contract and installs no hooks: `PatchDeclaration { id, target, kind,
epoch, reads, writes, order, activation }` with kinds Prefix/Postfix/Replacement/
Finalizer, conflict detection (a Replacement owns its target; write/read resource
conflicts reject registration), deterministic `(order, id)` activation ordering, and
epoch-scoped removal on unload/reload. NativePatch will build on it as *managed
extension points inside this core*, never as machine-code or IL rewriting:

- **Targets are stable string ids of named hook points** placed at central funnels
  (damage commit, role-change commit, fire, item-use stages, door/elevator/warhead
  interacts), reviewed per point like events. A future `SLForge.Compatibility`
  adapter maps Harmony Prefix/Postfix declarations to these ids by stable contract
  identifiers (the `EventKind` registry pattern: append-only numeric ids, both
  languages); Transpilers have no equivalent and stay explicitly unsupported.
- **Typed payloads:** Prefix receives the staged args (may mutate with the same
  per-handler capture/validate/restore rules as staged events, and may
  `SkipOriginal`); Postfix observes/mutates the result; Replacement supplies the
  whole behaviour (exclusive registration); Finalizer always runs for cleanup.
  C# handlers register through `Context.Patches` returning a generation-bound
  `IDisposable`; Rust handlers register `PatchDeclaration`s directly. Both resolve
  to the same registry rows, so ordering/conflicts are identical across languages.
- **Ownership and lifetime:** every registration carries the plugin epoch;
  unload/reload removes rows via `remove_epoch` and pending invocations check
  epoch currency before entering managed/native code (no stale-generation calls,
  mirroring subscription leases). Registration is owner-thread only.
- **Zero-cost absence:** a hook point with no registered patches (and no interested
  subscriber) is a single counter/branch check at the funnel — no allocation, no
  ABI crossing, no lock. Interest is published through the same mask machinery as
  events; the two-level mask plan (family word + per-event word, second word via a
  versioned sink export) keeps the per-dispatch check at one atomic load as the
  catalogue grows toward 256–512 kinds.
- **Compatibility boundary:** `SLForge.Compatibility` (future) may analyse
  EXILED/LabAPI assemblies off-line, map methods/events to `EventKind` ids and hook
  targets, and *report* unsupported demands; it never patches binaries at runtime
  and never pretends Unity/ReferenceHub types exist. Generated C# wrappers for Rust
  modules follow the same generated-table discipline as GameTables (Rust contracts
  are the single source; the Compatibility layer consumes the registry, it does not
  fork it).

### 8.3. Security and authority

Both managed and native plugins run trusted code in the server process; capabilities are API policy, not isolation. Preserve current auth, signature, global bans, security flags, Central Server policy and ownership validation. No event exposes signing keys/private token internals; no plugin callback can approve invalid auth, alter global ban results or enable restricted bypass. Local permissions, local reservations and custom gameplay permissions are separately allowed policy. Validate lengths, range, enum, finite floats, identifier lifetime, world epoch, ownership/recipient, packet framing. Do not accept client-generated field setters or commands not already authorized. Reject unknown schema IDs. Avoid raw packet injection in supported SDK; typed visual actions allow known client protocol only. No arbitrary client file/registry/device tracking, private data scraping or hidden persistence. Logs redact tokens/private content. Plugin packages checked path traversal/IDs and dependency identity, no arbitrary path outside install root via load command (trusted plugin code can itself do I/O; cannot promise sandbox). Production central/listing experiments need owner/Northwood authorized scope separately; current design offline, opt-in. Security tests: malformed input, stale handles, wrong thread, unready peer, duplicate/reordered command, resource cap, bad plugin ABI, generation retirement, no-op vanilla parity.

## 9. Последовательность реализации — обязательные вертикальные срезы

**Старт только после завершения Phase 2 и разрешения владельца.** Не начинать SLForge вместо текущих SCP-018/SCP-953 и клиентской приёмки. Не переносить ветки/коммиты автоматически. Вся разработка на отдельной ветке от подтверждённого актуального интеграционного SHA; имя ветки выбирает владелец. `main`, исторические ветки, теги и Central Server не трогать. Existing Cargo target, `--jobs 2`, последовательные сборки, контроль D:. Результат каждого этапа — рабочий контракт, реализация и регрессия, а не новый отдельный отчёт.

| Этап | Задачи и порядок | Изменяемые зоны (ориентир) | Условие закрытия |
|---|---|---|---|
| P0 — freeze & contract | Снять реальный HEAD/version/ABI; запустить существующие managed fixtures с реальными DLL/nethost; использовать индекс D и сверить тела выбранных 15.0 методов; выбрать один вертикальный event/command; составить семантический контракт §4.2 и классификацию выбранных patches. | Существующие docs, тестовые harness; без новых frameworks | Verified baseline, список required fixtures физически присутствует, таблица ABI/manifest/service versions, нет ложного PASS; владелец согласовал scope. |
| P1 — foundation | Подключить существующий `PluginEpochs`/resource gates к общему lifecycle обоих языков, per-plugin lifetime, интерес к событиям, безопасную managed dispatch; staged C# reload vertical slice; расширить existing generator для одного query/command/event, typed Rust façade, backward-compatibility. | `sl-plugin-api`, `slforge-inprocess/src/resources.rs`, `production.rs`, `slforge-modules`, `slrusted/slforge.rs`, SDK/host | Один Rust contract → typed Rust façade + C# generated assembly → реальные fixtures; live C# load/failed replacement/unload, общий epoch registry с linked Rust module, no-plugin fast path; invalid ABI/stale/foreign thread/handler throws/cancel tests; не новый EventBus. |
| P1N — dynamic Rust vertical slice (после P1, до широкой экспансии API) | Independent native loader, negotiated C ABI, immutable cdylib package, one event/query/service, common epoch/lifecycle and logical retirement with pinned cap; C#/Rust service proxy fixture. | `slforge-inprocess`, `slforge-modules`, `sl-plugin-api`, `slrusted/slforge.rs`, SDK; конкретное место loader после P0 (не новый runtime) | Live native load/replacement/unload without restart on Windows/Linux, ABI mismatch leaves old plugin active, stale worker/lease rejected, C# + Rust dispatch consistent, no physical unload claim. |
| P2 — everyday gameplay | Players/read snapshot, health/damage/death, role/spawn, inventory/pickup/drop/use, effects; commands & subscriptions; correct lifecycle cleanup and authoritative networking. | `Session`, `inventory.rs`, `pickups.rs`, `effects.rs`, `session/admin.rs`, owner command paths | Pair semantics, each mutation consumed, cancel leaves consistent state; normal/forced paths; existing SDK compatibility; original-client selected workflows. |
| P3 — extended coverage | Firearms, door/locker/elevator, round/waves, map/facility, SCP roles/items, 953/ChaosCar, SSS/UI; exact 15.0 mapping per family, not mechanical generation of all historical hooks. | Owning modules per §4.3; registry/schema and C# DTOs | All high-priority items covered by verified hook/command/rule, unsupported items explicit; no duplicate event in common downstream code; current client and golden replay for changed behavior. |
| P4 — rules & lifecycle hardening | Register policy/provider through existing `PatchRegistry` concept only at explicit typed call sites; hot lifecycle hardening for C# and Rust, dependency closure swap, optional state migration, custom resource cleanup; first custom item/role after base contracts. | `resources.rs`, `PluginManager.cs`, SDK + subsystem owners | Two rule composition cases, exclusive conflict/fallback, invalid provider; repeated reload while round runs, dependency/error path, old epoch rejected. No IL/native code patch. |
| P5 — addressed network | One scalar override + known prefab + targeted RPC; overlay cache/lifecycle; then more supported UI/audio/appearance | `sl-net/world.rs`, `sl-proto`, `mirror-proto`, `distribution.rs`, `admin_toys.rs`, SDK | §6.3 two-client + reconnect/late join/round/unload/no leak; original client mandatory. No arbitrary texture/mesh promise. |
| P6 — async plugin execution | Wire existing snapshots/CommandQueue/BackgroundResults/TaskSink; bounded ingress and task tracking; one real managed and one native background fixture with library lease; integrate existing scheduler and cost metrics | `resources.rs`, `slrusted/tick_runtime.rs`, `sl-dependencies`, `sl-worker-pool`, SDK/host | Snapshot jobs in both languages, stale result, exactly-once completion, full queue, cancellation and unload while in flight; measured p95/p99, no owner-thread write from workers, no unload of executing native code. |
| P7 — developer SDK & migration | Template, docs/XML, sample real plugins, command/config/storage, permissions, testing helpers; selected LabAPI/EXILED adapters if requested | SDK, generator, examples, fixture tests, packaging | Representative real C# and Rust source plugins and mixed service fixture build and run with stated supported surface; precise porting guide; no blanket binary compatibility claim. |
| P8 — release qualification | Full strict workspace, managed fixture release gate, Windows/Linux packaging same SHA, original-client scenarios, profiling; only owner-authorized push/tag/release | Existing release and QA infrastructure | Tests actual and version-matched, no unresolved required fixture, performance targets accepted or documented owner exception, artifact SHA/build SHA consistent. |

P1N is a small explicit gate, not a demand to implement every native plugin feature before P2. Full dynamic/native hardening continues in P4/P6; if the owner elects to defer P1N, do not design contracts as C#-only in the meantime. P4/P5/P6 foundations may be prototyped in isolated vertical slices immediately after P1 if necessary, but don't open full parallel feature tracks before P2 contracts and shared identity/lifecycle are stable. The owner chooses priority. Recommended first three proof slices after baseline: (A) generated query + `BeforeRoleChange` or `BeforePickupTransfer` with cancel and validated mutation, (B) visual primitive + scoped override two clients, (C) one snapshot job with epoch-safe command. Each is small enough to validate end-to-end before expanding. These are engineering proposals, not evidence that work has begun.

### 9.1. Existing resource subsystem: do not recreate it

`crates/slforge-inprocess/src/resources.rs` contains 1,460 lines in this snapshot, including tests. **This is a particularly important part of the existing base.** The current Game API already imports `AccessDeclaration`, `AccessPermit`, `DispatchPhase`, `ResourceGate`, `ResourceId`; `command_graph_accesses()` maps them into `sl-dependencies` graph groups. The rest of the declarative primitives are present, but not a connected general managed worker/rule runtime (text search outside module found production use of resource gate, not CommandQueue/BackgroundResults/PatchRegistry integration).

| Existing symbol | Current code contract | Extension needed |
|---|---|---|
| `ResourceGate`, `AccessDeclaration`, `DispatchPhase` | Owner-only phase, `Rc` !Send/!Sync, reads/writes, nested read permit, reject conflicts, cannot change phase with active permits. Phases Prepare, Decision, Dispatch, Commit, OwnerCommand, BackgroundComplete. | Reuse existing gate for newly authorized contexts, explicit access declaration per command, no bypass for event. |
| `PlayerSnapshot`, `GameSnapshot` | Owned copy of connection/net/player ID, health, world_epoch; validate and sort. | Extend with handle/role epochs, tick and requested data fields. No live references. |
| `PluginEpoch`, `PluginEpochs` | Nonzero slot/generation, monotonically issued slots, register/unregister/reload, in-flight accounting, reject stale; no reuse. | Wire to both managed and native backends and callbacks; stage/commit lifecycle, admission gate, new epochs on restore, ensure no stale completion. |
| `ResourceCommand`, `CommandQueue`, `CommandLimits`, `CommandDrain` | Existing typed `SetPlayerHealth`, `EmitServiceEvent`; validate input, current epoch, sequence, bounded owner queue, discard retired epoch, drain Commit only. Defaults 256 pending, 1 MiB max payload, 4 MiB queue. | Extend enum and executor; bounded thread-safe ingress into owner queue (current queue isn't public C# MPSC runtime), actual world/handle validation at commit, per-tick budget and deterministic result. |
| `PatchDeclaration`, `PatchRegistry`, `PatchKind`, `ActivationBoundary` | Existing declarative Prefix/Postfix/Replacement/Finalizer, read/write sets, deterministic order/id, conflict/epoch/activation checks; no code hook installed, no machine code patch. | Use for declared extension points/rules only; map stable target IDs to typed implementations; choose composition and phase, adapt conflict policy deliberately. No second registry and no arbitrary memory patching. |
| `BackgroundTask`, `BackgroundResult`, `BackgroundTaskSink`, `BackgroundResults`, `BackgroundLimits` | Owned input/output, epoch/priority/budget, bounded owner result staging, stale reject, drain Commit only. Default 64 completed pending, 1 MiB payload, 4 MiB queue, 60s budget field. Sink trait no actual workers created. | Wire to existing common runtime/managed tasks; in-flight task IDs, outstanding quotas, completion exactly once, cancellation and bounded safe transport. Defaults are declarations, not enforcement of a running plugin time limit. |
| `CostRegistry`, `CostSnapshot` | Existing bounded cost counters and optional ABI export `SetCallCostSink`. | Extend metrics/telemetry; don't duplicate timing hooks. |

The `CommandQueue` staging and `BackgroundResults` are intentionally owner-side; use a small bounded producer bridge, not an unsafe cross-thread reference. Existing `PluginEpochs` slot/generation differs from player/entity generation and world epoch; all three validated independently. Do not equate `PatchKind::Replacement` with replacing compiled machine code: the registry is only a declaration, and the proposed rule provider is a known Rust call-site contract. Existing structural unit tests in resources.rs must be preserved; new integration tests prove actual managed use, not merely constructing a queue. P1/P4/P6 explicitly extend these exact structures before considering new types. Default queue limits are current source constants, subject to measured workload and separate policy; no claim that these queues are currently connected to C#.

### 9.2. Agent handoff and Definition of Done

One assigned subsystem per isolated worktree; shared API/ABI owner approves contract first. Keep generated source deterministic and one commit per focused change. First inspect actual branch SHA (`git rev-parse HEAD`, `git status --short`), read canonical AGENTS/STATUS/PLAN/this file without changing working branch. Do not apply a known patch twice or merge unrelated experimental work. Stage exact intended files; no generated private data. Before implementing a hook, reproduce issue/expected behavior; add regression that fails before change. Test affected paths first; full workspace at integration milestone, not after every one-line change. Maintain implementation evidence in STATUS and the corresponding section/registry status here; raw logs/traces outside repo. Never create a dozen report files. A row is Done only if it has native anchor (or explicit extended semantics), Rust commit symbol, actual generated SDK signature, test case/command/result on SHA, relevant native/client evidence and known limitations. Source-only, compiled, server test, native replay, original-client accepted are separate states. Document which changed field is consumed and exact cancel side effects. If source/version/evidence missing, stop that contract and report blocker; don't simulate missing expected results.

Review checklist before integration: ABI layout/size/version, typed error path, stage/commit cardinality, old API compatibility, disabled behavior, lifecycle (round/reconnect/unload/epoch), no shared mutable live state, bounded memory/queue, owner-thread reentry, security/auth, version-specific schema, no public assets, relevant tests. No broad refactors, no resetting repo, no main/tag/push without owner approval. Targeted Clippy/fmt plus locked tests; real fixture scripts require actual paths and working .NET 8 SDK. Client operated by owner only; never start game automatically. Monitor D: and avoid duplicate targets.

## 10. Existing installation and verification (maintained operational reference)

### 10.1. ABI, host and package versions — correction to the old document

Source verification: `crates/slforge-inprocess/src/lib.rs` defines `MANAGED_ABI_VERSION: i32 = 22` (damage snapshots, consumed item metadata and generation-checked `custom_item_unregister_type`); `SLForge.InProcess/EntryPoint.cs` returns `AbiVersion() => 22`; the host rejects mismatch before dispatch setup. The generated table fingerprint is `fnv1a64:7e64d02e966f7de4`. **Host ABI is 22. Manifest `apiVersion` is 1** (`PluginManager.Load` verifies `manifest.ApiVersion != 1`). Service contracts independently carry `version` (`slforge-modules::Contract`). Existing legacy managed ABI fixture is intentionally rejected. The production Host is integrated in `slrusted::slforge::Runtime::start`; `slforge-inprocess/src/lib.rs::Runtime` includes an experimental probe/benchmark, not a second production runtime.

ABI automation (EXISTS): Rust `abi_records.rs`/`abi_tables.rs` are the single source. `cargo run -p slforge-modules --bin slforge-export -- --game-tables` regenerates `slforge/SLForge.SDK/GameTables.g.cs` (19 records, 3 tables / 97 functions: 7 player, 75 gameplay, 15 world) and `crates/slforge-inprocess/src/abi_fingerprint.rs`. The generator expands the records into real `repr(C)` structs itself, so emitted C# checks (`VerifyGeneratedLayout`, run from `VerifyLayout` at negotiation) use compiler-measured sizes, alignments and per-field offsets — no hand-written layout values for generated records. The deterministic manifest (arch, pointer size, convention, record/table layouts with field types+offsets and function signatures in order) and its FNV-1a fingerprint are emitted to both sides; the host compares fingerprints at startup and only warns (append-only growth must not be blocked by hash alone); the runtime contract check above complements version and size gates. `--game-tables-check` fails on stale/hand-edited generated files (also enforced by the `managed_game_tables_match_host` test, CI step and `run-inprocess.ps1`). Extension setters accept larger append-only tables (known prefix copied) and reject smaller or non-pointer-multiple sizes; base ABI 2 requires exact size. Calling conventions: generated tables are `extern "C"` / `unmanaged[Cdecl]`; managed exports are `CallConvCdecl`; loader `Managed*` aliases stay `extern "system"` because netcorehost requires `Abi::System` — identical to Cdecl on the supported x86-64 targets (Windows x86-64 compile-gated; Linux x64 layouts are identical by construction — fixed-width types only — but no Linux runtime verification has been run). Remaining manual contracts: base `GameApi`/`PlayerInfoNative` (pinned by size/offset checks in `Game.cs`), the `Native*` event callback structs (hand-mirrored, pinned by Rust tests and the EntryPoint static constructor), and extension version literals (1). Not in the fingerprint: base `GameApi` layout and version constants — the base slot order is also pinned by Rust compile-time assertions and managed offset checks.

Native exports in current production host: `AbiVersion`, `StartHost`, `StopHost`, `HostCommand`, `SetServiceDispatch`, `SetGameApi` (version+exact size), `SetPlayerApiV1`/`SetGameplayApiV1`/`SetWorldApiV1` (version + size ≥ known table, pointer-multiple; append-only prefix accepted), `HostAbiContract` (required), `HostAbiFingerprint` (diagnostic), `HostConnectionOpening`, `HostConnection`, `HostPlayer`, `HostRoleChanged`, `HostBeforeRoleChange`, `HostPlayerDied`, `HostPlayerHealed`, `HostEffectStateChanged`, `HostBeforeCustomEffectApplied`, `HostCustomEffectApplied`, `HostCustomEffectRemoved`, `HostCustomEffectTicked`, `HostPluginCommand`, `HostHasPendingWork`, `HostDamage`, `ManagedServiceCall`, optional `SetCallCostSink`, `SetEventInterestSink`. Event payloads C layout, pointers valid only for call. Rust service ABI via `ServiceCallFn`/`ServiceDrainFn` byte buffers with response caching; managed module calls in reverse via `ManagedServiceCall`. `GameApi` table currently has ctx and six function pointers: player_info/get_health/set_health, object_exists, player_handle, object_handle. Never retain borrowed FFI pointers. `GameApiContext::set/clear` around `Runtime::command_with_game_api` is actual current source context; general managed event access is not available in event dispatch, including `BeforeDamage`. `SetHealth` currently uses `Session::set_health` in `session/admin.rs`, clamps to max health and syncs; it is not equivalent to damage/kill pipeline. Preserve existing behavior; design separate explicit operations and event semantics.

### 10.2. Current installation (EXISTS)

The server creates layout even when disabled (`crates/sl-config/src/slforge.rs::Installation::prepare`):

```text
<AppData>/SLForge/
  slforge.toml
  plugins/{global,<port>}/
  modules/{global,<port>}/
  dependencies/{global,<port>}/
  configs/{global,<port>}/
  data/{global,<port>}/
  logs/<port>/
```

Optional host disabled by default; enabling/change host settings requires restart. Native `nethost.dll` on Windows / `libnethost.so` on Linux, matching .NET 10 runtime. `host` points to `SLForge.InProcess.dll`, adjacent runtimeconfig and managed dependencies required. In `SLForge/slforge.toml`, relative paths are relative to SLForge folder; legacy explicit `[slforge]` fields in `slrusted.toml` take precedence and keep existing path semantics. Example app-local config (paths illustrative; operator must install actual files):

```toml
enabled = true
host = "runtime/SLForge.InProcess.dll"
nethost = "runtime/nethost.dll"
```

Default scans plugins/global and plugins/<port>; optional `plugins` override replaces both roots. Modules directories reserve future native module locations; linked Rust modules register through GameApp; managed modules use same plugin manifest. Arbitrary native DLL/SO loader not implemented in the inspected snapshot; §7.1.4 defines its proposed ABI and runtime package flow. Direct child directory per managed plugin, DLL plus plugin.json. Global scope wins duplicate IDs, declared dependencies determine ordering; port dependency probing own then global. Shared contract assemblies loaded default context, identical identity/bytes, no independent unload. Example (placeholder name, not a provided actual plugin):

```json
{
  "id": "example.my-plugin",
  "entryAssembly": "Example.dll",
  "entryType": "Example.MainPlugin",
  "apiVersion": 1,
  "dependencies": [],
  "sharedAssemblies": []
}
```

Plugin derives `SLForge.SDK.Plugin.Plugin`, `Plugin<TConfig>` (typed settings.jsonc loaded before `OnPluginEnabled`, `SaveConfig()`), or `SLForgeModule`; lifecycle `OnEnabled/OnDisabled`. Scope exposes `ConfigurationDirectory`, `DataDirectory`, `LoadOrCreateConfig<T>(defaults)` stores settings.jsonc first use. Current console: `slforge list`, `slforge load <directory>`, `slforge reload <id>`, `slforge unload <id>`, `slforge costs`, plus internal `slforge drain` (also auto-drained from the main loop); name and subcommand are ASCII-case-insensitive. Load accepts a direct child folder name, not arbitrary path. All lifecycle operations on owner thread, rejected during callback; managed exception logged, no safe forced abort. Existing GameApp native/managed services use typed contract proxies, `IServiceAccess`; examples Weather and Counter. No automatic external DLL downloads.

### Проверка публичного SDK

Один рабочий каталог, существующий target, строго последовательно. Требуются
подготовленные зависимости .NET 10, подходящий `nethost.dll` и локальные данные
15.0 в `SLRUSTED_TEST_DATA`. `run-public-api.ps1` формирует шесть манифестов из
одной тестовой сборки. Это не шесть установленных на сервере плагинов.

```powershell
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
$env:CARGO_BUILD_JOBS = '2'
$env:SLRUSTED_STRICT_FIXTURES = '1'
dotnet build slforge/examples/HelloPlugin/HelloPlugin.csproj -c Release
dotnet run --no-restore -c Release --project slforge/tests/SLForge.SDK.Tests
cargo test --locked --offline --jobs 2 -p sl-game --test custom_items
# $Nethost is the absolute path to the native .NET 10 x64 nethost.dll.
.\slforge\tests\run-public-api.ps1 -Nethost $Nethost
.\slforge\tests\measure-public-api.ps1
```

Без `-Execute` последний скрипт только считает строки, явные условия, ручные
поиски и постановки в очередь в отмеченных парах исходников. С `-Execute` он
измеряет пары отдельно для каждого языка. Сравнивайте старое и новое внутри
одного сценария с одинаковым профилем. Это не нагрузочный замер игрового сервера,
не проверка реальным клиентом и не сравнение скоростей разных языков.

### 10.3. Earlier build and verification entrypoints (reference only)

Use [OPERATIONS](OPERATIONS.md) for whole project build. From correct local workspace, reuse existing compatible `CARGO_TARGET_DIR`, monitor disk, ensure no other compiler. Current scripts contain Cargo invocations without explicit --jobs 2; set `CARGO_BUILD_JOBS=2` and verify on actual host before running. Some scripts create local `target/slforge-*` fixture files; these are not a second compilation target when CARGO_TARGET_DIR is set, but avoid duplicating large builds. Never commit generated private artifacts. Actual commands:

```powershell
$env:CARGO_BUILD_JOBS = '2'
# $env:CARGO_TARGET_DIR must be the existing compatible target for the selected workspace.
dotnet build slforge/SLForge.SDK/SLForge.SDK.csproj -c Release
dotnet build slforge/SLForge.InProcess/SLForge.InProcess.csproj -c Release
cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
cargo test --locked --jobs 2 -p sl-plugin-api
cargo test --locked --jobs 2 -p sl-net --test loopback cancelled_connection_is_disconnected_before_mirror_scene
cargo test --locked --jobs 2 -p slforge-modules
cargo build --locked --release --jobs 2 -p slrusted
```

Existing fixtures `slforge/tests/run-inprocess.ps1 -Nethost <actual native library>`, `slforge/tests/run-unified.ps1 -Nethost <actual native library> -Binary <matching compiled slrusted.exe>` (PowerShell syntax placeholders must be replaced with real paths). `run-inprocess.ps1` builds host and fixture, sets `SLFORGE_INPROCESS_DIR`, `SLFORGE_NETHOST`, `SLFORGE_INPROCESS_PLUGIN`, `SLFORGE_TEST_LOG`, `SLFORGE_LEGACY_DIR`, executes legacy ABI rejection and real event/lifecycle test, then ffi-bench. `run-unified.ps1` builds Counter generated SDK, Weather/UnifiedPlugin, calls tools/smoke/slforge-server-smoke.ps1, checks PASS + plugin/module disable order. Read scripts before running; they include builds/smoke process, so owner approval required per project rules. For Linux use equivalent verified fixture commands and genuine libnethost.so, not a Windows artifact. Current `production.rs::managed_plugin_lifecycle_and_real_event_bus` returns early with 'skipped: configure the managed fixture' if env variables absent; existing `SLRUSTED_STRICT_FIXTURES=1` alone is not proof this managed test executed. Gate P0/P8 must explicitly require fixtures and fail otherwise. `SLFORGE_TEST_THREAD` and `SLFORGE_TEST_EVENT_GAME_API` branches in test harness must be intentionally exercised where supported. Legacy host mismatch test is ignored by default, script explicitly runs `--ignored`. Include exact commands/results and fixture logs.

Full release gates (after targeted work, actual candidate SHA): `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings`, `cargo test --locked --workspace --jobs 2`; current version-matched `SLRUSTED_TEST_DATA`, `SL_MANAGED`, strict fixtures; managed scripts and original client separate. Report failed/ignored/skip/required missing separately. No full compile or runtime test was run during this documentation work. Source snapshot lacked `fuzz` in original RAR; owner subsequently provided separately, verify actual workspace before build. The current docs-only change doesn't change binary identity or evidence of Alpha 5 release. Never update GIT_SHA to a documentation commit without rebuilding.

---

**Приложения — поисковый индекс для последующего точного проектирования.** Большое число строк намеренно собрано здесь, а не в отдельных отчётах. Основной архитектурный договор и приёмка находятся в §1–10. Строки индекса не разрешают запуск реализации и не заменяют проверку метода/IL на актуальной версии.

## Приложение A. Реестр событий LabAPI 14.2.8 (по объявлениям)

Всего **377** объявлений `public static event` в 15 файлах Handlers против **343** в 14.1.3. Сравнение ключей `Handler.Event`: +34, −0. Найдено 447 текстовых вызовов `XEvents.OnY(...)` для 370 объявлений вне дерева LabAPI в Assembly-CSharp 14.2.8. Это не динамический call graph; не найденный текстовый вызов не означает мёртвое событие. Приведены все имена и типы аргументов; `set` — только прямые публичные auto-property setters, не весь граф изменяемых объектов/унаследованных свойств. `ICancellableEvent` проверен текстово, не по runtime metadata. Маршрут Rust — предварительная классификация по имени, **не подтверждённое место вставки и не существующий API**. Внутренние пути Rust относительно `crates/sl-game/src`, кроме явно названных crates. `partial` означает только близкий существующий hook, не эквивалент. Для каждой строки обязательны семантическая проверка 15.0 и регрессия до маркировки Done.

Удалённые/переименованные относительно 14.1.3 ключи: нет.

### ObjectiveEvents

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Completing` / `ObjectiveCompletingBaseEventArgs` (L5) | ICancellableEvent; Player, Faction, InfluenceToGrant, TimeToGrant, SendToPlayers, IsAllowed | `Respawning/Objectives/HumanKillObjective.cs:74`; `Respawning/Objectives/GeneratorActivatedObjective.cs:40`; `Respawning/Objectives/ScpItemPickupObjective.cs:96`; `Respawning/Objectives/EscapeObjective.cs:75`; `Respawning/Objectives/HumanDamageObjective.cs:76` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `Completed` / `ObjectiveCompletedBaseEventArgs` (L7) | —; — | `Respawning/Objectives/HumanKillObjective.cs:101`; `Respawning/Objectives/GeneratorActivatedObjective.cs:65`; `Respawning/Objectives/ScpItemPickupObjective.cs:119`; `Respawning/Objectives/EscapeObjective.cs:97`; `Respawning/Objectives/HumanDamageObjective.cs:103` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `KillingEnemyCompleting` / `EnemyKillingObjectiveEventArgs` (L9) | —; — | `Respawning/Objectives/HumanKillObjective.cs:69` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `KilledEnemyCompleted` / `EnemyKilledObjectiveEventArgs` (L11) | —; — | `Respawning/Objectives/HumanKillObjective.cs:100` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `EscapingCompleting` / `EscapingObjectiveEventArgs` (L13) | —; — | `Respawning/Objectives/EscapeObjective.cs:70` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `EscapedCompleted` / `EscapedObjectiveEventArgs` (L15) | —; — | `Respawning/Objectives/EscapeObjective.cs:96` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `ActivatingGeneratorCompleting` / `GeneratorActivatingObjectiveEventArgs` (L17) | —; — | `Respawning/Objectives/GeneratorActivatedObjective.cs:35` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `ActivatedGeneratorCompleted` / `GeneratorActivatedObjectiveEventArgs` (L19) | —; — | `Respawning/Objectives/GeneratorActivatedObjective.cs:64` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `DamagingScpCompleting` / `ScpDamagingObjectiveEventArgs` (L21) | —; — | `Respawning/Objectives/HumanDamageObjective.cs:71` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `DamagedScpCompleted` / `ScpDamagedObjectiveEventArgs` (L23) | —; — | `Respawning/Objectives/HumanDamageObjective.cs:102` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `PickingScpItemCompleting` / `ScpItemPickingObjectiveEventArgs` (L25) | —; — | `Respawning/Objectives/ScpItemPickupObjective.cs:91` | session/objectives.rs / objectives.rs; TODO 15.0 |
| `PickedScpItemCompleted` / `ScpItemPickedObjectiveEventArgs` (L27) | —; — | `Respawning/Objectives/ScpItemPickupObjective.cs:118` | session/objectives.rs / objectives.rs; TODO 15.0 |

### PlayerEvents

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Joined` / `PlayerJoinedEventArgs` (L5) | —; — | `NicknameSync.cs:656`; `CentralAuth/PlayerAuthenticationManager.cs:503` | sl-auth / slrusted/main.rs / admin; partial: PlayerJoined |
| `Left` / `PlayerLeftEventArgs` (L7) | —; — | `ReferenceHub.cs:228` | sl-auth / slrusted/main.rs / admin; partial: PlayerLeaving |
| `ReceivingVoiceMessage` / `PlayerReceivingVoiceMessageEventArgs` (L9) | ICancellableEvent; IsAllowed | `VoiceChat/Networking/VoiceTransceiver.cs:69` | voice.rs / session/intercom.rs / sl-voice; TODO 15.0 |
| `SendingVoiceMessage` / `PlayerSendingVoiceMessageEventArgs` (L11) | ICancellableEvent; IsAllowed | `VoiceChat/Networking/VoiceTransceiver.cs:54` | voice.rs / session/intercom.rs / sl-voice; TODO 15.0 |
| `PreAuthenticating` / `PlayerPreAuthenticatingEventArgs` (L13) | ICancellableEvent; CanJoin, IsAllowed, ForceReject, CustomReject | `CustomLiteNetLib4MirrorTransport.cs:467`; `CustomLiteNetLib4MirrorTransport.cs:640` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `PreAuthenticated` / `PlayerPreAuthenticatedEventArgs` (L15) | —; — | `CustomLiteNetLib4MirrorTransport.cs:492`; `CustomLiteNetLib4MirrorTransport.cs:686` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `UsingIntercom` / `PlayerUsingIntercomEventArgs` (L17) | ICancellableEvent; State, IsAllowed | `PlayerRoles/Voice/Intercom.cs:266` | voice.rs / session/intercom.rs / sl-voice; TODO 15.0 |
| `UsedIntercom` / `PlayerUsedIntercomEventArgs` (L19) | —; — | `PlayerRoles/Voice/Intercom.cs:211` | voice.rs / session/intercom.rs / sl-voice; TODO 15.0 |
| `Banning` / `PlayerBanningEventArgs` (L21) | ICancellableEvent; Reason, Duration, IsAllowed | `BanPlayer.cs:79` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `Banned` / `PlayerBannedEventArgs` (L23) | —; — | `BanPlayer.cs:102` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `Kicking` / `PlayerKickingEventArgs` (L25) | ICancellableEvent; Reason, IsAllowed | `BanPlayer.cs:26` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `Kicked` / `PlayerKickedEventArgs` (L27) | —; — | `BanPlayer.cs:33` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `Muting` / `PlayerMutingEventArgs` (L29) | ICancellableEvent; IsIntercom, IsAllowed | `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/IntercomMuteCommand.cs:46`; `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/MuteCommand.cs:46` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Muted` / `PlayerMutedEventArgs` (L31) | —; — | `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/IntercomMuteCommand.cs:50`; `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/MuteCommand.cs:50` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `Unmuting` / `PlayerUnmutingEventArgs` (L33) | ICancellableEvent; IsIntercom, IsAllowed | `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/UnmuteCommand.cs:46`; `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/IntercomUnmuteCommand.cs:46` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Unmuted` / `PlayerUnmutedEventArgs` (L35) | —; — | `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/UnmuteCommand.cs:50`; `CommandSystem/Commands/RemoteAdmin/MutingAndIntercom/IntercomUnmuteCommand.cs:50` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ReportingCheater` / `PlayerReportingCheaterEventArgs` (L37) | ICancellableEvent; Reason, IsAllowed | `CheaterReport.cs:406` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ReportedCheater` / `PlayerReportedCheaterEventArgs` (L39) | —; — | `CheaterReport.cs:422` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ReportingPlayer` / `PlayerReportingPlayerEventArgs` (L41) | ICancellableEvent; Reason, IsAllowed | `CheaterReport.cs:372` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ReportedPlayer` / `PlayerReportedPlayerEventArgs` (L43) | —; — | `CheaterReport.cs:392` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `TogglingNoclip` / `PlayerTogglingNoclipEventArgs` (L45) | ICancellableEvent; IsAllowed | `PlayerRoles/FirstPersonControl/NetworkMessages/FpcNoclipToggleMessage.cs:24` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ToggledNoclip` / `PlayerToggledNoclipEventArgs` (L47) | —; — | `PlayerRoles/FirstPersonControl/NetworkMessages/FpcNoclipToggleMessage.cs:35` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestingRaPlayerList` / `PlayerRequestingRaPlayerListEventArgs` (L49) | ICancellableEvent; IsDescending, Sorting, ViewHiddenLocalBadges, ViewHiddenGlobalBadges, IsAllowed | `RemoteAdmin/Communication/RaPlayerList.cs:49` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestedRaPlayerList` / `PlayerRequestedRaPlayerListEventArgs` (L51) | —; — | `RemoteAdmin/Communication/RaPlayerList.cs:100` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RaPlayerListAddingPlayer` / `PlayerRaPlayerListAddingPlayerEventArgs` (L53) | ICancellableEvent; Prefix, InOverwatch, IsMuted, Body, IsAllowed | `RemoteAdmin/Communication/RaPlayerList.cs:73` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RaPlayerListAddedPlayer` / `PlayerRaPlayerListAddedPlayerEventArgs` (L55) | —; — | `RemoteAdmin/Communication/RaPlayerList.cs:94` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestedCustomRaInfo` / `PlayerRequestedCustomRaInfoEventArgs` (L57) | —; — | `RemoteAdmin/Communication/RaPlayer.cs:40` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `RequestingRaPlayersInfo` / `PlayerRequestingRaPlayersInfoEventArgs` (L59) | ICancellableEvent; IsSensitiveInfo, HasSensitiveInfoPerms, HasUserIdPerms, IsAllowed | `RemoteAdmin/Communication/RaPlayer.cs:61` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestedRaPlayersInfo` / `PlayerRequestedRaPlayersInfoEventArgs` (L61) | —; — | `RemoteAdmin/Communication/RaPlayer.cs:100` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestingRaPlayerInfo` / `PlayerRequestingRaPlayerInfoEventArgs` (L63) | ICancellableEvent; IsSensitiveInfo, HasSensitiveInfoPerms, HasUserIdPerms, IsAllowed | `RemoteAdmin/Communication/RaPlayer.cs:110` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `RequestedRaPlayerInfo` / `PlayerRequestedRaPlayerInfoEventArgs` (L65) | —; — | `RemoteAdmin/Communication/RaPlayer.cs:266` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ChangingBadgeVisibility` / `PlayerChangingBadgeVisibilityEventArgs` (L67) | ICancellableEvent; IsAllowed | `ServerRoles.cs:1036`; `ServerRoles.cs:1061`; `ServerRoles.cs:1089`; `ServerRoles.cs:1105`; `ServerRoles.cs:1118` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ChangedBadgeVisibility` / `PlayerChangedBadgeVisibilityEventArgs` (L69) | —; — | `ServerRoles.cs:1048`; `ServerRoles.cs:1070`; `ServerRoles.cs:1130` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ChangingNickname` / `PlayerChangingNicknameEventArgs` (L71) | ICancellableEvent; NewNickname, IsAllowed | `NicknameSync.cs:126` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `ChangedNickname` / `PlayerChangedNicknameEventArgs` (L73) | —; — | `NicknameSync.cs:133` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `GroupChanging` / `PlayerGroupChangingEventArgs` (L75) | ICancellableEvent; Group, IsAllowed | `ServerRoles.cs:536` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `GroupChanged` / `PlayerGroupChangedEventArgs` (L77) | —; — | `ServerRoles.cs:666` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `UpdatingEffect` / `PlayerEffectUpdatingEventArgs` (L79) | ICancellableEvent; Intensity, Duration, IsAllowed | `CustomPlayerEffects/StatusEffectBase.cs:175` | effects.rs / session.rs; TODO 15.0 |
| `UpdatedEffect` / `PlayerEffectUpdatedEventArgs` (L81) | —; — | `CustomPlayerEffects/StatusEffectBase.cs:187` | effects.rs / session.rs; TODO 15.0 |
| `Dying` / `PlayerDyingEventArgs` (L83) | ICancellableEvent; DamageHandler, IsAllowed | `PlayerStatsSystem/PlayerStats.cs:171` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `Death` / `PlayerDeathEventArgs` (L85) | —; — | `PlayerStatsSystem/PlayerStats.cs:183` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `Hurting` / `PlayerHurtingEventArgs` (L87) | ICancellableEvent; DamageHandler, IsAllowed | `PlayerStatsSystem/PlayerStats.cs:154` | session.rs / damage.rs / stats.rs / session/hitreg.rs; partial: BeforeDamage |
| `Hurt` / `PlayerHurtEventArgs` (L89) | —; — | `PlayerStatsSystem/PlayerStats.cs:160` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `ChangingRole` / `PlayerChangingRoleEventArgs` (L91) | ICancellableEvent; NewRole, ChangeReason, SpawnFlags, IsAllowed | `PlayerRoles/PlayerRoleManager.cs:153` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `ChangedRole` / `PlayerChangedRoleEventArgs` (L93) | —; — | `PlayerRoles/PlayerRoleManager.cs:173` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `Cuffing` / `PlayerCuffingEventArgs` (L95) | ICancellableEvent; IsAllowed | `InventorySystem/Disarming/DisarmingHandlers.cs:81` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Cuffed` / `PlayerCuffedEventArgs` (L97) | —; — | `InventorySystem/Disarming/DisarmingHandlers.cs:88` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Uncuffing` / `PlayerUncuffingEventArgs` (L99) | ICancellableEvent; IsAllowed | `InventorySystem/Disarming/DisarmingHandlers.cs:62` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Uncuffed` / `PlayerUncuffedEventArgs` (L101) | —; — | `InventorySystem/Disarming/DisarmingHandlers.cs:68` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `ReceivingLoadout` / `PlayerReceivingLoadoutEventArgs` (L103) | ICancellableEvent; InventoryReset, IsAllowed | `InventorySystem/InventoryItemProvider.cs:64` | sl-net / slrusted/main.rs / owning subsystem; TODO 15.0 |
| `ReceivedLoadout` / `PlayerReceivedLoadoutEventArgs` (L105) | —; — | `InventorySystem/InventoryItemProvider.cs:89` | sl-net / slrusted/main.rs / owning subsystem; TODO 15.0 |
| `Spawning` / `PlayerSpawningEventArgs` (L107) | ICancellableEvent; UseSpawnPoint, IsAllowed | `PlayerRoles/FirstPersonControl/Spawnpoints/RoleSpawnpointManager.cs:59` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `Spawned` / `PlayerSpawnedEventArgs` (L109) | —; — | `PlayerRoles/FirstPersonControl/Spawnpoints/RoleSpawnpointManager.cs:69`; `PlayerRoles/FirstPersonControl/Spawnpoints/RoleSpawnpointManager.cs:77` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `ChangingItem` / `PlayerChangingItemEventArgs` (L111) | ICancellableEvent; IsAllowed | `InventorySystem/Inventory.cs:460` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ChangedItem` / `PlayerChangedItemEventArgs` (L113) | —; — | `InventorySystem/Inventory.cs:481` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `DroppingAmmo` / `PlayerDroppingAmmoEventArgs` (L115) | ICancellableEvent; Type, Amount, IsAllowed | `InventorySystem/InventoryExtensions.cs:179` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `DroppedAmmo` / `PlayerDroppedAmmoEventArgs` (L117) | —; — | `InventorySystem/InventoryExtensions.cs:192` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `DroppingItem` / `PlayerDroppingItemEventArgs` (L119) | ICancellableEvent; Throw, IsAllowed | `InventorySystem/Inventory.cs:858` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `DroppedItem` / `PlayerDroppedItemEventArgs` (L121) | —; Throw | `InventorySystem/Inventory.cs:866` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickingUpAmmo` / `PlayerPickingUpAmmoEventArgs` (L123) | ICancellableEvent; AmmoAmount, IsAllowed | `InventorySystem/Searching/AmmoSearchCompletor.cs:81` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `PickedUpAmmo` / `PlayerPickedUpAmmoEventArgs` (L125) | —; — | `InventorySystem/Searching/AmmoSearchCompletor.cs:109` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `PickingUpArmor` / `PlayerPickingUpArmorEventArgs` (L127) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/ArmorSearchCompletor.cs:71` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickedUpArmor` / `PlayerPickedUpArmorEventArgs` (L129) | —; — | `InventorySystem/Searching/ArmorSearchCompletor.cs:87` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickingUpItem` / `PlayerPickingUpItemEventArgs` (L131) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/Scp244SearchCompletor.cs:31`; `InventorySystem/Searching/ItemSearchCompletor.cs:92` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickedUpItem` / `PlayerPickedUpItemEventArgs` (L133) | —; — | `InventorySystem/Searching/Scp244SearchCompletor.cs:44`; `InventorySystem/Searching/ItemSearchCompletor.cs:105` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickingUpScp330` / `PlayerPickingUpScp330EventArgs` (L135) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/Scp330SearchCompletor.cs:62` | scp330.rs / session/scp330.rs; TODO 15.0 |
| `PickedUpScp330` / `PlayerPickedUpScp330EventArgs` (L137) | —; — | `InventorySystem/Searching/Scp330SearchCompletor.cs:84` | scp330.rs / session/scp330.rs; TODO 15.0 |
| `SearchedAmmo` / `PlayerSearchedAmmoEventArgs` (L139) | —; — | не найден прямой вызов | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `SearchingArmor` / `PlayerSearchingArmorEventArgs` (L141) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/ArmorSearchCompletor.cs:59` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `SearchedArmor` / `PlayerSearchedArmorEventArgs` (L143) | —; — | не найден прямой вызов | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `SearchingPickup` / `PlayerSearchingPickupEventArgs` (L145) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/PickupSearchCompletor.cs:54` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `InteractedToy` / `PlayerInteractedToyEventArgs` (L147) | —; — | `AdminToys/InvisibleInteractableToy.cs:184` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `SearchedPickup` / `PlayerSearchedPickupEventArgs` (L149) | —; — | `InventorySystem/Searching/AmmoSearchCompletor.cs:72`; `InventorySystem/Searching/Scp244SearchCompletor.cs:29`; `InventorySystem/Searching/Scp330SearchCompletor.cs:60`; `InventorySystem/Searching/ArmorSearchCompletor.cs:69`; `InventorySystem/Searching/PickupSearchCompletor.cs:77` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `SearchingAmmo` / `PlayerSearchingAmmoEventArgs` (L151) | ICancellableEvent; IsAllowed | `InventorySystem/Searching/AmmoSearchCompletor.cs:43` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ThrowingItem` / `PlayerThrowingItemEventArgs` (L153) | ICancellableEvent; IsAllowed | `InventorySystem/Inventory.cs:874` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ThrewItem` / `PlayerThrewItemEventArgs` (L155) | —; — | `InventorySystem/Inventory.cs:894` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ThrowingProjectile` / `PlayerThrowingProjectileEventArgs` (L157) | ICancellableEvent; ProjectileSettings, FullForce, IsAllowed | `InventorySystem/Items/ThrowableProjectiles/ThrowableItem.cs:447` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ThrewProjectile` / `PlayerThrewProjectileEventArgs` (L159) | —; — | `InventorySystem/Items/ThrowableProjectiles/ThrowableItem.cs:459` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `InspectingKeycard` / `PlayerInspectingKeycardEventArgs` (L161) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Keycards/KeycardItem.cs:305` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `InspectedKeycard` / `PlayerInspectedKeycardEventArgs` (L163) | —; — | `InventorySystem/Items/Keycards/KeycardItem.cs:312` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `SpinningRevolver` / `PlayerSpinningRevolverEventArgs` (L165) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/RevolverRouletteModule.cs:98` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `SpinnedRevolver` / `PlayerSpinnedRevolverEventArgs` (L167) | —; — | `InventorySystem/Items/Firearms/Modules/RevolverRouletteModule.cs:122` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `ToggledDisruptorFiringMode` / `PlayerToggledDisruptorFiringModeEventArgs` (L169) | —; — | `InventorySystem/Items/Firearms/Modules/DisruptorModeSelector.cs:87` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `InspectingItem` / `PlayerInspectingItemEventArgs` (L171) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Scp1509/Scp1509Item.cs:481`; `InventorySystem/Items/Jailbird/JailbirdItem.cs:402`; `InventorySystem/Items/Usables/Scp1344/Scp1344NetworkHandler.cs:87`; `InventorySystem/Items/MicroHID/Modules/DrawAndInspectorModule.cs:116`; `InventorySystem/Items/Firearms/Modules/SimpleInspectorModule.cs:267` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `InspectedItem` / `PlayerInspectedItemEventArgs` (L173) | —; — | `InventorySystem/Items/Scp1509/Scp1509Item.cs:487`; `InventorySystem/Items/Jailbird/JailbirdItem.cs:408`; `InventorySystem/Items/Usables/Scp1344/Scp1344NetworkHandler.cs:91`; `InventorySystem/Items/MicroHID/Modules/DrawAndInspectorModule.cs:123`; `InventorySystem/Items/Firearms/Modules/SimpleInspectorModule.cs:271` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `UsingItem` / `PlayerUsingItemEventArgs` (L175) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Usables/UsableItemsController.cs:164`; `InventorySystem/Items/Usables/Scp330/Scp330NetworkHandler.cs:67` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `UsedItem` / `PlayerUsedItemEventArgs` (L177) | —; — | `InventorySystem/Items/Usables/UsableItemsController.cs:135` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ItemUsageEffectsApplying` / `PlayerItemUsageEffectsApplyingEventArgs` (L179) | ICancellableEvent; ContinueProcess, IsAllowed | `InventorySystem/Items/Usables/UsableItemsController.cs:122` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `UsingRadio` / `PlayerUsingRadioEventArgs` (L181) | ICancellableEvent; Drain, IsAllowed | `InventorySystem/Items/Radio/RadioItem.cs:223` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `UsedRadio` / `PlayerUsedRadioEventArgs` (L183) | —; — | `InventorySystem/Items/Radio/RadioItem.cs:236` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `AimedWeapon` / `PlayerAimedWeaponEventArgs` (L185) | —; — | `InventorySystem/Items/Firearms/Modules/LinearAdsModule.cs:418` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `DryFiringWeapon` / `PlayerDryFiringWeaponEventArgs` (L187) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/DoubleActionModule.cs:541`; `InventorySystem/Items/Firearms/Modules/AutomaticActionModule.cs:623` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `DryFiredWeapon` / `PlayerDryFiredWeaponEventArgs` (L189) | —; — | `InventorySystem/Items/Firearms/Modules/DoubleActionModule.cs:547`; `InventorySystem/Items/Firearms/Modules/AutomaticActionModule.cs:635` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `UnloadingWeapon` / `PlayerUnloadingWeaponEventArgs` (L191) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/AnimatorReloaderModuleBase.cs:146` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `UnloadedWeapon` / `PlayerUnloadedWeaponEventArgs` (L193) | —; — | `InventorySystem/Items/Firearms/Modules/AnimatorReloaderModuleBase.cs:85` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ReloadingWeapon` / `PlayerReloadingWeaponEventArgs` (L195) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/AnimatorReloaderModuleBase.cs:136` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ReloadedWeapon` / `PlayerReloadedWeaponEventArgs` (L197) | —; — | `InventorySystem/Items/Firearms/Modules/AnimatorReloaderModuleBase.cs:81` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ShootingWeapon` / `PlayerShootingWeaponEventArgs` (L199) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/DoubleActionModule.cs:514`; `InventorySystem/Items/Firearms/Modules/DisruptorActionModule.cs:379`; `InventorySystem/Items/Firearms/Modules/AutomaticActionModule.cs:612`; `InventorySystem/Items/Firearms/Modules/PumpActionModule.cs:500` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ShotWeapon` / `PlayerShotWeaponEventArgs` (L201) | —; — | `InventorySystem/Items/Firearms/Modules/DoubleActionModule.cs:527`; `InventorySystem/Items/Firearms/Modules/DisruptorActionModule.cs:396`; `InventorySystem/Items/Firearms/Modules/AutomaticActionModule.cs:618`; `InventorySystem/Items/Firearms/Modules/PumpActionModule.cs:504` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ChangingAttachments` / `PlayerChangingAttachmentsEventArgs` (L203) | ICancellableEvent; NewAttachments, IsAllowed | `InventorySystem/Items/Firearms/Attachments/AttachmentsServerHandler.cs:70` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ChangedAttachments` / `PlayerChangedAttachmentsEventArgs` (L205) | —; — | `InventorySystem/Items/Firearms/Attachments/AttachmentsServerHandler.cs:77` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `SendingAttachmentsPrefs` / `PlayerSendingAttachmentsPrefsEventArgs` (L207) | ICancellableEvent; FirearmType, NewAttachments, IsAllowed | `InventorySystem/Items/Firearms/Attachments/AttachmentsServerHandler.cs:89` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `SentAttachmentsPrefs` / `PlayerSentAttachmentsPrefsEventArgs` (L209) | —; — | `InventorySystem/Items/Firearms/Attachments/AttachmentsServerHandler.cs:94` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `CancellingUsingItem` / `PlayerCancellingUsingItemEventArgs` (L211) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Usables/UsableItemsController.cs:184` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `CancelledUsingItem` / `PlayerCancelledUsingItemEventArgs` (L213) | —; — | `InventorySystem/Items/Usables/UsableItemsController.cs:190` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ChangingRadioRange` / `PlayerChangingRadioRangeEventArgs` (L215) | ICancellableEvent; Range, IsAllowed | `InventorySystem/Items/Radio/RadioItem.cs:193` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ChangedRadioRange` / `PlayerChangedRadioRangeEventArgs` (L217) | —; — | `InventorySystem/Items/Radio/RadioItem.cs:198` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ProcessingJailbirdMessage` / `PlayerProcessingJailbirdMessageEventArgs` (L219) | ICancellableEvent; Message, AllowAttack, AllowInspect, IsAllowed | `InventorySystem/Items/Jailbird/JailbirdItem.cs:358` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ProcessedJailbirdMessage` / `PlayerProcessedJailbirdMessageEventArgs` (L221) | —; — | `InventorySystem/Items/Jailbird/JailbirdItem.cs:449` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `TogglingFlashlight` / `PlayerTogglingFlashlightEventArgs` (L223) | ICancellableEvent; NewState, IsAllowed | `InventorySystem/Items/ToggleableLights/FlashlightNetworkHandler.cs:74` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `ToggledFlashlight` / `PlayerToggledFlashlightEventArgs` (L225) | —; — | `InventorySystem/Items/ToggleableLights/FlashlightNetworkHandler.cs:79` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `TogglingWeaponFlashlight` / `PlayerTogglingWeaponFlashlightEventArgs` (L227) | ICancellableEvent; NewState, IsAllowed | `InventorySystem/Items/Firearms/Attachments/FlashlightAttachment.cs:101` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `ToggledWeaponFlashlight` / `PlayerToggledWeaponFlashlightEventArgs` (L229) | —; — | `InventorySystem/Items/Firearms/Attachments/FlashlightAttachment.cs:107` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `TogglingRadio` / `PlayerTogglingRadioEventArgs` (L231) | ICancellableEvent; NewState, IsAllowed | `InventorySystem/Items/Radio/RadioItem.cs:160`; `InventorySystem/Items/Radio/RadioItem.cs:176` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ToggledRadio` / `PlayerToggledRadioEventArgs` (L233) | —; — | `InventorySystem/Items/Radio/RadioItem.cs:166`; `InventorySystem/Items/Radio/RadioItem.cs:182` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `Jumped` / `PlayerJumpedEventArgs` (L235) | —; — | `PlayerRoles/FirstPersonControl/FpcJumpController.cs:99`; `PlayerRoles/FirstPersonControl/FpcJumpController.cs:127` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `MovementStateChanged` / `PlayerMovementStateChangedEventArgs` (L237) | —; — | `PlayerRoles/FirstPersonControl/NetworkMessages/FpcSyncData.cs:80` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `ProcessingScp1509Message` / `PlayerProcessingScp1509MessageEventArgs` (L239) | ICancellableEvent; Message, AllowAttack, AllowInspect, IsAllowed | `InventorySystem/Items/Scp1509/Scp1509Item.cs:445` | scp1509.rs / session/scp1509.rs; TODO 15.0 |
| `ProcessedScp1509Message` / `PlayerProcessedScp1509MessageEventArgs` (L241) | —; — | `InventorySystem/Items/Scp1509/Scp1509Item.cs:491` | scp1509.rs / session/scp1509.rs; TODO 15.0 |
| `Scp1509Resurrecting` / `PlayerScp1509ResurrectingEventArgs` (L243) | ICancellableEvent; RevivedPlayer, RespawnRole, IsAllowed | `InventorySystem/Items/Scp1509/Scp1509Item.cs:227` | scp1509.rs / session/scp1509.rs; TODO 15.0 |
| `Scp1509Resurrected` / `PlayerScp1509ResurrectedEventArgs` (L245) | —; — | `InventorySystem/Items/Scp1509/Scp1509Item.cs:242` | scp1509.rs / session/scp1509.rs; TODO 15.0 |
| `DamagingShootingTarget` / `PlayerDamagingShootingTargetEventArgs` (L247) | ICancellableEvent; DamageHandler, IsAllowed | `AdminToys/ShootingTarget.cs:136` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `DamagedShootingTarget` / `PlayerDamagedShootingTargetEventArgs` (L249) | —; — | `AdminToys/ShootingTarget.cs:149` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `DamagingWindow` / `PlayerDamagingWindowEventArgs` (L251) | ICancellableEvent; DamageHandler, IsAllowed | `BreakableWindow.cs:68` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `DamagedWindow` / `PlayerDamagedWindowEventArgs` (L253) | —; — | `BreakableWindow.cs:75` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `EnteringPocketDimension` / `PlayerEnteringPocketDimensionEventArgs` (L255) | ICancellableEvent; IsAllowed | `CustomPlayerEffects/PocketCorroding.cs:85` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `EnteredPocketDimension` / `PlayerEnteredPocketDimensionEventArgs` (L257) | —; — | `CustomPlayerEffects/PocketCorroding.cs:95` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `LeavingPocketDimension` / `PlayerLeavingPocketDimensionEventArgs` (L259) | ICancellableEvent; IsSuccessful, IsAllowed | `PocketDimensionTeleport.cs:61`; `PocketDimensionTeleport.cs:93` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `LeftPocketDimension` / `PlayerLeftPocketDimensionEventArgs` (L261) | —; — | `PocketDimensionTeleport.cs:86`; `PocketDimensionTeleport.cs:110` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `TriggeringTesla` / `PlayerTriggeringTeslaEventArgs` (L263) | ICancellableEvent; IsAllowed | `TeslaGateController.cs:116` | tesla.rs / session/tesla.rs; TODO 15.0 |
| `TriggeredTesla` / `PlayerTriggeredTeslaEventArgs` (L265) | —; — | `TeslaGateController.cs:128` | tesla.rs / session/tesla.rs; TODO 15.0 |
| `Escaping` / `PlayerEscapingEventArgs` (L267) | ICancellableEvent; NewRole, EscapeScenario, IsAllowed | `Escape.cs:129` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `Escaped` / `PlayerEscapedEventArgs` (L269) | —; — | `Escape.cs:143` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `FlippingCoin` / `PlayerFlippingCoinEventArgs` (L271) | ICancellableEvent; IsTails, IsAllowed | `InventorySystem/Items/Coin/Coin.cs:99` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `FlippedCoin` / `PlayerFlippedCoinEventArgs` (L273) | —; — | `InventorySystem/Items/Coin/Coin.cs:109` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `SearchingToy` / `PlayerSearchingToyEventArgs` (L275) | ICancellableEvent; IsAllowed | `AdminToys/InvisibleInteractableToy.cs:33` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `SearchedToy` / `PlayerSearchedToyEventArgs` (L277) | —; — | `AdminToys/InvisibleInteractableToy.cs:54` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `SearchToyAborted` / `PlayerSearchToyAbortedEventArgs` (L279) | —; — | `AdminToys/InvisibleInteractableToy.cs:211` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `IdlingTesla` / `PlayerIdlingTeslaEventArgs` (L281) | ICancellableEvent; IsAllowed | `TeslaGateController.cs:102` | tesla.rs / session/tesla.rs; TODO 15.0 |
| `IdledTesla` / `PlayerIdledTeslaEventArgs` (L283) | —; — | `TeslaGateController.cs:135` | tesla.rs / session/tesla.rs; TODO 15.0 |
| `InteractingDoor` / `PlayerInteractingDoorEventArgs` (L285) | ICancellableEvent; CanOpen, IsAllowed | `Interactables/Interobjects/DoorUtils/DoorVariant.cs:203`; `Interactables/Interobjects/DoorUtils/DoorVariant.cs:395` | doors.rs / session/facility.rs; TODO 15.0 |
| `InteractedDoor` / `PlayerInteractedDoorEventArgs` (L287) | —; — | `Interactables/Interobjects/DoorUtils/DoorVariant.cs:192`; `Interactables/Interobjects/DoorUtils/DoorVariant.cs:231` | doors.rs / session/facility.rs; TODO 15.0 |
| `InteractingElevator` / `PlayerInteractingElevatorEventArgs` (L289) | ICancellableEvent; IsAllowed | `Interactables/Interobjects/ElevatorChamber.cs:474` | elevators.rs / session.rs; TODO 15.0 |
| `InteractedElevator` / `PlayerInteractedElevatorEventArgs` (L291) | —; — | `Interactables/Interobjects/ElevatorChamber.cs:478` | elevators.rs / session.rs; TODO 15.0 |
| `InteractingGenerator` / `PlayerInteractingGeneratorEventArgs` (L293) | ICancellableEvent; ColliderId, IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:383` | generators.rs / session.rs; TODO 15.0 |
| `InteractedGenerator` / `PlayerInteractedGeneratorEventArgs` (L295) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:520` | generators.rs / session.rs; TODO 15.0 |
| `OpeningGenerator` / `PlayerOpeningGeneratorEventArgs` (L297) | ICancellableEvent; PlayDeniedAnimation, IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:411` | generators.rs / session.rs; TODO 15.0 |
| `OpenedGenerator` / `PlayerOpenedGeneratorEventArgs` (L299) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:429` | generators.rs / session.rs; TODO 15.0 |
| `ActivatingGenerator` / `PlayerActivatingGeneratorEventArgs` (L301) | ICancellableEvent; IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:466` | generators.rs / session.rs; TODO 15.0 |
| `ActivatedGenerator` / `PlayerActivatedGeneratorEventArgs` (L303) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:494` | generators.rs / session.rs; TODO 15.0 |
| `DeactivatingGenerator` / `PlayerDeactivatingGeneratorEventArgs` (L305) | ICancellableEvent; IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:475`; `MapGeneration/Distributors/Scp079Generator.cs:505` | generators.rs / session.rs; TODO 15.0 |
| `DeactivatedGenerator` / `PlayerDeactivatedGeneratorEventArgs` (L307) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:498`; `MapGeneration/Distributors/Scp079Generator.cs:511` | generators.rs / session.rs; TODO 15.0 |
| `UnlockingGenerator` / `PlayerUnlockingGeneratorEventArgs` (L309) | ICancellableEvent; CanOpen, IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:435` | generators.rs / session.rs; TODO 15.0 |
| `UnlockedGenerator` / `PlayerUnlockedGeneratorEventArgs` (L311) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:454` | generators.rs / session.rs; TODO 15.0 |
| `ClosingGenerator` / `PlayerClosingGeneratorEventArgs` (L313) | ICancellableEvent; PlayDeniedAnimation, IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:398` | generators.rs / session.rs; TODO 15.0 |
| `ClosedGenerator` / `PlayerClosedGeneratorEventArgs` (L315) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:425` | generators.rs / session.rs; TODO 15.0 |
| `InteractingLocker` / `PlayerInteractingLockerEventArgs` (L317) | ICancellableEvent; CanOpen, IsAllowed | `MapGeneration/Distributors/Locker.cs:68` | lockers.rs / session.rs; TODO 15.0 |
| `InteractedLocker` / `PlayerInteractedLockerEventArgs` (L319) | —; — | `MapGeneration/Distributors/Locker.cs:82`; `MapGeneration/Distributors/Locker.cs:89` | lockers.rs / session.rs; TODO 15.0 |
| `InteractingScp330` / `PlayerInteractingScp330EventArgs` (L321) | ICancellableEvent; Uses, PlaySound, AllowPunishment, CandyType, IsAllowed | `Interactables/Interobjects/Scp330Interobject.cs:58` | scp330.rs / session/scp330.rs; TODO 15.0 |
| `InteractedScp330` / `PlayerInteractedScp330EventArgs` (L323) | —; — | `Interactables/Interobjects/Scp330Interobject.cs:82` | scp330.rs / session/scp330.rs; TODO 15.0 |
| `InteractingShootingTarget` / `PlayerInteractingShootingTargetEventArgs` (L325) | ICancellableEvent; IsAllowed | `AdminToys/ShootingTarget.cs:198` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `InteractedShootingTarget` / `PlayerInteractedShootingTargetEventArgs` (L327) | —; — | `AdminToys/ShootingTarget.cs:219` | firearms / inventory.rs / session/firearms.rs; TODO 15.0 |
| `PlacingBlood` / `PlayerPlacingBloodEventArgs` (L329) | ICancellableEvent; HitPosition, RaycastStart, IsAllowed | `InventorySystem/Items/Firearms/Modules/ImpactEffectsModule.cs:233` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `PlacedBlood` / `PlayerPlacedBloodEventArgs` (L331) | —; RaycastStart | `InventorySystem/Items/Firearms/Modules/ImpactEffectsModule.cs:249` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `PlacingBulletHole` / `PlayerPlacingBulletHoleEventArgs` (L333) | ICancellableEvent; DecalType, HitPosition, RaycastStart, IsAllowed | `InventorySystem/Items/Firearms/Modules/ImpactEffectsModule.cs:197` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `PlacedBulletHole` / `PlayerPlacedBulletHoleEventArgs` (L335) | —; DecalType | `InventorySystem/Items/Firearms/Modules/ImpactEffectsModule.cs:211` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `SpawningRagdoll` / `PlayerSpawningRagdollEventArgs` (L337) | ICancellableEvent; DamageHandler, IsAllowed | `PlayerRoles/Ragdolls/RagdollManager.cs:74` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `SpawnedRagdoll` / `PlayerSpawnedRagdollEventArgs` (L339) | —; — | `PlayerRoles/Ragdolls/RagdollManager.cs:84` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `UnlockingWarheadButton` / `PlayerUnlockingWarheadButtonEventArgs` (L341) | ICancellableEvent; IsAllowed | `AlphaWarheadActivationPanel.cs:112` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `UnlockedWarheadButton` / `PlayerUnlockedWarheadButtonEventArgs` (L343) | —; — | `AlphaWarheadActivationPanel.cs:117` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `ReceivedAchievement` / `PlayerReceivedAchievementEventArgs` (L345) | —; — | `Achievements/AchievementHandlerBase.cs:40` | sl-net / slrusted/main.rs / owning subsystem; TODO 15.0 |
| `RoomChanged` / `PlayerRoomChangedEventArgs` (L347) | —; — | `MapGeneration/CurrentRoomPlayerCache.cs:60` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `ZoneChanged` / `PlayerZoneChangedEventArgs` (L349) | —; — | `MapGeneration/CurrentRoomPlayerCache.cs:63` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `InteractingWarheadLever` / `PlayerInteractingWarheadLeverEventArgs` (L351) | ICancellableEvent; Enabled, IsAllowed | `AlphaWarheadNukesitePanel.cs:133` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `InteractedWarheadLever` / `PlayerInteractedWarheadLeverEventArgs` (L353) | —; — | `AlphaWarheadNukesitePanel.cs:139` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `SendingHitmarker` **NEW** / `PlayerSendingHitmarkerEventArgs` (L355) | ICancellableEvent; Player, Size, PlayAudio, Hitmarker, IsAllowed | `Hitmarker.cs:121` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `SentHitmarker` **NEW** / `PlayerSentHitmarkerEventArgs` (L357) | —; — | `Hitmarker.cs:129` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `CheckedHitmarker` **NEW** / `PlayerCheckedHitmarkerEventArgs` (L359) | —; — | `Hitmarker.cs:153`; `Hitmarker.cs:162`; `Hitmarker.cs:166` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `ChangedSpectator` / `PlayerChangedSpectatorEventArgs` (L361) | —; — | `PlayerRoles/Spectating/SpectatorNetworking.cs:31` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `EnteringHazard` / `PlayerEnteringHazardEventArgs` (L363) | ICancellableEvent; IsAllowed | `Hazards/EnvironmentalHazard.cs:49` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `EnteredHazard` / `PlayerEnteredHazardEventArgs` (L365) | —; — | `Hazards/TantrumEnvironmentalHazard.cs:126`; `Hazards/SinkholeEnvironmentalHazard.cs:21`; `PlayerRoles/PlayableScps/Scp939/Scp939AmnesticCloudInstance.cs:307` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `StayingInHazard` / `PlayersStayingInHazardEventArgs` (L367) | —; — | `Hazards/EnvironmentalHazard.cs:115` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `LeavingHazard` / `PlayerLeavingHazardEventArgs` (L369) | ICancellableEvent; IsAllowed | `Hazards/EnvironmentalHazard.cs:65` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `LeftHazard` / `PlayerLeftHazardEventArgs` (L371) | —; — | `Hazards/TantrumEnvironmentalHazard.cs:146`; `Hazards/SinkholeEnvironmentalHazard.cs:37`; `PlayerRoles/PlayableScps/Scp939/Scp939AmnesticCloudInstance.cs:330` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `ValidatedVisibility` / `PlayerValidatedVisibilityEventArgs` (L373) | —; IsVisible | `PlayerRoles/FirstPersonControl/NetworkMessages/FpcServerPositionDistributor.cs:180` | sl-net / slrusted/main.rs / owning subsystem; TODO 15.0 |
| `DetectedByScp1344` / `PlayerDetectedByScp1344EventArgs` (L375) | —; Target | `CustomPlayerEffects/Scp1344Detected.cs:34` | session/scp1344.rs; TODO 15.0 |

### Scp0492Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `StartingConsumingCorpse` / `Scp0492StartingConsumingCorpseEventArgs` (L5) | ICancellableEvent; Error | `PlayerRoles/PlayableScps/Scp049/Zombies/ZombieConsumeAbility.cs:115` | scp0492.rs / session/scp0492.rs; TODO 15.0 |
| `StartedConsumingCorpse` / `Scp0492StartedConsumingCorpseEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp049/Zombies/ZombieConsumeAbility.cs:84` | scp0492.rs / session/scp0492.rs; TODO 15.0 |
| `ConsumingCorpse` / `Scp0492ConsumingCorpseEventArgs` (L9) | ICancellableEvent; HealAmount, AddToConsumedRagdollList, HealIfAlreadyConsumed, IsAllowed | `PlayerRoles/PlayableScps/Scp049/Zombies/ZombieConsumeAbility.cs:140` | scp0492.rs / session/scp0492.rs; TODO 15.0 |
| `ConsumedCorpse` / `Scp0492ConsumedCorpseEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp049/Zombies/ZombieConsumeAbility.cs:158` | scp0492.rs / session/scp0492.rs; TODO 15.0 |

### Scp049Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `StartingResurrection` / `Scp049StartingResurrectionEventArgs` (L5) | ICancellableEvent; CanResurrect, IsAllowed | `PlayerRoles/PlayableScps/Scp049/Scp049ResurrectAbility.cs:130` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `ResurrectingBody` / `Scp049ResurrectingBodyEventArgs` (L7) | ICancellableEvent; Target, Player, IsAllowed | `PlayerRoles/PlayableScps/Scp049/Scp049ResurrectAbility.cs:74` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `ResurrectedBody` / `Scp049ResurrectedBodyEventArgs` (L9) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049ResurrectAbility.cs:95` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `UsingDoctorsCall` / `Scp049UsingDoctorsCallEventArgs` (L11) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp049/Scp049CallAbility.cs:70` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `UsedDoctorsCall` / `Scp049UsedDoctorsCallEventArgs` (L13) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049CallAbility.cs:76` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `UsingSense` / `Scp049UsingSenseEventArgs` (L15) | ICancellableEvent; Target, IsAllowed | `PlayerRoles/PlayableScps/Scp049/Scp049SenseAbility.cs:246` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `UsedSense` / `Scp049UsedSenseEventArgs` (L17) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049SenseAbility.cs:253` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `Attacking` **NEW** / `Scp049AttackingEventArgs` (L19) | ICancellableEvent; InstantKill, IsSenseTarget, CooldownTime, IsAllowed | `PlayerRoles/PlayableScps/Scp049/Scp049AttackAbility.cs:90` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `Attacked` **NEW** / `Scp049AttackedEventArgs` (L21) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049AttackAbility.cs:110` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `SenseLostTarget` **NEW** / `Scp049SenseLostTargetEventArgs` (L23) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049SenseAbility.cs:92` | scp049.rs / session/scp049.rs; TODO 15.0 |
| `SenseKilledTarget` **NEW** / `Scp049SenseKilledTargetEventArgs` (L25) | —; — | `PlayerRoles/PlayableScps/Scp049/Scp049SenseAbility.cs:104` | scp049.rs / session/scp049.rs; TODO 15.0 |

### Scp079Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `BlackingOutRoom` / `Scp079BlackingOutRoomEventsArgs` (L5) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079BlackoutRoomAbility.cs:228` | scp079 / session/scp079.rs; TODO 15.0 |
| `BlackedOutRoom` / `Scp079BlackedOutRoomEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079BlackoutRoomAbility.cs:237` | scp079 / session/scp079.rs; TODO 15.0 |
| `BlackingOutZone` / `Scp079BlackingOutZoneEventArgs` (L9) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079BlackoutZoneAbility.cs:191` | scp079 / session/scp079.rs; TODO 15.0 |
| `BlackedOutZone` / `Scp079BlackedOutZoneEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079BlackoutZoneAbility.cs:206` | scp079 / session/scp079.rs; TODO 15.0 |
| `ChangingCamera` / `Scp079ChangingCameraEventArgs` (L13) | ICancellableEvent; Camera, IsAllowed | `PlayerRoles/PlayableScps/Scp079/Cameras/Scp079CurrentCameraSync.cs:293` | scp079 / session/scp079.rs; TODO 15.0 |
| `ChangedCamera` / `Scp079ChangedCameraEventArgs` (L15) | —; Camera | `PlayerRoles/PlayableScps/Scp079/Cameras/Scp079CurrentCameraSync.cs:307` | scp079 / session/scp079.rs; TODO 15.0 |
| `CancellingRoomLockdown` / `Scp079CancellingRoomLockdownEventArgs` (L17) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079LockdownRoomAbility.cs:181` | scp079 / session/scp079.rs; TODO 15.0 |
| `CancelledRoomLockdown` / `Scp079CancelledRoomLockdownEventArgs` (L19) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079LockdownRoomAbility.cs:195` | scp079 / session/scp079.rs; TODO 15.0 |
| `GainingExperience` / `Scp079GainingExperienceEventArgs` (L21) | ICancellableEvent; Amount, Reason, Subject, IsAllowed | `PlayerRoles/PlayableScps/Scp079/Rewards/Scp079RewardManager.cs:95` | scp079 / session/scp079.rs; TODO 15.0 |
| `GainedExperience` / `Scp079GainedExperienceEventArgs` (L23) | —; — | `PlayerRoles/PlayableScps/Scp079/Rewards/Scp079RewardManager.cs:104` | scp079 / session/scp079.rs; TODO 15.0 |
| `LevelingUp` / `Scp079LevelingUpEventArgs` (L25) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079TierManager.cs:131` | scp079 / session/scp079.rs; TODO 15.0 |
| `LeveledUp` / `Scp079LeveledUpEventArgs` (L27) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079TierManager.cs:136` | scp079 / session/scp079.rs; TODO 15.0 |
| `LockingDoor` / `Scp079LockingDoorEventArgs` (L29) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079DoorLockChanger.cs:277` | scp079 / session/scp079.rs; TODO 15.0 |
| `LockedDoor` / `Scp079LockedDoorEventArgs` (L31) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079DoorLockChanger.cs:288` | scp079 / session/scp079.rs; TODO 15.0 |
| `LockingDownRoom` / `Scp079LockingDownRoomEventArgs` (L33) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079LockdownRoomAbility.cs:267` | scp079 / session/scp079.rs; TODO 15.0 |
| `LockedDownRoom` / `Scp079LockedDownRoomEventArgs` (L35) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079LockdownRoomAbility.cs:275` | scp079 / session/scp079.rs; TODO 15.0 |
| `Recontaining` / `Scp079RecontainingEventArgs` (L37) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079Recontainer.cs:249` | scp079 / session/scp079.rs; TODO 15.0 |
| `Recontained` / `Scp079RecontainedEventArgs` (L39) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079Recontainer.cs:261` | scp079 / session/scp079.rs; TODO 15.0 |
| `UnlockingDoor` / `Scp079UnlockingDoorEventArgs` (L41) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079DoorLockChanger.cs:238` | scp079 / session/scp079.rs; TODO 15.0 |
| `UnlockedDoor` / `Scp079UnlockedDoorEventArgs` (L43) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079DoorLockChanger.cs:244` | scp079 / session/scp079.rs; TODO 15.0 |
| `UsingTesla` / `Scp079UsingTeslaEventArgs` (L45) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp079/Scp079TeslaAbility.cs:103` | scp079 / session/scp079.rs; TODO 15.0 |
| `UsedTesla` / `Scp079UsedTeslaEventArgs` (L47) | —; — | `PlayerRoles/PlayableScps/Scp079/Scp079TeslaAbility.cs:111` | scp079 / session/scp079.rs; TODO 15.0 |
| `Pinging` / `Scp079PingingEventArgs` (L49) | ICancellableEvent; Position, Normal, PingType, IsAllowed | `PlayerRoles/PlayableScps/Scp079/Pinging/Scp079PingAbility.cs:173` | scp079 / session/scp079.rs; TODO 15.0 |
| `Pinged` / `Scp079PingedEventArgs` (L51) | —; — | `PlayerRoles/PlayableScps/Scp079/Pinging/Scp079PingAbility.cs:182` | scp079 / session/scp079.rs; TODO 15.0 |

### Scp096Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `AddingTarget` / `Scp096AddingTargetEventArgs` (L5) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096TargetsTracker.cs:67` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `AddedTarget` / `Scp096AddedTargetEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096TargetsTracker.cs:91` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `ChangingState` / `Scp096ChangingStateEventArgs` (L9) | ICancellableEvent; State, IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096StateController.cs:116` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `ChangedState` / `Scp096ChangedStateEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096StateController.cs:121` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `Charging` / `Scp096ChargingEventArgs` (L13) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096ChargeAbility.cs:103` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `Charged` / `Scp096ChargedEventArgs` (L15) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096ChargeAbility.cs:110` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `Enraging` / `Scp096EnragingEventArgs` (L17) | ICancellableEvent; InitialDuration, IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096RageManager.cs:78` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `Enraged` / `Scp096EnragedEventArgs` (L19) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096RageManager.cs:86` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `PryingGate` / `Scp096PryingGateEventArgs` (L21) | ICancellableEvent; IsAllowed | `Interactables/Interobjects/PryableDoor.cs:83` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `PriedGate` / `Scp096PriedGateEventArgs` (L23) | —; — | `Interactables/Interobjects/PryableDoor.cs:95` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `StartCrying` / `Scp096StartCryingEventArgs` (L25) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096TryNotToCryAbility.cs:140` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `StartedCrying` / `Scp096StartedCryingEventArgs` (L27) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096TryNotToCryAbility.cs:145` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `TryingNotToCry` / `Scp096TryingNotToCryEventArgs` (L29) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp096/Scp096TryNotToCryAbility.cs:129` | scp096.rs / session/scp096.rs; TODO 15.0 |
| `TriedNotToCry` / `Scp096TriedNotToCryEventArgs` (L31) | —; — | `PlayerRoles/PlayableScps/Scp096/Scp096TryNotToCryAbility.cs:134` | scp096.rs / session/scp096.rs; TODO 15.0 |

### Scp106Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `ChangingStalkMode` / `Scp106ChangingStalkModeEventArgs` (L5) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp106/Scp106StalkAbility.cs:213` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `ChangedStalkMode` / `Scp106ChangedStalkModeEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp106/Scp106StalkAbility.cs:217` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `ChangingVigor` / `Scp106ChangingVigorEventArgs` (L9) | ICancellableEvent; Value, IsAllowed | `PlayerRoles/PlayableScps/Scp106/Scp106VigorAbilityBase.cs:35` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `ChangedVigor` / `Scp106ChangedVigorEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp106/Scp106VigorAbilityBase.cs:40` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `UsedHunterAtlas` / `Scp106UsedHunterAtlasEventArgs` (L13) | —; — | `PlayerRoles/PlayableScps/Scp106/Scp106HuntersAtlasAbility.cs:129` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `UsingHunterAtlas` / `Scp106UsingHunterAtlasEventArgs` (L15) | ICancellableEvent; DestinationPosition, IsAllowed | `PlayerRoles/PlayableScps/Scp106/Scp106HuntersAtlasAbility.cs:332` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `ChangingSubmersionStatus` / `Scp106ChangingSubmersionStatusEventArgs` (L17) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp106/Scp106SinkholeController.cs:212` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `ChangedSubmersionStatus` / `Scp106ChangedSubmersionStatusEventArgs` (L19) | —; — | `PlayerRoles/PlayableScps/Scp106/Scp106SinkholeController.cs:234` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `TeleportingPlayer` / `Scp106TeleportingPlayerEvent` (L21) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp106/Scp106Attack.cs:167` | scp106.rs / session/scp106.rs; TODO 15.0 |
| `TeleportedPlayer` / `Scp106TeleportedPlayerEvent` (L23) | —; — | `PlayerRoles/PlayableScps/Scp106/Scp106Attack.cs:175` | scp106.rs / session/scp106.rs; TODO 15.0 |

### Scp127Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `GainingExperience` / `Scp127GainingExperienceEventArgs` (L5) | ICancellableEvent; ExperienceGain, IsAllowed | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127TierManagerModule.cs:362` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |
| `GainExperience` / `Scp127GainExperienceEventArgs` (L7) | —; — | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127TierManagerModule.cs:369` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |
| `LevellingUp` / `Scp127LevellingUpEventArgs` (L9) | ICancellableEvent; IsAllowed | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127TierManagerModule.cs:375` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |
| `LevelUp` / `Scp127LevelUpEventArgs` (L11) | —; — | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127TierManagerModule.cs:395` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |
| `Talking` / `Scp127TalkingEventArgs` (L13) | ICancellableEvent; VoiceLine, Priority, IsAllowed | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127VoiceLineManagerModule.cs:273` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |
| `Talked` / `Scp127TalkedEventArgs` (L15) | —; — | `InventorySystem/Items/Firearms/Modules/Scp127/Scp127VoiceLineManagerModule.cs:301` | firearms/scp127.rs / firearms/scp127_voice.rs; TODO 15.0 |

### Scp173Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `BreakneckSpeedChanging` / `Scp173BreakneckSpeedChangingEventArgs` (L5) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173BreakneckSpeedsAbility.cs:58` | scp173.rs; TODO 15.0 |
| `BreakneckSpeedChanged` / `Scp173BreakneckSpeedChangedEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173BreakneckSpeedsAbility.cs:80` | scp173.rs; TODO 15.0 |
| `AddingObserver` / `Scp173AddingObserverEventArgs` (L9) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173ObserversTracker.cs:103` | scp173.rs; TODO 15.0 |
| `AddedObserver` / `Scp173AddedObserverEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173ObserversTracker.cs:109` | scp173.rs; TODO 15.0 |
| `RemovingObserver` / `Scp173RemovingObserverEventArgs` (L13) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173ObserversTracker.cs:117` | scp173.rs; TODO 15.0 |
| `RemovedObserver` / `Scp173RemovedObserverEventArgs` (L15) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173ObserversTracker.cs:123` | scp173.rs; TODO 15.0 |
| `CreatingTantrum` / `Scp173CreatingTantrumEventArgs` (L17) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173TantrumAbility.cs:69` | scp173.rs; TODO 15.0 |
| `CreatedTantrum` / `Scp173CreatedTantrumEventArgs` (L19) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173TantrumAbility.cs:86` | scp173.rs; TODO 15.0 |
| `PlayingSound` / `Scp173PlayingSoundEventArgs` (L21) | ICancellableEvent; SoundId, IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173AudioPlayer.cs:132` | scp173.rs; TODO 15.0 |
| `PlayedSound` / `Scp173PlayedSoundEventArgs` (L23) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173AudioPlayer.cs:147` | scp173.rs; TODO 15.0 |
| `Teleporting` **NEW** / `Scp173TeleportingEventArgs` (L25) | ICancellableEvent; Position, IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173TeleportAbility.cs:187` | scp173.rs; TODO 15.0 |
| `Teleported` **NEW** / `Scp173TeleportedEventArgs` (L27) | —; IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173TeleportAbility.cs:195` | scp173.rs; TODO 15.0 |
| `Snapping` **NEW** / `Scp173SnappingEventArgs` (L29) | —; Target, IsAllowed | `PlayerRoles/PlayableScps/Scp173/Scp173SnapAbility.cs:102` | scp173.rs; TODO 15.0 |
| `Snapped` **NEW** / `Scp173SnappedEventArgs` (L31) | —; — | `PlayerRoles/PlayableScps/Scp173/Scp173SnapAbility.cs:134` | scp173.rs; TODO 15.0 |

### Scp3114Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Disguising` / `Scp3114DisguisingEventArgs` (L5) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp3114/Scp3114Disguise.cs:110` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `Disguised` / `Scp3114DisguisedEventArgs` (L7) | —; — | `PlayerRoles/PlayableScps/Scp3114/Scp3114Disguise.cs:96` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `Revealing` / `Scp3114RevealingEventArgs` (L9) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp3114/Scp3114Reveal.cs:70`; `PlayerRoles/PlayableScps/Scp3114/Scp3114Identity.cs:125` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `Revealed` / `Scp3114RevealedEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp3114/Scp3114Reveal.cs:74`; `PlayerRoles/PlayableScps/Scp3114/Scp3114Identity.cs:130` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `StrangleStarting` / `Scp3114StrangleStartingEventArgs` (L13) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp3114/Scp3114Strangle.cs:138` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `StrangleStarted` / `Scp3114StrangleStartedEventArgs` (L15) | —; — | `PlayerRoles/PlayableScps/Scp3114/Scp3114Strangle.cs:158` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `StrangleAborting` / `Scp3114StrangleAbortingEventArgs` (L17) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp3114/Scp3114Strangle.cs:147` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `Dance` / `Scp3114StartedDanceEventArgs` (L19) | —; — | `PlayerRoles/PlayableScps/Scp3114/Scp3114Dance.cs:222` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `StartDancing` / `Scp3114StartingDanceEventArgs` (L21) | ICancellableEvent; DanceId, IsAllowed | `PlayerRoles/PlayableScps/Scp3114/Scp3114Dance.cs:214` | scp3114.rs / session/scp3114.rs; TODO 15.0 |
| `StrangleAborted` / `Scp3114StrangleAbortedEventArgs` (L23) | —; — | `PlayerRoles/PlayableScps/Scp3114/Scp3114Strangle.cs:162` | scp3114.rs / session/scp3114.rs; TODO 15.0 |

### Scp914Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Activating` / `Scp914ActivatingEventArgs` (L5) | ICancellableEvent; KnobSetting, IsAllowed | `Scp914/Scp914Controller.cs:129` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `Activated` / `Scp914ActivatedEventArgs` (L7) | —; — | `Scp914/Scp914Controller.cs:134` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `KnobChanging` / `Scp914KnobChangingEventArgs` (L9) | ICancellableEvent; KnobSetting, IsAllowed | `Scp914/Scp914Controller.cs:115` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `KnobChanged` / `Scp914KnobChangedEventArgs` (L11) | —; — | `Scp914/Scp914Controller.cs:122` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessingPickup` / `Scp914ProcessingPickupEventArgs` (L13) | ICancellableEvent; NewPosition, KnobSetting, IsAllowed | `Scp914/Scp914Upgrader.cs:127` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessedPickup` / `Scp914ProcessedPickupEventArgs` (L15) | —; — | `Scp914/Scp914Upgrader.cs:139` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessingPlayer` / `Scp914ProcessingPlayerEventArgs` (L17) | ICancellableEvent; NewPosition, KnobSetting, IsAllowed | `Scp914/Scp914Upgrader.cs:68` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessedPlayer` / `Scp914ProcessedPlayerEventArgs` (L19) | —; — | `Scp914/Scp914Upgrader.cs:115` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessingInventoryItem` / `Scp914ProcessingInventoryItemEventArgs` (L21) | ICancellableEvent; KnobSetting, IsAllowed | `Scp914/Scp914Upgrader.cs:96` | scp914.rs / session/scp914.rs; TODO 15.0 |
| `ProcessedInventoryItem` / `Scp914ProcessedInventoryItemEventArgs` (L23) | —; — | `Scp914/Scp914Upgrader.cs:109` | scp914.rs / session/scp914.rs; TODO 15.0 |

### Scp939Events

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Attacking` / `Scp939AttackingEventArgs` (L5) | ICancellableEvent; Target, Damage, IsAllowed | `PlayerRoles/PlayableScps/Scp939/Scp939ClawAbility.cs:70`; `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:250`; `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:284` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `Attacked` / `Scp939AttackedEventArgs` (L7) | —; Damage | `PlayerRoles/PlayableScps/Scp939/Scp939ClawAbility.cs:76`; `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:260`; `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:293` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `CreatingAmnesticCloud` / `Scp939CreatingAmnesticCloudEventArgs` (L9) | ICancellableEvent; IsAllowed | `PlayerRoles/PlayableScps/Scp939/Scp939AmnesticCloudAbility.cs:98` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `CreatedAmnesticCloud` / `Scp939CreatedAmnesticCloudEventArgs` (L11) | —; — | `PlayerRoles/PlayableScps/Scp939/Scp939AmnesticCloudAbility.cs:108` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `Lunging` / `Scp939LungingEventArgs` (L13) | ICancellableEvent; IsAllowed, LungeState | `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:93` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `Lunged` / `Scp939LungedEventArgs` (L15) | —; — | `PlayerRoles/PlayableScps/Scp939/Scp939LungeAbility.cs:105` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `Focused` **NEW** / `Scp939FocusedEventArgs` (L17) | —; — | `PlayerRoles/PlayableScps/Scp939/Scp939FocusAbility.cs:113` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `MimickingEnvironment` **NEW** / `Scp939MimickingEnvironmentEventArgs` (L19) | ICancellableEvent; SelectedSequence, CooldownTime, IsAllowed | `PlayerRoles/PlayableScps/Scp939/Mimicry/EnvironmentalMimicry.cs:79` | scp939.rs / session/scp939.rs; TODO 15.0 |
| `MimickedEnvironment` **NEW** / `Scp939MimickedEnvironmentEventArgs` (L21) | —; — | `PlayerRoles/PlayableScps/Scp939/Mimicry/EnvironmentalMimicry.cs:86` | scp939.rs / session/scp939.rs; TODO 15.0 |

### ScpEvents

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `HumeShieldBroken` **NEW** / `ScpHumeShieldBrokenEventArgs` (L5) | —; — | `PlayerRoles/PlayableScps/HumeShield/DynamicHumeShieldController.cs:132` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |

### ServerEvents

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `WaitingForPlayers` / `—` (L5) | —; — | `CharacterClassManager.cs:122` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `RoundRestarted` / `—` (L7) | —; — | `RoundRestarting/RoundRestart.cs:100` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `Shutdown` **NEW** / `—` (L9) | —; — | `Shutdown.cs:18` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `DeadmanSequenceActivated` **NEW** / `—` (L11) | —; — | `DeadmanSwitch.cs:97` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `DeadmanSequenceActivating` **NEW** / `DeadmanSequenceActivatingEventArgs` (L13) | ICancellableEvent; IsAllowed | `DeadmanSwitch.cs:85` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `RoundEndingConditionsCheck` / `RoundEndingConditionsCheckEventArgs` (L15) | —; CanEnd | `RoundSummary.cs:431` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `RoundEnding` / `RoundEndingEventArgs` (L17) | ICancellableEvent; IsAllowed, LeadingTeam | `RoundSummary.cs:459` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `RoundEnded` / `RoundEndedEventArgs` (L19) | —; ShowSummary | `RoundSummary.cs:470` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `RoundStarting` / `RoundStartingEventArgs` (L21) | ICancellableEvent; IsAllowed | `CharacterClassManager.cs:239` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `RoundStarted` / `—` (L23) | —; — | `CharacterClassManager.cs:227` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `BanIssuing` / `BanIssuingEventArgs` (L25) | ICancellableEvent; IsAllowed, BanType, BanDetails | `BanHandler.cs:73` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `BanIssued` / `BanIssuedEventArgs` (L27) | —; — | `BanHandler.cs:82` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `BanRevoking` / `BanRevokingEventArgs` (L29) | ICancellableEvent; IsAllowed | `BanHandler.cs:176` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `BanRevoked` / `BanRevokedEventArgs` (L31) | —; — | `BanHandler.cs:183` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `BanUpdating` / `BanUpdatingEventArgs` (L33) | ICancellableEvent; IsAllowed, BanType, BanDetails | `BanHandler.cs:88` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `BanUpdated` / `BanUpdatedEventArgs` (L35) | —; — | `BanHandler.cs:97` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `CommandExecuting` / `CommandExecutingEventArgs` (L37) | ICancellableEvent; IsAllowed, Sender, Command, Arguments | `RemoteAdmin/CommandProcessor.cs:103`; `RemoteAdmin/QueryProcessor.cs:418`; `GameCore/Console.cs:266` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `CommandExecuted` / `CommandExecutedEventArgs` (L39) | —; ExecutedSuccessfully, Response | `RemoteAdmin/CommandProcessor.cs:118`; `RemoteAdmin/CommandProcessor.cs:132`; `RemoteAdmin/QueryProcessor.cs:461`; `GameCore/Console.cs:296`; `GameCore/Console.cs:310` | sl-auth / slrusted/main.rs / admin; TODO 15.0 |
| `CassieQueuingScpTermination` / `CassieQueuingScpTerminationEventArgs` (L41) | ICancellableEvent; Announcement, SubtitleParts, IsAllowed | `Cassie/CassieScpTerminationAnnouncement.cs:141` | cassie.rs / announcements.rs / newbroadcast.rs; TODO 15.0 |
| `CassieQueuedScpTermination` / `CassieQueuedScpTerminationEventArgs` (L43) | —; — | `Cassie/CassieScpTerminationAnnouncement.cs:147` | cassie.rs / announcements.rs / newbroadcast.rs; TODO 15.0 |
| `WaveRespawning` / `WaveRespawningEventArgs` (L45) | ICancellableEvent; IsAllowed | `Respawning/Waves/WaveSpawner.cs:95` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `WaveRespawned` / `WaveRespawnedEventArgs` (L47) | —; — | `Respawning/Waves/WaveSpawner.cs:137` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `WaveTeamSelecting` / `WaveTeamSelectingEventArgs` (L49) | ICancellableEvent; Wave, IsAllowed | `Respawning/WaveManager.cs:86` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `WaveTeamSelected` / `WaveTeamSelectedEventArgs` (L51) | —; — | `Respawning/WaveManager.cs:92` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `LczDecontaminationAnnounced` / `LczDecontaminationAnnouncedEventArgs` (L53) | —; — | `LightContainmentZoneDecontamination/DecontaminationController.cs:477` | decontamination.rs / session/decontamination.rs; TODO 15.0 |
| `LczDecontaminationStarting` / `LczDecontaminationStartingEventArgs` (L55) | ICancellableEvent; IsAllowed | `LightContainmentZoneDecontamination/DecontaminationController.cs:361` | decontamination.rs / session/decontamination.rs; TODO 15.0 |
| `LczDecontaminationStarted` / `—` (L57) | —; — | `LightContainmentZoneDecontamination/DecontaminationController.cs:373` | decontamination.rs / session/decontamination.rs; TODO 15.0 |
| `MapGenerating` / `MapGeneratingEventArgs` (L59) | ICancellableEvent; Seed, IsAllowed | `MapGeneration/SeedSynchronizer.cs:76` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `MapGenerated` / `MapGeneratedEventArgs` (L61) | —; — | `MapGeneration/SeedSynchronizer.cs:107` | session/facility.rs / map.rs / objects.rs / session.rs; TODO 15.0 |
| `PickupCreated` / `PickupCreatedEventArgs` (L63) | —; — | не найден прямой вызов | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `PickupDestroyed` / `PickupDestroyedEventArgs` (L65) | —; — | не найден прямой вызов | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `SendingAdminChat` / `SendingAdminChatEventArgs` (L67) | ICancellableEvent; Message, IsAllowed | `RemoteAdmin/CommandProcessor.cs:52` | sl-net / slrusted/main.rs / owning subsystem; TODO 15.0 |
| `SentAdminChat` / `SentAdminChatEventArgs` (L69) | —; — | `RemoteAdmin/CommandProcessor.cs:77` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `ItemSpawning` / `ItemSpawningEventArgs` (L71) | ICancellableEvent; ItemType, IsAllowed | `MapGeneration/Distributors/ItemDistributor.cs:59` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ItemSpawned` / `ItemSpawnedEventArgs` (L73) | —; — | `MapGeneration/Distributors/ItemDistributor.cs:74` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `CassieAnnouncing` / `CassieAnnouncingEventArgs` (L75) | ICancellableEvent; Words, MakeHold, MakeNoise, CustomAnnouncement, CustomSubtitles, IsAllowed | не найден прямой вызов | cassie.rs / announcements.rs / newbroadcast.rs; TODO 15.0 |
| `CassieAnnounced` / `CassieAnnouncedEventArgs` (L77) | —; — | не найден прямой вызов | cassie.rs / announcements.rs / newbroadcast.rs; TODO 15.0 |
| `ProjectileExploding` / `ProjectileExplodingEventArgs` (L79) | ICancellableEvent; Player, Position, IsAllowed | `InventorySystem/Items/ThrowableProjectiles/TimeGrenade.cs:48` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ProjectileExploded` / `ProjectileExplodedEventArgs` (L81) | —; — | `InventorySystem/Items/ThrowableProjectiles/Scp2176Projectile.cs:85`; `InventorySystem/Items/ThrowableProjectiles/ExplosionGrenade.cs:94`; `InventorySystem/Items/ThrowableProjectiles/FlashbangGrenade.cs:76`; `InventorySystem/Items/ThrowableProjectiles/Scp018Projectile.cs:187` | inventory.rs / pickups.rs / session.rs; TODO 15.0 |
| `ExplosionSpawning` / `ExplosionSpawningEventArgs` (L83) | ICancellableEvent; Player, Position, Settings, ExplosionType, DestroyDoors, IsAllowed | `InventorySystem/Items/ThrowableProjectiles/ExplosionGrenade.cs:102` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `ExplosionSpawned` / `ExplosionSpawnedEventArgs` (L85) | —; — | `InventorySystem/Items/ThrowableProjectiles/ExplosionGrenade.cs:162` | session.rs / roles.rs / respawn.rs / round_end.rs; TODO 15.0 |
| `GeneratorActivating` / `GeneratorActivatingEventArgs` (L87) | ICancellableEvent; IsAllowed | `MapGeneration/Distributors/Scp079Generator.cs:652` | generators.rs / session.rs; TODO 15.0 |
| `GeneratorActivated` / `GeneratorActivatedEventArgs` (L89) | —; — | `MapGeneration/Distributors/Scp079Generator.cs:658` | generators.rs / session.rs; TODO 15.0 |
| `ElevatorSequenceChanged` / `ElevatorSequenceChangedEventArgs` (L91) | —; — | `Interactables/Interobjects/ElevatorChamber.cs:378`; `Interactables/Interobjects/ElevatorChamber.cs:420` | elevators.rs / session.rs; TODO 15.0 |
| `ModifyingFactionInfluence` **NEW** / `ModifyingFactionInfluenceEventArgs` (L93) | ICancellableEvent; Faction, Influence, IsAllowed | `Respawning/FactionInfluenceManager.cs:44` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `ModifiedFactionInfluence` **NEW** / `ModifiedFactionInfluenceEventArgs` (L95) | —; — | `Respawning/FactionInfluenceManager.cs:58` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `AchievingMilestone` **NEW** / `AchievingMilestoneEventArgs` (L97) | ICancellableEvent; IsAllowed | `Respawning/RespawnTokensManager.cs:109` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `AchievedMilestone` **NEW** / `AchievedMilestoneEventArgs` (L99) | —; — | `Respawning/RespawnTokensManager.cs:113` | Owner subsystem — locate at implementation gate; TODO 15.0 |
| `BlastDoorChanging` **NEW** / `BlastDoorChangingEventArgs` (L101) | ICancellableEvent; NewState, IsAllowed | `BlastDoor.cs:54` | doors.rs / session/facility.rs; TODO 15.0 |
| `BlastDoorChanged` **NEW** / `BlastDoorChangedEventArgs` (L103) | —; — | `BlastDoor.cs:63` | doors.rs / session/facility.rs; TODO 15.0 |
| `RoomLightChanged` **NEW** / `RoomLightChangedEventArgs` (L105) | —; — | `RoomLightController.cs:200` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `RoomColorChanged` **NEW** / `RoomColorChangedEventArgs` (L107) | —; — | `RoomLightController.cs:206` | session/movement.rs / motor.rs / session.rs; TODO 15.0 |
| `DoorLockChanged` **NEW** / `DoorLockChangedEventArgs` (L109) | —; — | `Interactables/Interobjects/DoorUtils/DoorVariant.cs:332` | doors.rs / session/facility.rs; TODO 15.0 |
| `DoorRepairing` **NEW** / `DoorRepairingEventArgs` (L111) | ICancellableEvent; RemainingHealth, IsAllowed | `Interactables/Interobjects/BreakableDoor.cs:194` | doors.rs / session/facility.rs; TODO 15.0 |
| `DoorRepaired` **NEW** / `DoorRepairedEventArgs` (L113) | —; — | `Interactables/Interobjects/BreakableDoor.cs:202` | doors.rs / session/facility.rs; TODO 15.0 |
| `DoorDamaging` **NEW** / `DoorDamagingEventArgs` (L115) | ICancellableEvent; Damage, DamageType, IsAllowed | `Interactables/Interobjects/BreakableDoor.cs:158` | doors.rs / session/facility.rs; TODO 15.0 |
| `DoorDamaged` **NEW** / `DoorDamagedEventArgs` (L117) | —; — | `Interactables/Interobjects/BreakableDoor.cs:166` | session.rs / damage.rs / stats.rs / session/hitreg.rs; TODO 15.0 |
| `CheckpointDoorSequenceChanging` **NEW** / `CheckpointDoorSequenceChangingEventArgs` (L119) | ICancellableEvent; NewSequence, IsAllowed | `Interactables/Interobjects/CheckpointDoor.cs:61` | doors.rs / session/facility.rs; TODO 15.0 |
| `CheckpointDoorSequenceChanged` **NEW** / `CheckpointDoorSequenceChangedEventArgs` (L121) | —; — | `Interactables/Interobjects/CheckpointDoor.cs:69` | doors.rs / session/facility.rs; TODO 15.0 |
| `PluginsEnabled` **NEW** / `—` (L123) | —; — | не найден прямой вызов | Owner subsystem — locate at implementation gate; TODO 15.0 |

### WarheadEvents

| Событие / аргументы | Cancellable / прямые setters | Native call sites 14.2.8 | Направление Rust / статус |
|---|---|---|---|
| `Starting` / `WarheadStartingEventArgs` (L5) | ICancellableEvent; IsAutomatic, SuppressSubtitles, WarheadState, Player, IsAllowed | `AlphaWarheadController.cs:324` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `Started` / `WarheadStartedEventArgs` (L7) | —; — | `AlphaWarheadController.cs:348` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `Stopping` / `WarheadStoppingEventArgs` (L9) | ICancellableEvent; WarheadState, IsAllowed, Player | `AlphaWarheadController.cs:370` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `Stopped` / `WarheadStoppedEventArgs` (L11) | —; — | `AlphaWarheadController.cs:402` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `Detonating` / `WarheadDetonatingEventArgs` (L13) | ICancellableEvent; IsAllowed, Player | `AlphaWarheadController.cs:410` | session/warhead.rs / warhead.rs; TODO 15.0 |
| `Detonated` / `WarheadDetonatedEventArgs` (L15) | —; — | `AlphaWarheadController.cs:456` | session/warhead.rs / warhead.rs; TODO 15.0 |

## Приложение B. Реестр EXILED — события и патчи

**292** свойств `public static Event[<T>]` в верхнеуровневых Handlers (регулярное выражение, не компилятор); **320** C# файлов в `Exiled.Events/Patches`, из них 240 Events, 52 Generic, 28 Fixes. Отдельно 1 файл в CustomItems/Patches. Один файл может содержать несколько патчей или вспомогательный код. Полная пофайловая инвентаризация ниже; не заявляет семантическую эквивалентность каждого патча.

### EXILED Handlers.Cassie

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `SendingCassieMessage` (L23) | `SendingCassieMessageEventArgs` (IDeniableEvent; Words, MakeHold, MakeNoise, IsAllowed, IsCustomAnnouncement, SubtitleSource) | cassie.rs / announcements.rs / newbroadcast.rs |

### EXILED Handlers.Item

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `ChangingAmmo` (L24) | `ChangingAmmoEventArgs` (IDeniableEvent; NewAmmo, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `ChangingAttachments` (L29) | `ChangingAttachmentsEventArgs` (IDeniableEvent; NewAttachmentIdentifiers, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `ReceivingPreference` (L34) | `ReceivingPreferenceEventArgs` (IDeniableEvent; NewAttachmentIdentifiers, IsAllowed) | sl-net / slrusted/main.rs / owning subsystem |
| `KeycardInteracting` (L40) | `KeycardInteractingEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `Swinging` (L45) | `SwingingEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `ChargingJailbird` (L50) | `ChargingJailbirdEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `JailbirdChargeComplete` (L55) | `JailbirdChargeCompleteEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `UsingRadioPickupBattery` (L60) | `UsingRadioPickupBatteryEventArgs` (IDeniableEvent; IsAllowed, Drain) | inventory.rs / pickups.rs / session.rs |
| `ChangingMicroHIDPickupState` (L65) | `ChangingMicroHIDPickupStateEventArgs` (IDeniableEvent; NewPhase, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `InspectingItem` (L70) | `InspectingItemEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `InspectedItem` (L75) | `InspectedItemEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `DisruptorFiring` (L81) | `DisruptorFiringEventArgs` (IDeniableEvent; IsAllowed, Attacker) | firearms / inventory.rs / session/firearms.rs |
| `JailbirdChangingWearState` (L86) | `JailbirdChangingWearStateEventArgs` (IDeniableEvent; NewWearState, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `JailbirdChangedWearState` (L91) | `JailbirdChangedWearStateEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `Punching` (L96) | `PunchingEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `Cackling` (L101) | `CacklingEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |

### EXILED Handlers.Map

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `PlacingBulletHole` (L27) | `PlacingBulletHoleEventArgs` (IDeniableEvent; Position, Rotation, IsAllowed) | Owner subsystem — locate at implementation gate |
| `AnnouncingDecontamination` (L32) | `AnnouncingDecontaminationEventArgs` (—; —) | decontamination.rs / session/decontamination.rs |
| `AnnouncingScpTermination` (L37) | `AnnouncingScpTerminationEventArgs` (IDeniableEvent; TerminationCause, DamageHandler, IsAllowed) | cassie.rs / announcements.rs / newbroadcast.rs |
| `AnnouncingNtfEntrance` (L42) | `AnnouncingNtfEntranceEventArgs` (IDeniableEvent; ScpsLeft, UnitName, UnitNumber, IsAllowed) | cassie.rs / announcements.rs / newbroadcast.rs |
| `AnnouncingChaosEntrance` (L47) | `AnnouncingChaosEntranceEventArgs` (IDeniableEvent; IsAllowed) | cassie.rs / announcements.rs / newbroadcast.rs |
| `GeneratorActivating` (L52) | `GeneratorActivatingEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `Decontaminating` (L57) | `DecontaminatingEventArgs` (IDeniableEvent; IsAllowed) | decontamination.rs / session/decontamination.rs |
| `ElevatorSequencesUpdated` (L62) | `ElevatorSequencesUpdatedEventArgs` (—; —) | elevators.rs / session.rs |
| `ExplodingGrenade` (L67) | `ExplodingGrenadeEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `SpawningItem` (L72) | `SpawningItemEventArgs` (IDeniableEvent; ShouldInitiallySpawn, TriggerDoor, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `FillingLocker` (L77) | `FillingLockerEventArgs` (IDeniableEvent; IsAllowed) | lockers.rs / session.rs |
| `Generated` (L82) | `—` (external/inspect) | session/facility.rs / map.rs / objects.rs / session.rs |
| `ChangingIntoGrenade` (L87) | `ChangingIntoGrenadeEventArgs` (IDeniableEvent; Type, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `ChangedIntoGrenade` (L92) | `ChangedIntoGrenadeEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `TurningOffLights` (L97) | `TurningOffLightsEventArgs` (IDeniableEvent; Duration, IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `PickupAdded` (L102) | `PickupAddedEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `PickupDestroyed` (L107) | `PickupDestroyedEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `SpawningRoomConnector` (L112) | `SpawningRoomConnectorEventArgs` (IDeniableEvent; ConnectorType, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `SpawningTeamVehicle` (L117) | `SpawningTeamVehicleEventArgs` (IDeniableEvent; Team, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `Scp244Spawning` (L122) | `Scp244SpawningEventArgs` (IDeniableEvent; IsAllowed) | scp244.rs / scp244 / session/scp244.rs |
| `PlacingPickupIntoPocketDimension` (L127) | `PlacingPickupIntoPocketDimensionEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `Generating` (L132) | `GeneratingEventArgs` (IDeniableEvent; TargetLczLayout, TargetHczLayout, TargetEzLayout, Seed, IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `SpawningGrenadeEffect` (L137) | `SpawningGrenadeEffectEventArgs` (IDeniableEvent; Position, IsAllowed) | inventory.rs / pickups.rs / session.rs |

### EXILED Handlers.Player

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Hit` (L33) | `HitEventArgs` (—; —) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `ShowingHitMarker` (L38) | `ShowingHitMarkerEventArgs` (IDeniableEvent; Size, ShouldPlayAudio, HitmarkerType, IsAllowed) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `PreAuthenticating` (L43) | `PreAuthenticatingEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `ReservedSlot` (L48) | `ReservedSlotsCheckEventArgs` (IDeniableEvent; IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `Kicking` (L53) | `KickingEventArgs` (IDeniableEvent; Reason) | sl-auth / slrusted/main.rs / admin |
| `Kicked` (L58) | `KickedEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `Banning` (L63) | `BanningEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `Banned` (L68) | `BannedEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `ChangingDangerState` (L73) | `ChangingDangerStateEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `EarningAchievement` (L81) | `EarningAchievementEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `UsingItem` (L90) | `UsingItemEventArgs` (IDeniableEvent; Cooldown, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `UsingItemCompleted` (L95) | `UsingItemCompletedEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `UsedItem` (L104) | `UsedItemEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `ConsumingItem` (L109) | `ConsumingItemEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `CancellingItemUse` (L114) | `CancellingItemUseEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `CancelledItemUse` (L119) | `CancelledItemUseEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `ChangedRatio` (L124) | `ChangedRatioEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `Interacted` (L129) | `InteractedEventArgs` (—; —) | session/facility.rs / map.rs / objects.rs / session.rs |
| `SavingByAntiScp207` (L134) | `SavingByAntiScp207EventArgs` (IDeniableEvent; DeathSaveHealth, IsAllowed) | session/cola.rs / effects.rs |
| `SpawningRagdoll` (L139) | `SpawningRagdollEventArgs` (IDeniableEvent; RagdollScale, Info, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `SpawnedRagdoll` (L144) | `SpawnedRagdollEventArgs` (—; —) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `ActivatingWarheadPanel` (L149) | `ActivatingWarheadPanelEventArgs` (IDeniableEvent; IsAllowed) | session/warhead.rs / warhead.rs |
| `ActivatingWorkstation` (L154) | `ActivatingWorkstationEventArgs` (IDeniableEvent; NewStatus, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `DeactivatingWorkstation` (L159) | `DeactivatingWorkstationEventArgs` (IDeniableEvent; NewStatus, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `Joined` (L164) | `JoinedEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `Verified` (L169) | `VerifiedEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `Left` (L174) | `LeftEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `Destroying` (L179) | `DestroyingEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `Hurting` (L184) | `HurtingEventArgs` (IDeniableEvent; DamageHandler, IsAllowed) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Hurt` (L189) | `HurtEventArgs` (—; HandlerOutput, DamageHandler) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Healing` (L194) | `HealingEventArgs` (IDeniableEvent; Amount, IsAllowed) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Healed` (L199) | `HealedEventArgs` (—; —) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Dying` (L204) | `DyingEventArgs` (IDeniableEvent; DamageHandler, IsAllowed) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Died` (L209) | `DiedEventArgs` (—; DamageHandler) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `ChangingRole` (L215) | `ChangingRoleEventArgs` (IDeniableEvent; Reason, SpawnFlags, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `ThrownProjectile` (L220) | `ThrownProjectileEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `ThrowingRequest` (L225) | `ThrowingRequestEventArgs` (—; Throwable, RequestType) | inventory.rs / pickups.rs / session.rs |
| `DroppingItem` (L230) | `DroppingItemEventArgs` (IDeniableEvent; IsThrown) | inventory.rs / pickups.rs / session.rs |
| `DroppedItem` (L235) | `DroppedItemEventArgs` (—; WasThrown) | inventory.rs / pickups.rs / session.rs |
| `DroppingNothing` (L240) | `DroppingNothingEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `PlayingAudioLog` (L245) | `PlayingAudioLogEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `PickingUpItem` (L250) | `PickingUpItemEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `Handcuffing` (L255) | `HandcuffingEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `RemovingHandcuffs` (L260) | `RemovingHandcuffsEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `RemovedHandcuffs` (L265) | `RemovedHandcuffsEventArgs` (—; —) | session/movement.rs / motor.rs / session.rs |
| `Escaping` (L270) | `EscapingEventArgs` (IDeniableEvent; NewRole, IsAllowed) | Owner subsystem — locate at implementation gate |
| `Escaped` (L275) | `EscapedEventArgs` (—; —) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `IntercomSpeaking` (L280) | `IntercomSpeakingEventArgs` (IDeniableEvent; IsAllowed) | voice.rs / session/intercom.rs / sl-voice |
| `Shot` (L285) | `ShotEventArgs` (—; CanHurt, CanSpawnImpactEffects) | Owner subsystem — locate at implementation gate |
| `Shooting` (L290) | `ShootingEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `SendingGunSound` (L295) | `SendingGunSoundEventArgs` (IDeniableEvent; AudioIndex, MixerChannel, Range, Pitch, SendingPosition, IsAllowed) | sl-net / slrusted/main.rs / owning subsystem |
| `ReceivingGunSound` (L300) | `ReceivingGunSoundEventArgs` (IDeniableEvent; AudioIndex, MixerChannel, Range, Pitch, SenderPosition, IsAllowed) | sl-net / slrusted/main.rs / owning subsystem |
| `EnteringPocketDimension` (L305) | `EnteringPocketDimensionEventArgs` (IDeniableEvent; IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `EscapingPocketDimension` (L310) | `EscapingPocketDimensionEventArgs` (IDeniableEvent; TeleportPosition, IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `FailingEscapePocketDimension` (L315) | `FailingEscapePocketDimensionEventArgs` (IDeniableEvent; IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `EnteringKillerCollision` (L320) | `EnteringKillerCollisionEventArgs` (IDeniableEvent; IsAllowed) | session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `ReloadingWeapon` (L325) | `ReloadingWeaponEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedWeapon` (L330) | `ReloadedWeaponEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `Spawning` (L335) | `SpawningEventArgs` (—; Position, HorizontalRotation) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `Spawned` (L340) | `SpawnedEventArgs` (—; —) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `ChangedItem` (L345) | `ChangedItemEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `ChangingItem` (L350) | `ChangingItemEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `ChangingGroup` (L355) | `ChangingGroupEventArgs` (IDeniableEvent; NewGroup, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `InteractingDoor` (L361) | `InteractingDoorEventArgs` (IDeniableEvent; CanInteract, IsAllowed, Door) | doors.rs / session/facility.rs |
| `InteractingElevator` (L366) | `InteractingElevatorEventArgs` (IDeniableEvent; IsAllowed) | elevators.rs / session.rs |
| `InteractingLocker` (L371) | `InteractingLockerEventArgs` (IDeniableEvent; IsAllowed) | lockers.rs / session.rs |
| `TriggeringTesla` (L376) | `TriggeringTeslaEventArgs` (IDeniableEvent; IsInHurtingRange, IsInIdleRange, IsTriggerable, IsAllowed, DisableTesla) | tesla.rs / session/tesla.rs |
| `UnlockingGenerator` (L381) | `UnlockingGeneratorEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `OpeningGenerator` (L386) | `OpeningGeneratorEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `ClosingGenerator` (L391) | `ClosingGeneratorEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `ActivatingGenerator` (L396) | `ActivatingGeneratorEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `StoppingGenerator` (L401) | `StoppingGeneratorEventArgs` (IDeniableEvent; IsAllowed) | generators.rs / session.rs |
| `ReceivingEffect` (L406) | `ReceivingEffectEventArgs` (IDeniableEvent; Duration, Intensity, IsAllowed) | effects.rs / session.rs |
| `IssuingMute` (L411) | `IssuingMuteEventArgs` (IDeniableEvent; IsIntercom, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `RevokingMute` (L416) | `RevokingMuteEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `UsingRadioBattery` (L421) | `UsingRadioBatteryEventArgs` (IDeniableEvent; Drain, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `ChangingRadioPreset` (L426) | `ChangingRadioPresetEventArgs` (IDeniableEvent; NewValue, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `ChangingMicroHIDState` (L431) | `ChangingMicroHIDStateEventArgs` (IDeniableEvent; NewPhase, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `UsingMicroHIDEnergy` (L436) | `UsingMicroHIDEnergyEventArgs` (IDeniableEvent; Drain, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `DroppingAmmo` (L441) | `DroppingAmmoEventArgs` (IDeniableEvent; Amount) | firearms / inventory.rs / session/firearms.rs |
| `DroppedAmmo` (L446) | `DroppedAmmoEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `InteractingShootingTarget` (L451) | `InteractingShootingTargetEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `DamagingShootingTarget` (L456) | `DamagingShootingTargetEventArgs` (IDeniableEvent; Amount, Distance, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `FlippingCoin` (L461) | `FlippingCoinEventArgs` (IDeniableEvent; IsTails, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `TogglingFlashlight` (L466) | `TogglingFlashlightEventArgs` (IDeniableEvent; NewState) | session/facility.rs / map.rs / objects.rs / session.rs |
| `UnloadingWeapon` (L471) | `UnloadingWeaponEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `UnloadedWeapon` (L476) | `UnloadedWeaponEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `AimingDownSight` (L481) | `AimingDownSightEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `TogglingWeaponFlashlight` (L486) | `TogglingWeaponFlashlightEventArgs` (IDeniableEvent; NewState, IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `DryfiringWeapon` (L491) | `DryfiringWeaponEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `VoiceChatting` (L496) | `VoiceChattingEventArgs` (IDeniableEvent; VoiceMessage, IsAllowed) | voice.rs / session/intercom.rs / sl-voice |
| `ReceivingVoiceMessage` (L501) | `ReceivingVoiceMessageEventArgs` (IDeniableEvent; VoiceMessage, IsAllowed) | voice.rs / session/intercom.rs / sl-voice |
| `MakingNoise` (L506) | `MakingNoiseEventArgs` (IDeniableEvent; Distance, IsAllowed) | Owner subsystem — locate at implementation gate |
| `Jumping` (L511) | `JumpingEventArgs` (IDeniableEvent; Direction, IsAllowed) | session/movement.rs / motor.rs / session.rs |
| `Landing` (L516) | `LandingEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `Transmitting` (L521) | `TransmittingEventArgs` (IDeniableEvent; VoiceMessage, IsAllowed) | Owner subsystem — locate at implementation gate |
| `ChangingMoveState` (L526) | `ChangingMoveStateEventArgs` (—; —) | session/movement.rs / motor.rs / session.rs |
| `ChangingSpectatedPlayer` (L531) | `ChangingSpectatedPlayerEventArgs` (—; —) | session/movement.rs / motor.rs / session.rs |
| `RoomChanged` (L536) | `RoomChangedEventArgs` (—; —) | session/movement.rs / motor.rs / session.rs |
| `ZoneChanged` (L541) | `ZoneChangedEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `TogglingNoClip` (L546) | `TogglingNoClipEventArgs` (IDeniableEvent; IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `TogglingOverwatch` (L551) | `TogglingOverwatchEventArgs` (IDeniableEvent; IsEnabled, IsAllowed) | Owner subsystem — locate at implementation gate |
| `TogglingRadio` (L556) | `TogglingRadioEventArgs` (IDeniableEvent; IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `SearchingPickup` (L561) | `SearchingPickupEventArgs` (IDeniableEvent; SearchSession, SearchCompletor, SearchTime, IsAllowed) | inventory.rs / pickups.rs / session.rs |
| `SendingAdminChatMessage` (L566) | `SendingAdminChatMessageEventsArgs` (IDeniableEvent; IsAllowed, Message) | sl-net / slrusted/main.rs / owning subsystem |
| `DamagingWindow` (L571) | `DamagingWindowEventArgs` (IDeniableEvent; Handler, IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `DamagingDoor` (L576) | `DamagingDoorEventArgs` (IDeniableEvent; Damage, IsAllowed) | doors.rs / session/facility.rs |
| `ItemAdded` (L581) | `ItemAddedEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `ItemRemoved` (L586) | `ItemRemovedEventArgs` (—; —) | inventory.rs / pickups.rs / session.rs |
| `EnteringEnvironmentalHazard` (L591) | `EnteringEnvironmentalHazardEventArgs` (IDeniableEvent; IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `StayingOnEnvironmentalHazard` (L596) | `StayingOnEnvironmentalHazardEventArgs` (—; —) | session/facility.rs / map.rs / objects.rs / session.rs |
| `ExitingEnvironmentalHazard` (L601) | `ExitingEnvironmentalHazardEventArgs` (IDeniableEvent; IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `ChangingNickname` (L606) | `ChangingNicknameEventArgs` (IDeniableEvent; NewName, IsAllowed) | Owner subsystem — locate at implementation gate |
| `SendingValidCommand` (L611) | `SendingValidCommandEventArgs` (IDeniableEvent; IsAllowed, Response) | sl-auth / slrusted/main.rs / admin |
| `SentValidCommand` (L616) | `SentValidCommandEventArgs` (—; —) | sl-auth / slrusted/main.rs / admin |
| `ChangingEmotion` (L621) | `ChangingEmotionEventArgs` (IDeniableEvent; IsAllowed, NewEmotionPresetType) | Owner subsystem — locate at implementation gate |
| `ChangedEmotion` (L626) | `ChangedEmotionEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `RotatingRevolver` (L631) | `RotatingRevolverEventArgs` (—; Rotations) | Owner subsystem — locate at implementation gate |
| `ChangingDisruptorMode` (L636) | `ChangingDisruptorModeEventArgs` (—; —) | firearms / inventory.rs / session/firearms.rs |
| `ExplodingMicroHID` (L641) | `ExplodingMicroHIDEventArgs` (IDeniableEvent; IsAllowed) | firearms / inventory.rs / session/firearms.rs |
| `MicroHIDOpeningDoor` (L646) | `MicroHIDOpeningDoorEventArgs` (IDeniableEvent; IsAllowed) | doors.rs / session/facility.rs |
| `DrinkingCoffee` (L652) | `DrinkingCoffeeEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `InteractingEmergencyButton` (L657) | `InteractingEmergencyButtonEventArgs` (IDeniableEvent; IsAllowed) | session/facility.rs / map.rs / objects.rs / session.rs |
| `Scp1576TransmissionEnded` (L662) | `Scp1576TransmissionEndedEventArgs` (—; —) | Owner subsystem — locate at implementation gate |
| `ChangingWearables` (L667) | `ChangingWearablesEventArgs` (IDeniableEvent; NewWearables, IsAllowed) | inventory.rs / pickups.rs / session.rs |

### EXILED Handlers.Scp049

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `FinishingRecall` (L23) | `FinishingRecallEventArgs` (IDeniableEvent; IsAllowed) | scp049.rs / session/scp049.rs |
| `StartingRecall` (L28) | `StartingRecallEventArgs` (IDeniableEvent; IsAllowed) | scp049.rs / session/scp049.rs |
| `ActivatingSense` (L33) | `ActivatingSenseEventArgs` (IDeniableEvent; Target, FailedCooldown, Duration, IsAllowed) | scp049.rs / session/scp049.rs |
| `FinishingSense` (L38) | `FinishingSenseEventArgs` (IDeniableEvent; CooldownTime, IsAllowed) | scp049.rs / session/scp049.rs |
| `SendingCall` (L43) | `SendingCallEventArgs` (IDeniableEvent; Duration, IsAllowed) | scp049.rs / session/scp049.rs |
| `Attacking` (L48) | `AttackingEventArgs` (IDeniableEvent; IsAllowed) | scp049.rs / session/scp049.rs |

### EXILED Handlers.Scp0492

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `TriggeringBloodlust` (L23) | `TriggeringBloodlustEventArgs` (IDeniableEvent; IsAllowed) | scp0492.rs / session/scp0492.rs |
| `ConsumedCorpse` (L28) | `ConsumedCorpseEventArgs` (—; ConsumeHeal) | scp0492.rs / session/scp0492.rs |
| `ConsumingCorpse` (L33) | `ConsumingCorpseEventArgs` (IDeniableEvent; ErrorCode) | scp0492.rs / session/scp0492.rs |

### EXILED Handlers.Scp079

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `ChangingCamera` (L23) | `ChangingCameraEventArgs` (IDeniableEvent; AuxiliaryPowerCost, Camera, IsAllowed) | scp079 / session/scp079.rs |
| `GainingExperience` (L28) | `GainingExperienceEventArgs` (IDeniableEvent; RoleType, GainType, Amount, IsAllowed) | scp079 / session/scp079.rs |
| `GainingLevel` (L33) | `GainingLevelEventArgs` (IDeniableEvent; NewLevel, IsAllowed) | scp079 / session/scp079.rs |
| `InteractingTesla` (L38) | `InteractingTeslaEventArgs` (IDeniableEvent; AuxiliaryPowerCost, IsAllowed) | scp079 / session/scp079.rs |
| `TriggeringDoor` (L43) | `TriggeringDoorEventArgs` (IDeniableEvent; IsAllowed, Door, AuxiliaryPowerCost) | scp079 / session/scp079.rs |
| `ElevatorTeleporting` (L48) | `ElevatorTeleportingEventArgs` (IDeniableEvent; AuxiliaryPowerCost, IsAllowed) | scp079 / session/scp079.rs |
| `LockingDown` (L53) | `LockingDownEventArgs` (IDeniableEvent; AuxiliaryPowerCost, IsAllowed) | scp079 / session/scp079.rs |
| `ChangingSpeakerStatus` (L58) | `ChangingSpeakerStatusEventArgs` (IDeniableEvent; IsAllowed) | scp079 / session/scp079.rs |
| `Recontaining` (L63) | `RecontainingEventArgs` (IDeniableEvent; IsAllowed) | scp079 / session/scp079.rs |
| `Recontained` (L68) | `RecontainedEventArgs` (—; —) | scp079 / session/scp079.rs |
| `Pinging` (L73) | `PingingEventArgs` (IDeniableEvent; IsAllowed, AuxiliaryPowerCost, Type, Position) | scp079 / session/scp079.rs |
| `RoomBlackout` (L78) | `RoomBlackoutEventArgs` (IDeniableEvent; BlackoutDuration, AuxiliaryPowerCost, Cooldown, IsAllowed) | scp079 / session/scp079.rs |
| `ZoneBlackout` (L83) | `ZoneBlackoutEventArgs` (IDeniableEvent; AuxiliaryPowerCost, BlackoutDuration, Cooldown, IsAllowed) | scp079 / session/scp079.rs |
| `LosingSignal` (L88) | `LosingSignalEventArgs` (IDeniableEvent; IsAllowed) | scp079 / session/scp079.rs |
| `LostSignal` (L93) | `LostSignalEventArgs` (—; —) | scp079 / session/scp079.rs |

### EXILED Handlers.Scp096

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Enraging` (L23) | `EnragingEventArgs` (IDeniableEvent; InitialDuration, IsAllowed) | scp096.rs / session/scp096.rs |
| `CalmingDown` (L28) | `CalmingDownEventArgs` (IDeniableEvent; ShouldClearEnragedTimeLeft, IsAllowed) | scp096.rs / session/scp096.rs |
| `AddingTarget` (L33) | `AddingTargetEventArgs` (IDeniableEvent; IsAllowed) | scp096.rs / session/scp096.rs |
| `RemovingTarget` (L38) | `RemovingTargetEventArgs` (IDeniableEvent; IsAllowed) | scp096.rs / session/scp096.rs |
| `StartPryingGate` (L43) | `StartPryingGateEventArgs` (IDeniableEvent; IsAllowed) | scp096.rs / session/scp096.rs |
| `Charging` (L48) | `ChargingEventArgs` (IDeniableEvent; IsAllowed) | scp096.rs / session/scp096.rs |
| `TryingNotToCry` (L53) | `TryingNotToCryEventArgs` (IDeniableEvent; IsAllowed) | scp096.rs / session/scp096.rs |

### EXILED Handlers.Scp106

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Attacking` (L23) | `AttackingEventArgs` (IDeniableEvent; IsAllowed) | scp106.rs / session/scp106.rs |
| `Teleporting` (L28) | `TeleportingEventArgs` (IDeniableEvent; Position, IsAllowed) | scp106.rs / session/scp106.rs |
| `Stalking` (L33) | `StalkingEventArgs` (IDeniableEvent; MinimumVigor, IsAllowed) | scp106.rs / session/scp106.rs |
| `ExitStalking` (L38) | `ExitStalkingEventArgs` (IDeniableEvent; IsAllowed) | scp106.rs / session/scp106.rs |

### EXILED Handlers.Scp127

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Talking` (L23) | `TalkingEventArgs` (IDeniableEvent; IsAllowed, VoiceLine, Priority) | firearms/scp127.rs / firearms/scp127_voice.rs |
| `Talked` (L28) | `TalkedEventArgs` (—; —) | firearms/scp127.rs / firearms/scp127_voice.rs |
| `GainingExperience` (L33) | `GainingExperienceEventArgs` (IDeniableEvent; IsAllowed, Experience) | firearms/scp127.rs / firearms/scp127_voice.rs |
| `GainedExperience` (L38) | `GainedExperienceEventArgs` (—; —) | firearms/scp127.rs / firearms/scp127_voice.rs |

### EXILED Handlers.Scp1344

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `ChangingStatus` (L23) | `ChangingStatusEventArgs` (IDeniableEvent; Scp1344StatusNew, IsAllowed) | session/scp1344.rs |
| `ChangedStatus` (L28) | `ChangedStatusEventArgs` (IDeniableEvent; IsAllowed) | session/scp1344.rs |
| `TryingDeactivating` (L33) | `TryingDeactivatingEventArgs` (IDeniableEvent; IsAllowed) | session/scp1344.rs |
| `Deactivating` (L38) | `DeactivatingEventArgs` (IDeniableEvent; NewStatus, IsAllowed) | session/scp1344.rs |
| `Deactivated` (L43) | `DeactivatedEventArgs` (—; —) | session/scp1344.rs |

### EXILED Handlers.Scp1507

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `AttackingDoor` (L26) | `AttackingDoorEventArgs` (IDeniableEvent; IsAllowed) | scp1507.rs / session/scp1507.rs |
| `Screaming` (L31) | `ScreamingEventArgs` (IDeniableEvent; IsAllowed) | scp1507.rs / session/scp1507.rs |
| `SpawningFlamingos` (L36) | `SpawningFlamingosEventArgs` (IDeniableEvent; Player, SpawnablePlayers, IsAllowed) | scp1507.rs / session/scp1507.rs |
| `UsingTape` (L41) | `UsingTapeEventArgs` (IDeniableEvent; IsAllowed) | scp1507.rs / session/scp1507.rs |

### EXILED Handlers.Scp1509

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Resurrecting` (L22) | `ResurrectingEventArgs` (IDeniableEvent; NewRole, IsAllowed) | scp1509.rs / session/scp1509.rs |
| `TriggeringAttack` (L27) | `TriggeringAttackEventArgs` (IDeniableEvent; IsAllowed) | scp1509.rs / session/scp1509.rs |

### EXILED Handlers.Scp173

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Blinking` (L23) | `BlinkingEventArgs` (IDeniableEvent; BlinkPosition, BlinkCooldown, IsAllowed) | scp173.rs |
| `BlinkingRequest` (L28) | `BlinkingRequestEventArgs` (IDeniableEvent; IsAllowed) | scp173.rs |
| `PlacingTantrum` (L33) | `PlacingTantrumEventArgs` (IDeniableEvent; IsAllowed) | scp173.rs |
| `UsingBreakneckSpeeds` (L38) | `UsingBreakneckSpeedsEventArgs` (IDeniableEvent; IsAllowed) | scp173.rs |
| `BeingObserved` (L43) | `BeingObservedEventArgs` (IDeniableEvent; IsAllowed) | scp173.rs |
| `AddingObserver` (L48) | `AddingObserverEventArgs` (IDeniableEvent; IsAllowed) | scp173.rs |
| `RemovedObserver` (L53) | `RemovedObserverEventArgs` (—; —) | scp173.rs |

### EXILED Handlers.Scp244

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `UsingScp244` (L23) | `UsingScp244EventArgs` (IDeniableEvent; IsAllowed) | scp244.rs / scp244 / session/scp244.rs |
| `DamagingScp244` (L28) | `DamagingScp244EventArgs` (IDeniableEvent; IsAllowed) | scp244.rs / scp244 / session/scp244.rs |
| `OpeningScp244` (L33) | `OpeningScp244EventArgs` (IDeniableEvent; IsAllowed) | scp244.rs / scp244 / session/scp244.rs |

### EXILED Handlers.Scp2536

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `FindingPosition` (L22) | `FindingPositionEventArgs` (IDeniableEvent; IsAllowed, Spawnpoint) | scp2536.rs |
| `FoundPosition` (L27) | `FoundPositionEventArgs` (—; Spawnpoint) | scp2536.rs |
| `GrantingGift` (L32) | `GrantingGiftEventArgs` (IDeniableEvent; IsAllowed, Gift) | scp2536.rs |
| `OpeningGift` (L37) | `OpeningGiftEventArgs` (IDeniableEvent; IsAllowed) | scp2536.rs |

### EXILED Handlers.Scp3114

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Disguising` (L23) | `DisguisingEventArgs` (IDeniableEvent; IsAllowed) | scp3114.rs / session/scp3114.rs |
| `Disguised` (L28) | `DisguisedEventArgs` (—; —) | scp3114.rs / session/scp3114.rs |
| `TryUseBody` (L33) | `TryUseBodyEventArgs` (IDeniableEvent; IsAllowed) | scp3114.rs / session/scp3114.rs |
| `Revealed` (L38) | `RevealedEventArgs` (—; —) | scp3114.rs / session/scp3114.rs |
| `Slapped` (L43) | `SlappedEventArgs` (—; —) | scp3114.rs / session/scp3114.rs |
| `Revealing` (L48) | `RevealingEventArgs` (IDeniableEvent; IsAllowed) | scp3114.rs / session/scp3114.rs |
| `VoiceLines` (L53) | `VoiceLinesEventArgs` (IDeniableEvent; VoiceLine, IsAllowed) | scp3114.rs / session/scp3114.rs |
| `Dancing` (L58) | `DancingEventArgs` (IDeniableEvent; IsAllowed) | scp3114.rs / session/scp3114.rs |
| `Strangling` (L63) | `StranglingEventArgs` (IDeniableEvent; IsAllowed) | scp3114.rs / session/scp3114.rs |

### EXILED Handlers.Scp330

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `InteractingScp330` (L23) | `InteractingScp330EventArgs` (IDeniableEvent; ShouldSever, ShouldPlaySound, Candy, IsAllowed) | scp330.rs / session/scp330.rs |
| `DroppingScp330` (L28) | `DroppingScp330EventArgs` (IDeniableEvent; Candy, IsAllowed) | scp330.rs / session/scp330.rs |
| `EatingScp330` (L33) | `EatingScp330EventArgs` (IDeniableEvent; IsAllowed) | scp330.rs / session/scp330.rs |
| `EatenScp330` (L38) | `EatenScp330EventArgs` (—; —) | scp330.rs / session/scp330.rs |

### EXILED Handlers.Scp559

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Spawning` (L26) | `SpawningEventArgs` (IDeniableEvent; IsAllowed, NextPosition) | scp559.rs |
| `Interacting` (L31) | `InteractingScp559EventArgs` (IDeniableEvent; IsAllowed) | scp559.rs |

### EXILED Handlers.Scp914

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `UpgradingPickup` (L23) | `UpgradingPickupEventArgs` (IDeniableEvent; OutputPosition, KnobSetting, IsAllowed) | scp914.rs / session/scp914.rs |
| `UpgradedPickup` (L28) | `UpgradedPickupEventArgs` (—; —) | scp914.rs / session/scp914.rs |
| `UpgradingInventoryItem` (L33) | `UpgradingInventoryItemEventArgs` (IDeniableEvent; KnobSetting, IsAllowed) | scp914.rs / session/scp914.rs |
| `UpgradedInventoryItem` (L38) | `UpgradedInventoryItemEventArgs` (—; —) | scp914.rs / session/scp914.rs |
| `UpgradingPlayer` (L43) | `UpgradingPlayerEventArgs` (IDeniableEvent; OutputPosition, UpgradeItems, HeldOnly, KnobSetting, IsAllowed) | scp914.rs / session/scp914.rs |
| `Activating` (L48) | `ActivatingEventArgs` (IDeniableEvent; IsAllowed) | scp914.rs / session/scp914.rs |
| `ChangingKnobSetting` (L53) | `ChangingKnobSettingEventArgs` (IDeniableEvent; IsAllowed) | scp914.rs / session/scp914.rs |

### EXILED Handlers.Scp939

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `ChangingFocus` (L24) | `ChangingFocusEventArgs` (IDeniableEvent; IsAllowed) | scp939.rs / session/scp939.rs |
| `Lunging` (L29) | `LungingEventArgs` (—; —) | scp939.rs / session/scp939.rs |
| `PlacingAmnesticCloud` (L34) | `PlacingAmnesticCloudEventArgs` (IDeniableEvent; IsAllowed, IsReady, Cooldown) | scp939.rs / session/scp939.rs |
| `PlacedAmnesticCloud` (L39) | `PlacedAmnesticCloudEventArgs` (—; —) | scp939.rs / session/scp939.rs |
| `UpdatedCloudState` (L44) | `UpdatedCloudStateEventArgs` (—; —) | scp939.rs / session/scp939.rs |
| `PlayingVoice` (L49) | `PlayingVoiceEventArgs` (IDeniableEvent; IsAllowed) | scp939.rs / session/scp939.rs |
| `PlayingFootstep` (L54) | `PlayingFootstepEventArgs` (IDeniableEvent; IsAllowed) | scp939.rs / session/scp939.rs |
| `SavingVoice` (L59) | `SavingVoiceEventArgs` (IDeniableEvent; IsAllowed) | scp939.rs / session/scp939.rs |
| `PlayingSound` (L64) | `PlayingSoundEventArgs` (IDeniableEvent; IsAllowed, Cooldown) | scp939.rs / session/scp939.rs |
| `Clawed` (L70) | `ClawedEventArgs` (—; —) | scp939.rs / session/scp939.rs |
| `ValidatingVisibility` (L75) | `ValidatingVisibilityEventArgs` (IDeniableEvent; IsLateSeen, IsAllowed) | scp939.rs / session/scp939.rs |
| `PlacingMimicPoint` (L80) | `PlacingMimicPointEventArgs` (IDeniableEvent; IsAllowed, Position) | scp939.rs / session/scp939.rs |

### EXILED Handlers.Server

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `WaitingForPlayers` (L28) | `—` (external/inspect) | Owner subsystem — locate at implementation gate |
| `RoundStarted` (L33) | `—` (external/inspect) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `RoundStarting` (L38) | `RoundStartingEventArgs` (IDeniableEvent; TimeLeft, OriginalTimeLeft, TopPlayer, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `AllPlayersSpawned` (L43) | `—` (external/inspect) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `EndingRound` (L48) | `EndingRoundEventArgs` (IDeniableEvent; ClassList, LeadingTeam, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `RoundEnded` (L53) | `RoundEndedEventArgs` (—; ClassList, TimeToRestart, ShowRoundSummary) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `RestartingRound` (L58) | `—` (external/inspect) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `ReportingCheater` (L63) | `ReportingCheaterEventArgs` (IDeniableEvent; Reason, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `RespawningTeam` (L68) | `RespawningTeamEventArgs` (IDeniableEvent; Wave, IsAllowed, SpawnQueue) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `RespawnedTeam` (L73) | `RespawnedTeamEventArgs` (—; —) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `AddingUnitName` (L78) | `AddingUnitNameEventArgs` (IDeniableEvent; IsAllowed) | Owner subsystem — locate at implementation gate |
| `LocalReporting` (L83) | `LocalReportingEventArgs` (IDeniableEvent; Reason, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `ChoosingStartTeamQueue` (L88) | `ChoosingStartTeamQueueEventArgs` (IDeniableEvent; IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `SelectingRespawnTeam` (L93) | `SelectingRespawnTeamEventArgs` (IDeniableEvent; Wave, IsAllowed) | session.rs / roles.rs / respawn.rs / round_end.rs |
| `ReloadedConfigs` (L98) | `—` (external/inspect) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedTranslations` (L103) | `—` (external/inspect) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedGameplay` (L108) | `—` (external/inspect) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedRA` (L113) | `—` (external/inspect) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedPlugins` (L118) | `—` (external/inspect) | firearms / inventory.rs / session/firearms.rs |
| `ReloadedPermissions` (L123) | `—` (external/inspect) | sl-auth / slrusted/main.rs / admin |
| `Unbanning` (L128) | `UnbanningEventArgs` (IDeniableEvent; TargetId, IsAllowed) | sl-auth / slrusted/main.rs / admin |
| `Unbanned` (L133) | `UnbannedEventArgs` (—; TargetId) | sl-auth / slrusted/main.rs / admin |
| `CompletingObjective` (L138) | `CompletingObjectiveEventArgs` (IDeniableEvent; IsAllowed) | session/objectives.rs / objectives.rs |

### EXILED Handlers.Warhead

| Событие | Аргументы / признаки | Направление Rust |
|---|---|---|
| `Stopping` (L23) | `StoppingEventArgs` (IDeniableEvent; IsAllowed) | session/warhead.rs / warhead.rs |
| `Starting` (L28) | `StartingEventArgs` (—; IsAuto) | session/warhead.rs / warhead.rs |
| `ChangingLeverStatus` (L33) | `ChangingLeverStatusEventArgs` (IDeniableEvent; IsAllowed) | session/warhead.rs / warhead.rs |
| `Detonated` (L38) | `—` (external/inspect) | session/warhead.rs / warhead.rs |
| `DeadmanSwitchInitiating` (L43) | `DeadmanSwitchInitiatingEventArgs` (IDeniableEvent; IsAllowed) | session/warhead.rs / warhead.rs |
| `Detonating` (L48) | `DetonatingEventArgs` (IDeniableEvent; IsAllowed) | session/warhead.rs / warhead.rs |

### B.1 Все файлы патчей

Колонка Target — выражение из однострочного `HarmonyPatch` (не вычисленное reflection имя); `EventPatch` — найденная явная привязка события; `dynamic/inspect` требует чтения `TargetMethod(s)`, вложенных типов и условий. Признаки Prefix/Postfix/Transpiler/Finalizer — текстовые маркеры. Generic/Fixes должны быть классифицированы как lifecycle/cache/serialization/invariant/compatibility, а не автоматически превращены в событие. Для Events маршрут предварительный.

#### Events

| Файл | Target / EventPatch / признаки | Задача SLForge |
|---|---|---|
| `Events/Cassie/SendingCassieMessage.cs` | `typeof(CassieAnnouncementDispatcher), nameof(CassieAnnouncementDispatcher.PlayNewAnnouncement) (L29)`; EventPatch: `typeof(Cassie), nameof(Cassie.SendingCassieMessage)`; Transpiler | review event/rule → cassie.rs / announcements.rs / newbroadcast.rs |
| `Events/Item/Cackling.cs` | `typeof(MarshmallowItem), nameof(MarshmallowItem.ServerProcessCackle) (L27)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.Cackling)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Item/ChangingAmmo.cs` | dynamic/inspect; EventPatch: `typeof(Item), nameof(Item.ChangingAmmo)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Item/ChangingAttachments.cs` | `typeof(AttachmentsServerHandler), nameof(AttachmentsServerHandler.ServerReceiveChangeRequest) (L34)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.ChangingAttachments)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Item/DisruptorFiring.cs` | `typeof(DisruptorWorldmodelActionExtension), nameof(DisruptorWorldmodelActionExtension.ServerFire) (L31)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.DisruptorFiring)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Item/Inspect.cs` | `typeof(SimpleInspectorModule), nameof(SimpleInspectorModule.ServerProcessCmd) (L33)`; `typeof(Scp1344NetworkHandler), nameof(Scp1344NetworkHandler.TryInspect) (L84)`; `typeof(KeycardItem), nameof(KeycardItem.ServerProcessCmd) (L143)` (+2); EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectedItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectedItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectedItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectedItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Item), nameof(Handlers.Item.InspectedItem)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Item/JailbirdPatch.cs` | `typeof(JailbirdItem), nameof(JailbirdItem.ServerProcessCmd) (L31)`; EventPatch: `typeof(Item), nameof(Item.Swinging)`; `typeof(Item), nameof(Item.ChargingJailbird)`; `typeof(Item), nameof(Item.JailbirdChargeComplete)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Item/JailbirdWearState.cs` | `typeof(JailbirdDeteriorationTracker), nameof(JailbirdDeteriorationTracker.RecheckUsage) (L27)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.JailbirdChangingWearState)`; `typeof(Handlers.Item), nameof(Handlers.Item.JailbirdChangedWearState)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Item/KeycardInteracting.cs` | `typeof(BaseKeycardPickup), nameof(BaseKeycardPickup.ProcessCollision) (L35)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.KeycardInteracting)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Item/Punching.cs` | `typeof(MarshmallowItem), nameof(MarshmallowItem.ServerProcessCmd) (L27)`; EventPatch: `typeof(Handlers.Item), nameof(Handlers.Item.Punching)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Item/ReceivingPreference.cs` | `typeof(AttachmentsServerHandler), nameof(AttachmentsServerHandler.ServerReceivePreference) (L35)`; EventPatch: `typeof(Item), nameof(Item.ReceivingPreference)`; Transpiler | review event/rule → sl-net / slrusted/main.rs / owning subsystem |
| `Events/Item/UsingRadioPickupBattery.cs` | `typeof(RadioPickup), nameof(RadioPickup.LateUpdate) (L24)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/AnnouncingChaosEntrance.cs` | dynamic/inspect; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.AnnouncingChaosEntrance)`; Transpiler, TargetMethods | review event/rule → cassie.rs / announcements.rs / newbroadcast.rs |
| `Events/Map/AnnouncingDecontamination.cs` | `typeof(DecontaminationController), nameof(DecontaminationController.UpdateSpeaker) (L30)`; EventPatch: `typeof(Map), nameof(Map.AnnouncingDecontamination)`; Transpiler | review event/rule → decontamination.rs / session/decontamination.rs |
| `Events/Map/AnnouncingNtfEntrance.cs` | `typeof(NtfWaveAnnouncement), nameof(NtfWaveAnnouncement.CreateAnnouncement) (L31)`; EventPatch: `typeof(Map), nameof(Map.AnnouncingNtfEntrance)`; Transpiler | review event/rule → cassie.rs / announcements.rs / newbroadcast.rs |
| `Events/Map/AnnouncingNtfMiniEntrance.cs` | `typeof(NtfMiniwaveAnnouncement), nameof(NtfMiniwaveAnnouncement.CreateAnnouncement) (L27)`; EventPatch: `typeof(Map), nameof(Map.AnnouncingNtfEntrance)`; Transpiler | review event/rule → cassie.rs / announcements.rs / newbroadcast.rs |
| `Events/Map/AnnouncingScpTermination.cs` | `typeof(CassieScpTerminationAnnouncement), nameof(CassieScpTerminationAnnouncement.OnStartedPlaying) (L35)`; EventPatch: `typeof(Map), nameof(Map.AnnouncingScpTermination)`; Transpiler | review event/rule → cassie.rs / announcements.rs / newbroadcast.rs |
| `Events/Map/BreakingScp2176.cs` | `typeof(Scp2176Projectile), nameof(Scp2176Projectile.ServerShatter) (L30)`; EventPatch: `typeof(Map), nameof(Map.ExplodingGrenade)`; Transpiler | review event/rule → session/scp_throwables.rs / doors.rs |
| `Events/Map/ChangingIntoGrenade.cs` | `typeof(TimedGrenadePickup), nameof(TimedGrenadePickup.Update) (L37)`; EventPatch: `typeof(Map), nameof(Map.ChangingIntoGrenade)`; `typeof(Map), nameof(Map.ChangedIntoGrenade)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/Decontaminating.cs` | `typeof(DecontaminationController), nameof(DecontaminationController.FinishDecontamination) (L30)`; EventPatch: `typeof(Map), nameof(Map.Decontaminating)`; Transpiler | review event/rule → decontamination.rs / session/decontamination.rs |
| `Events/Map/ElevatorSequencesUpdated.cs` | `typeof(ElevatorChamber), nameof(ElevatorChamber.CurSequence), MethodType.Setter (L20)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.ElevatorSequencesUpdated)`; Postfix | review event/rule → elevators.rs / session.rs |
| `Events/Map/ExplodingFlashGrenade.cs` | `typeof(FlashbangGrenade), nameof(FlashbangGrenade.ServerFuseEnd) (L31)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/ExplodingFragGrenade.cs` | `typeof(ExplosionGrenade), nameof(ExplosionGrenade.Explode) (L33)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.ExplodingGrenade)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/FillingLocker.cs` | `typeof(LockerChamber), nameof(LockerChamber.SpawnItem) (L30)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.FillingLocker)`; Transpiler | review event/rule → lockers.rs / session.rs |
| `Events/Map/Generating.cs` | `typeof(SeedSynchronizer), nameof(SeedSynchronizer.Awake) (L34)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.Generating)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Map/GeneratorActivating.cs` | `typeof(Scp079Generator), nameof(Scp079Generator.Engaged), MethodType.Setter (L31)`; EventPatch: `typeof(Map), nameof(Map.GeneratorActivating)`; Transpiler | review event/rule → generators.rs / session.rs |
| `Events/Map/PlacingBulletHole.cs` | `typeof(ImpactEffectsModule), nameof(ImpactEffectsModule.ServerSendImpactDecal) (L30)`; EventPatch: `typeof(Map), nameof(Map.PlacingBulletHole)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Map/PlacingPickupIntoPocketDimension.cs` | `typeof(Scp106PocketItemManager), nameof(Scp106PocketItemManager.OnAdded) (L27)`; EventPatch: `typeof(Map), nameof(Map.PlacingPickupIntoPocketDimension)`; Postfix | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/Scp244Spawning.cs` | `typeof(Scp244Spawner), nameof(Scp244Spawner.SpawnScp244) (L32)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.Scp244Spawning)`; Transpiler | review event/rule → scp244.rs / scp244 / session/scp244.rs |
| `Events/Map/SpawningItem.cs` | `typeof(ItemDistributor), nameof(ItemDistributor.ServerRegisterPickup) (L35)`; EventPatch: `typeof(Map), nameof(Map.SpawningItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Map/SpawningRoomConnector.cs` | `typeof(RoomConnectorSpawnpointBase), nameof(RoomConnectorSpawnpointBase.Spawn) (L31)`; `typeof(SeedSynchronizer), nameof(SeedSynchronizer.GenerateLevel) (L82)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.SpawningRoomConnector)`; `typeof(Handlers.Map), nameof(Handlers.Map.SpawningRoomConnector)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Map/SpawningTeamVehicle.cs` | `typeof(WaveUpdateMessage), nameof(WaveUpdateMessage.ServerSendUpdate) (L28)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.SpawningTeamVehicle)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Map/TurningOffLights.cs` | `typeof(RoomLightController), nameof(RoomLightController.ServerFlickerLights) (L26)`; EventPatch: `typeof(Handlers.Map), nameof(Handlers.Map.TurningOffLights)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/ActivatingWarheadPanel.cs` | `typeof(AlphaWarheadActivationPanel), nameof(AlphaWarheadActivationPanel.ServerInteractKeycard) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ActivatingWarheadPanel)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |
| `Events/Player/ActivatingWorkstation.cs` | `typeof(WorkstationController), nameof(WorkstationController.ServerInteract) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ActivatingWorkstation)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/Aiming.cs` | `typeof(LinearAdsModule), nameof(LinearAdsModule.ServerProcessCmd) (L32)`; EventPatch: `typeof(Player), nameof(Player.AimingDownSight)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/Banned.cs` | `typeof(BanHandler), nameof(BanHandler.IssueBan) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Banned)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Banning.cs` | `typeof(BanPlayer), nameof(BanPlayer.BanUser), typeof(Footprint), typeof(ICommandSender), typeof(string), typeof(long) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Banning)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/ChangedAspectRatio.cs` | `typeof(AspectRatioSync), nameof(AspectRatioSync.UserCode_CmdSetAspectRatio__Single) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangedRatio)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/ChangedItem.cs` | `typeof(Inventory), nameof(Inventory.CurInstance), MethodType.Setter (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangedItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/ChangedRoom.cs` | `typeof(CurrentRoomPlayerCache), nameof(CurrentRoomPlayerCache.ValidateCache) (L29)`; EventPatch: `typeof(Player), nameof(Player.RoomChanged)`; `typeof(Player), nameof(Player.ZoneChanged)`; Transpiler | review event/rule → session/movement.rs / motor.rs / session.rs |
| `Events/Player/ChangingDangerState.cs` | `typeof(DangerStackBase), nameof(DangerStackBase.IsActive), MethodType.Setter (L31)`; `typeof(EncounterDangerBase), nameof(EncounterDangerBase.RegisterEncounter) (L52)`; `typeof(PlayerDamagedDanger), nameof(PlayerDamagedDanger.UpdateState) (L70)` (+1); EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingDangerState)`; `typeof(Handlers.Player), nameof(Handlers.Player.ChangingDangerState)`; `typeof(Handlers.Player), nameof(Handlers.Player.ChangingDangerState)`; `typeof(Handlers.Player), nameof(Handlers.Player.ChangingDangerState)`; Prefix, Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/ChangingDisruptorMode.cs` | `typeof(DisruptorModeSelector), nameof(DisruptorModeSelector.ServerProcessCmd) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingDisruptorMode)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/ChangingGroup.cs` | `typeof(ServerRoles), nameof(ServerRoles.SetGroup) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingGroup)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/ChangingItem.cs` | `typeof(Inventory), nameof(Inventory.ServerSelectItem) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/ChangingMicroHIDState.cs` | `typeof(CycleController), nameof(CycleController.Phase), MethodType.Setter (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingMicroHIDState)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/ChangingMoveState.cs` | `typeof(FirstPersonMovementModule), nameof(FirstPersonMovementModule.SyncMovementState), MethodType.Setter (L29)`; EventPatch: `typeof(Player), nameof(Player.ChangingMoveState)`; Transpiler | review event/rule → session/movement.rs / motor.rs / session.rs |
| `Events/Player/ChangingNickname.cs` | `typeof(NicknameSync), nameof(NicknameSync.Network_displayName), MethodType.Setter (L26)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingNickname)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/ChangingRadioPreset.cs` | `typeof(RadioItem), nameof(RadioItem.ServerProcessCmd) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingRadioPreset)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/ChangingRoleAndSpawned.cs` | `typeof(PlayerRoleManager), nameof(PlayerRoleManager.InitializeNewRole) (L41)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Player/ChangingSpectatedPlayerPatch.cs` | `typeof(SpectatorRole), nameof(SpectatorRole.SyncedSpectatedNetId), MethodType.Setter (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingSpectatedPlayer)`; Transpiler | review event/rule → session/movement.rs / motor.rs / session.rs |
| `Events/Player/ChangingWearables.cs` | `typeof(WearableSync), nameof(WearableSync.OverrideWearables) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingWearables)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/ConsumingItem.cs` | `typeof(Consumable), nameof(Consumable.ActivateEffects) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ConsumingItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/DamagingDoor.cs` | `typeof(BreakableDoor), nameof(BreakableDoor.ServerDamage) (L30)`; Transpiler | review event/rule → doors.rs / session/facility.rs |
| `Events/Player/DamagingShootingTarget.cs` | `typeof(ShootingTarget), nameof(ShootingTarget.Damage) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.DamagingShootingTarget)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/DamagingWindow.cs` | `typeof(BreakableWindow), nameof(BreakableWindow.Damage) (L31)`; EventPatch: `typeof(Player), nameof(Player.DamagingWindow)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/DeactivatingWorkstation.cs` | `typeof(WorkstationController), nameof(WorkstationController.NetworkStatus), MethodType.Setter (L30)`; EventPatch: `typeof(Player), nameof(Player.DeactivatingWorkstation)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/Destroying.cs` | `typeof(ReferenceHub), nameof(ReferenceHub.OnDestroy) (L28)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/DrinkingCoffee.cs` | `typeof(global::Coffee), nameof(global::Coffee.ServerInteract) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.DrinkingCoffee)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/DroppingAmmo.cs` | `typeof(Inventory), nameof(Inventory.UserCode_CmdDropAmmo__Byte__UInt16) (L32)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.DroppingAmmo)`; `typeof(Handlers.Player), nameof(Handlers.Player.DroppedAmmo)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/DroppingItem.cs` | `typeof(Inventory), nameof(Inventory.UserCode_CmdDropItem__UInt16__Boolean) (L33)`; EventPatch: `typeof(Player), nameof(Player.DroppingItem)`; `typeof(Player), nameof(Player.DroppingNothing)`; `typeof(Player), nameof(Player.DroppedItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/DryFire.cs` | `typeof(AutomaticActionModule), nameof(AutomaticActionModule.UpdateServer) (L37)`; `typeof(DoubleActionModule), nameof(DoubleActionModule.FireDry) (L85)`; `typeof(PumpActionModule), nameof(PumpActionModule.ShootOneBarrel) (L111)`; EventPatch: `typeof(Player), nameof(Player.DryfiringWeapon)`; `typeof(Player), nameof(Player.DryfiringWeapon)`; `typeof(Player), nameof(Player.DryfiringWeapon)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/DyingAndDied.cs` | `typeof(PlayerStats), nameof(PlayerStats.KillPlayer) (L34)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Dying)`; `typeof(Handlers.Player), nameof(Handlers.Player.Died)`; Transpiler | review event/rule → session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Events/Player/EarningAchievement.cs` | `typeof(AchievementHandlerBase), nameof(AchievementHandlerBase.ServerAchieve) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EarningAchievement)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/Emotion.cs` | `typeof(EmotionSync), nameof(EmotionSync.ServerSetEmotionPreset) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ChangingEmotion)`; `typeof(Handlers.Player), nameof(Handlers.Player.ChangedEmotion)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/EnteringKillerCollision.cs` | `typeof(PitKiller), nameof(PitKiller.OnTriggerEnter) (L26)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EnteringKillerCollision)`; Transpiler | review event/rule → session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Events/Player/EnteringPocketDimension.cs` | `typeof(Scp106Attack), nameof(Scp106Attack.ServerShoot) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EnteringPocketDimension)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/EnteringSinkholeEnvironmentalHazard.cs` | `typeof(SinkholeEnvironmentalHazard), nameof(SinkholeEnvironmentalHazard.OnEnter) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EnteringEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/EnteringTantrumEnvironmentalHazard.cs` | `typeof(TantrumEnvironmentalHazard), nameof(TantrumEnvironmentalHazard.OnEnter) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EnteringEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/EscapingAndEscaped.cs` | `typeof(Escape), nameof(Escape.ServerHandlePlayer) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Escaping)`; `typeof(Handlers.Player), nameof(Handlers.Player.Escaped)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Player/EscapingPocketDimension.cs` | `typeof(PocketDimensionTeleport), nameof(PocketDimensionTeleport.Exit) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.EscapingPocketDimension)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/ExitingSinkholeEnvironmentalHazard.cs` | `typeof(SinkholeEnvironmentalHazard), nameof(SinkholeEnvironmentalHazard.OnExit) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ExitingEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/ExitingTantrumEnvironmentalHazard.cs` | `typeof(TantrumEnvironmentalHazard), nameof(TantrumEnvironmentalHazard.OnExit) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ExitingEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/ExplodingMicroHID.cs` | `typeof(ChargeFireModeModule), nameof(ChargeFireModeModule.ServerExplode) (L26)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ExplodingMicroHID)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/FailingEscapePocketDimension.cs` | `typeof(PocketDimensionTeleport), nameof(PocketDimensionTeleport.Kill) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.FailingEscapePocketDimension)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Player/FlippingCoin.cs` | `typeof(Coin), nameof(Coin.ServerProcessCmd) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.FlippingCoin)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/Healing.cs` | `typeof(HealthStat), nameof(HealthStat.ServerHeal) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Healing)`; `typeof(Handlers.Player), nameof(Handlers.Player.Healed)`; Transpiler | review event/rule → session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Events/Player/Hit.cs` | `typeof(ScpAttackAbilityBase<ZombieRole>), nameof(ScpAttackAbilityBase<ZombieRole>.ServerPerformAttack) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Hit)`; Transpiler | review event/rule → session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Events/Player/Hurting.cs` | `typeof(PlayerStats), nameof(PlayerStats.DealDamage) (L34)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Hurting)`; `typeof(Handlers.Player), nameof(Handlers.Player.Hurt)`; Transpiler | review event/rule → session.rs / damage.rs / stats.rs / session/hitreg.rs |
| `Events/Player/Interacted.cs` | `typeof(InteractionCoordinator), nameof(InteractionCoordinator.ClientInteract) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Interacted)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/InteractingDoor.cs` | `typeof(DoorVariant), nameof(DoorVariant.ServerInteract), typeof(ReferenceHub), typeof(byte) (L29)`; `typeof(DoorVariant), nameof(DoorVariant.TryResolveLock) (L170)`; EventPatch: `typeof(Handlers.Player), nameof(Player.InteractingDoor)`; `typeof(Handlers.Player), nameof(Player.InteractingDoor)`; Transpiler | review event/rule → doors.rs / session/facility.rs |
| `Events/Player/InteractingElevator.cs` | `typeof(ElevatorDoor), nameof(ElevatorDoor.ServerInteract) (L31)`; `typeof(ElevatorChamber), nameof(ElevatorChamber.ServerInteract) (L90)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.InteractingElevator)`; `typeof(Handlers.Player), nameof(Handlers.Player.InteractingElevator)`; Transpiler | review event/rule → elevators.rs / session.rs |
| `Events/Player/InteractingEmergencyButton.cs` | `typeof(EmergencyDoorRelease), nameof(EmergencyDoorRelease.ServerInteract), typeof(ReferenceHub), typeof(byte) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.InteractingEmergencyButton)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/InteractingGenerator.cs` | `typeof(Scp079Generator), nameof(Scp079Generator.ServerInteract) (L37)`; EventPatch: `typeof(Player), nameof(Player.ActivatingGenerator)`; `typeof(Player), nameof(Player.ClosingGenerator)`; `typeof(Player), nameof(Player.OpeningGenerator)`; `typeof(Player), nameof(Player.UnlockingGenerator)`; `typeof(Player), nameof(Player.StoppingGenerator)`; Transpiler | review event/rule → generators.rs / session.rs |
| `Events/Player/InteractingLocker.cs` | `typeof(Locker), nameof(Locker.ServerInteract) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.InteractingLocker)`; Transpiler | review event/rule → lockers.rs / session.rs |
| `Events/Player/InteractingShootingTarget.cs` | `typeof(BaseTarget), nameof(BaseTarget.ServerInteract) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.InteractingShootingTarget)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/IntercomSpeaking.cs` | `typeof(Intercom), nameof(Intercom.Update) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.IntercomSpeaking)`; Transpiler | review event/rule → voice.rs / session/intercom.rs / sl-voice |
| `Events/Player/IssuingMute.cs` | `typeof(VoiceChatMutes), nameof(VoiceChatMutes.IssueLocalMute) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.IssuingMute)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Joined.cs` | `typeof(ReferenceHub), nameof(ReferenceHub.Start) (L25)`; Postfix | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Jumping.cs` | `typeof(FpcMotor), nameof(FpcMotor.UpdateGrounded) (L29)`; EventPatch: `typeof(Player), nameof(Player.Jumping)`; Transpiler | review event/rule → session/movement.rs / motor.rs / session.rs |
| `Events/Player/Kicked.cs` | `typeof(ServerConsole), nameof(ServerConsole.Disconnect), typeof(GameObject), typeof(string) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Kicked)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Kicking.cs` | `typeof(BanPlayer), nameof(BanPlayer.KickUser), typeof(ReferenceHub), typeof(ICommandSender), typeof(string) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Kicking)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Landing.cs` | `typeof(FirstPersonMovementModule), nameof(FirstPersonMovementModule.IsGrounded), MethodType.Setter (L28)`; EventPatch: `typeof(Player), nameof(Player.Landing)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/Left.cs` | `typeof(CustomNetworkManager), nameof(CustomNetworkManager.OnServerDisconnect), typeof(NetworkConnectionToClient) (L28)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/MakingNoise.cs` | `typeof(AnimatedCharacterModel), nameof(AnimatedCharacterModel.PlayFootstep) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.MakingNoise)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/MicroHIDOpeningDoor.cs` | `typeof(ChargeFireModeModule), nameof(ChargeFireModeModule.HandlePotentialDoor) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.MicroHIDOpeningDoor)`; Transpiler | review event/rule → doors.rs / session/facility.rs |
| `Events/Player/PickingUp330.cs` | `typeof(Scp330Bag), nameof(Scp330Bag.ServerProcessPickup) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PickingUpItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/PickingUpAmmo.cs` | `typeof(AmmoSearchCompletor), nameof(AmmoSearchCompletor.Complete) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PickingUpItem)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/PickingUpArmor.cs` | `typeof(ArmorSearchCompletor), nameof(ArmorSearchCompletor.Complete) (L32)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PickingUpItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/PickingUpItem.cs` | `typeof(ItemSearchCompletor), nameof(ItemSearchCompletor.Complete) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PickingUpItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/PickingUpScp244.cs` | `typeof(Scp244SearchCompletor), nameof(Scp244SearchCompletor.Complete) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PickingUpItem)`; Transpiler | review event/rule → scp244.rs / scp244 / session/scp244.rs |
| `Events/Player/PlayingAudioLog.cs` | `typeof(AudioLog), nameof(AudioLog.ServerInteract) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PlayingAudioLog)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/PreAuthenticating.cs` | `typeof(CustomLiteNetLib4MirrorTransport), nameof(CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.PreAuthenticating)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/ProcessDisarmMessage.cs` | `typeof(DisarmingHandlers), nameof(DisarmingHandlers.ServerProcessDisarmMessage) (L33)`; `typeof(DisarmedPlayers), nameof(DisarmedPlayers.ValidateEntry) (L146)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Handcuffing)`; `typeof(Handlers.Player), nameof(Handlers.Player.RemovingHandcuffs)`; `typeof(Handlers.Player), nameof(Handlers.Player.RemovedHandcuffs)`; `typeof(Handlers.Player), nameof(Handlers.Player.RemovingHandcuffs)`; `typeof(Handlers.Player), nameof(Handlers.Player.RemovedHandcuffs)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/ReceivingGunSound.cs` | dynamic/inspect; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ReceivingGunSound)`; Transpiler, TargetMethod | review event/rule → sl-net / slrusted/main.rs / owning subsystem |
| `Events/Player/ReceivingStatusEffect.cs` | `typeof(StatusEffectBase), nameof(StatusEffectBase.ForceIntensity) (L29)`; Transpiler | review event/rule → effects.rs / session.rs |
| `Events/Player/ReceivingVoiceMessage.cs` | `typeof(VoiceTransceiver), nameof(VoiceTransceiver.ServerReceiveMessage) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ReceivingVoiceMessage)`; Transpiler | review event/rule → voice.rs / session/intercom.rs / sl-voice |
| `Events/Player/ReloadedAndUnloaded.cs` | `typeof(AnimatorReloaderModuleBase), nameof(AnimatorReloaderModuleBase.StopReloadingAndUnloading) (L37)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.UnloadedWeapon)`; `typeof(Handlers.Player), nameof(Handlers.Player.ReloadedWeapon)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/ReservedSlotPatch.cs` | `typeof(CustomLiteNetLib4MirrorTransport), nameof(CustomLiteNetLib4MirrorTransport.HasReservedSlot) (L28)`; EventPatch: `typeof(Player), nameof(Player.ReservedSlot)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/RevokingMute.cs` | `typeof(VoiceChatMutes), nameof(VoiceChatMutes.RevokeLocalMute) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.RevokingMute)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/RotatingRevolver.cs` | `typeof(CylinderAmmoModule), nameof(CylinderAmmoModule.RotateCylinder) (L32)`; EventPatch: `typeof(Player), nameof(Player.RotatingRevolver)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/SavingByAntiScp207.cs` | `typeof(AntiScp207), nameof(AntiScp207.GetDamageModifier) (L27)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SavingByAntiScp207)`; Transpiler | review event/rule → session/cola.rs / effects.rs |
| `Events/Player/Scp1576TransmissionEnded.cs` | `typeof(InventorySystem.Items.Usables.Scp1576.Scp1576Item), nameof(Scp1576Item.ServerStopTransmitting) (L25)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Scp1576TransmissionEnded)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/SearchingPickupEvent.cs` | `typeof(SearchCoordinator), nameof(SearchCoordinator.ReceiveRequestUnsafe) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SearchingPickup)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/SendingAdminChatMessage.cs` | `typeof(CommandProcessor), nameof(CommandProcessor.ProcessAdminChat) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SendingAdminChatMessage)`; Transpiler | review event/rule → sl-net / slrusted/main.rs / owning subsystem |
| `Events/Player/SendingGunSound.cs` | `typeof(AudioModule), nameof(AudioModule.ServerSendToNearbyPlayers) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SendingGunSound)`; Transpiler | review event/rule → sl-net / slrusted/main.rs / owning subsystem |
| `Events/Player/SendingValidGameConsoleCommand.cs` | `typeof(QueryProcessor), nameof(QueryProcessor.ProcessGameConsoleQuery) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SendingValidCommand)`; `typeof(Handlers.Player), nameof(Handlers.Player.SentValidCommand)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/SendingValidRACommand.cs` | `typeof(CommandProcessor), nameof(CommandProcessor.ProcessQuery) (L33)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.SendingValidCommand)`; `typeof(Handlers.Player), nameof(Handlers.Player.SentValidCommand)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/Shooting.cs` | `typeof(ShotBacktrackData), nameof(ShotBacktrackData.ProcessShot) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Shooting)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/Shot.cs` | `typeof(HitscanHitregModuleBase), nameof(HitscanHitregModuleBase.ServerApplyDestructibleDamage) (L31)`; `typeof(HitscanHitregModuleBase), nameof(HitscanHitregModuleBase.ServerAppendPrescan) (L110)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Shot)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/Spawning.cs` | `typeof(RoleSpawnpointManager), nameof(RoleSpawnpointManager.SetPosition) (L31)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.Spawning)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Player/SpawningRagdoll.cs` | `typeof(RagdollManager), nameof(RagdollManager.ServerSpawnRagdoll) (L37)`; EventPatch: `typeof(Player), nameof(Player.SpawningRagdoll)`; `typeof(Player), nameof(Player.SpawnedRagdoll)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Player/StayingOnEnvironmentalHazard.cs` | `typeof(EnvironmentalHazard), nameof(EnvironmentalHazard.OnStay) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.StayingOnEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/StayingOnSinkholeEnvironmentalHazard.cs` | `typeof(SinkholeEnvironmentalHazard), nameof(SinkholeEnvironmentalHazard.OnStay) (L24)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.StayingOnEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/StayingOnTantrumEnvironmentalHazard.cs` | `typeof(TantrumEnvironmentalHazard), nameof(TantrumEnvironmentalHazard.OnStay) (L24)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.StayingOnEnvironmentalHazard)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/ThrowingRequest.cs` | `typeof(ThrowableNetworkHandler), nameof(ThrowableNetworkHandler.ServerProcessRequest) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ThrowingRequest)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/ThrownProjectile.cs` | `typeof(ThrowableItem), nameof(ThrowableItem.ServerThrow) (L32)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.ThrownProjectile)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/TogglingFlashlight.cs` | `typeof(FlashlightNetworkHandler), nameof(FlashlightNetworkHandler.ServerProcessMessage) (L28)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.TogglingFlashlight)`; Transpiler | review event/rule → session/facility.rs / map.rs / objects.rs / session.rs |
| `Events/Player/TogglingNoClip.cs` | `typeof(FpcNoclipToggleMessage), nameof(FpcNoclipToggleMessage.ProcessMessage) (L32)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.TogglingNoClip)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/TogglingOverwatch.cs` | `typeof(OverwatchCommand), nameof(OverwatchCommand.SetOverwatchStatus) (L26)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.TogglingOverwatch)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Player/TogglingRadio.cs` | `typeof(RadioItem), nameof(RadioItem.ServerProcessCmd) (L30)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.TogglingRadio)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/TogglingWeaponFlashlight.cs` | `typeof(FlashlightAttachment), nameof(FlashlightAttachment.ServerProcessCmd) (L35)`; EventPatch: `typeof(Player), nameof(Player.TogglingWeaponFlashlight)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/TriggeringTesla.cs` | `typeof(TeslaGateController), nameof(TeslaGateController.FixedUpdate) (L30)`; Transpiler | review event/rule → tesla.rs / session/tesla.rs |
| `Events/Player/UsedItemByHolstering.cs` | `typeof(Consumable), nameof(Consumable.OnHolstered) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.UsedItem)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/UsingAndCancellingItemUse.cs` | `typeof(UsableItemsController), nameof(UsableItemsController.ServerReceivedStatus) (L37)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.CancellingItemUse)`; `typeof(Handlers.Player), nameof(Handlers.Player.UsingItem)`; `typeof(Handlers.Player), nameof(Handlers.Player.CancelledItemUse)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/UsingItemCompleted.cs` | `typeof(UsableItemsController), nameof(UsableItemsController.Update) (L31)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/UsingMicroHIDEnergy.cs` | `typeof(EnergyManagerModule), nameof(EnergyManagerModule.EquipUpdate) (L26)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.UsingMicroHIDEnergy)`; Transpiler | review event/rule → firearms / inventory.rs / session/firearms.rs |
| `Events/Player/UsingRadioBattery.cs` | `typeof(RadioItem), nameof(RadioItem.Update) (L29)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.UsingRadioBattery)`; Transpiler | review event/rule → inventory.rs / pickups.rs / session.rs |
| `Events/Player/Verified.cs` | `typeof(PlayerAuthenticationManager), nameof(PlayerAuthenticationManager.FinalizeAuthentication) (L29)`; `typeof(NicknameSync), nameof(NicknameSync.UserCode_CmdSetNick__String) (L62)`; Postfix, Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Player/VoiceChatting.cs` | `typeof(VoiceTransceiver), nameof(VoiceTransceiver.ServerReceiveMessage) (L36)`; EventPatch: `typeof(Handlers.Player), nameof(Handlers.Player.VoiceChatting)`; `typeof(Handlers.Player), nameof(Handlers.Player.Transmitting)`; Transpiler | review event/rule → voice.rs / session/intercom.rs / sl-voice |
| `Events/Scp049/ActivatingSense.cs` | `typeof(Scp049SenseAbility), nameof(Scp049SenseAbility.ServerProcessCmd) (L32)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp049/Attacking.cs` | `typeof(Scp049AttackAbility), nameof(Scp049AttackAbility.ServerProcessCmd) (L28)`; EventPatch: `typeof(Handlers.Scp049), nameof(Handlers.Scp049.Attacking)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp049/FinishingRecall.cs` | `typeof(Scp049ResurrectAbility), nameof(Scp049ResurrectAbility.ServerComplete) (L30)`; EventPatch: `typeof(Handlers.Scp049), nameof(Handlers.Scp049.FinishingRecall)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp049/FinishingSense.cs` | `typeof(Scp049SenseAbility), nameof(Scp049SenseAbility.ServerLoseTarget) (L29)`; `typeof(Scp049SenseAbility), nameof(Scp049SenseAbility.ServerProcessKilledPlayer) (L94)`; `typeof(Scp049SenseAbility), nameof(Scp049SenseAbility.ServerProcessCmd), new[] { typeof(Mirror.NetworkReader) } (L164)`; EventPatch: `typeof(Handlers.Scp049), nameof(Handlers.Scp049.FinishingSense)`; `typeof(Handlers.Scp049), nameof(Handlers.Scp049.FinishingSense)`; `typeof(Handlers.Scp049), nameof(Handlers.Scp049.FinishingSense)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp049/SendingCall.cs` | `typeof(Scp049CallAbility), nameof(Scp049CallAbility.ServerProcessCmd) (L29)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp049/StartingRecall.cs` | `typeof(Scp049ResurrectAbility), nameof(Scp049ResurrectAbility.ServerValidateBegin) (L27)`; EventPatch: `typeof(Handlers.Scp049), nameof(Handlers.Scp049.StartingRecall)`; Transpiler | review event/rule → scp049.rs / session/scp049.rs |
| `Events/Scp0492/Consumed.cs` | `typeof(ZombieConsumeAbility), nameof(ZombieConsumeAbility.ServerComplete) (L32)`; EventPatch: `typeof(Handlers.Scp0492), nameof(Handlers.Scp0492.ConsumedCorpse)`; Transpiler | review event/rule → scp0492.rs / session/scp0492.rs |
| `Events/Scp0492/Consuming.cs` | `typeof(ZombieConsumeAbility), nameof(ZombieConsumeAbility.ServerValidateBegin) (L31)`; EventPatch: `typeof(Handlers.Scp0492), nameof(Handlers.Scp0492.ConsumingCorpse)`; Transpiler | review event/rule → scp0492.rs / session/scp0492.rs |
| `Events/Scp0492/TriggeringBloodlustEvent.cs` | `typeof(ZombieBloodlustAbility), nameof(ZombieBloodlustAbility.AnyTargets) (L28)`; EventPatch: `typeof(Handlers.Scp0492), nameof(Handlers.Scp0492.TriggeringBloodlust)`; Transpiler | review event/rule → scp0492.rs / session/scp0492.rs |
| `Events/Scp079/ChangingCamera.cs` | `typeof(Scp079CurrentCameraSync), nameof(Scp079CurrentCameraSync.ServerProcessCmd) (L35)`; EventPatch: `typeof(Scp079), nameof(Scp079.ChangingCamera)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/ChangingSpeakerStatus.cs` | `typeof(VoiceModuleBase), nameof(VoiceModuleBase.ServerIsSending), MethodType.Setter (L32)`; EventPatch: `typeof(Scp079), nameof(Scp079.ChangingSpeakerStatus)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/ElevatorTeleporting.cs` | `typeof(Scp079ElevatorStateChanger), nameof(Scp079ElevatorStateChanger.ServerProcessCmd) (L32)`; EventPatch: `typeof(Scp079), nameof(Scp079.ElevatorTeleporting)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/GainingExperience.cs` | `typeof(Scp079TierManager), nameof(Scp079TierManager.ServerGrantExperience) (L33)`; EventPatch: `typeof(Scp079), nameof(Scp079.GainingExperience)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/GainingLevel.cs` | `typeof(Scp079TierManager), nameof(Scp079TierManager.AccessTierIndex), MethodType.Setter (L32)`; EventPatch: `typeof(Scp079), nameof(Scp079.GainingLevel)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/InteractingTesla.cs` | `typeof(Scp079TeslaAbility), nameof(Scp079TeslaAbility.ServerProcessCmd) (L34)`; EventPatch: `typeof(Scp079), nameof(Scp079.InteractingTesla)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/LockingDown.cs` | `typeof(Scp079LockdownRoomAbility), nameof(Scp079LockdownRoomAbility.ServerProcessCmd) (L35)`; EventPatch: `typeof(Scp079), nameof(Scp079.LockingDown)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/Lost.cs` | `typeof(Scp079LostSignalHandler), nameof(Scp079LostSignalHandler.ServerLoseSignal) (L31)`; EventPatch: `typeof(Scp079), nameof(Scp079.LosingSignal)`; `typeof(Scp079), nameof(Scp079.LostSignal)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/Pinging.cs` | `typeof(Scp079PingAbility), nameof(Scp079PingAbility.ServerProcessCmd) (L32)`; EventPatch: `typeof(Handlers.Scp079), nameof(Handlers.Scp079.Pinging)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/Recontain.cs` | `typeof(Scp079Recontainer), nameof(Scp079Recontainer.TryKill079) (L31)`; EventPatch: `typeof(Scp079), nameof(Scp079.Recontained)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/Recontaining.cs` | `typeof(Scp079Recontainer), nameof(Scp079Recontainer.Recontain) (L29)`; EventPatch: `typeof(Scp079), nameof(Scp079.Recontaining)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/RoomBlackout.cs` | `typeof(Scp079BlackoutRoomAbility), nameof(Scp079BlackoutRoomAbility.ServerProcessCmd) (L27)`; EventPatch: `typeof(Handlers.Scp079), nameof(Handlers.Scp079.RoomBlackout)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/TriggeringDoor.cs` | `typeof(Scp079DoorStateChanger), nameof(Scp079DoorStateChanger.ServerProcessCmd) (L33)`; EventPatch: `typeof(Scp079), nameof(Scp079.TriggeringDoor)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp079/ZoneBlackout.cs` | `typeof(Scp079BlackoutZoneAbility), nameof(Scp079BlackoutZoneAbility.ServerProcessCmd) (L31)`; EventPatch: `typeof(Handlers.Scp079), nameof(Handlers.Scp079.ZoneBlackout)`; Transpiler | review event/rule → scp079 / session/scp079.rs |
| `Events/Scp096/AddingTarget.cs` | `typeof(Scp096TargetsTracker), nameof(Scp096TargetsTracker.AddTarget) (L30)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.AddingTarget)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/CalmingDown.cs` | `typeof(Scp096RageManager), nameof(Scp096RageManager.ServerEndEnrage) (L30)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.CalmingDown)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/Charging.cs` | `typeof(Scp096ChargeAbility), nameof(Scp096ChargeAbility.ServerProcessCmd) (L32)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.Charging)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/Enraging.cs` | `typeof(Scp096RageManager), nameof(Scp096RageManager.ServerEnrage) (L30)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.Enraging)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/RemovingTarget.cs` | `typeof(Scp096TargetsTracker) (L30)`; `nameof(Scp096TargetsTracker.RemoveTarget) (L33)`; `nameof(Scp096TargetsTracker.ClearAllTargets) (L102)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.RemovingTarget)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/StartPryingGate.cs` | `typeof(Scp096PrygateAbility), nameof(Scp096PrygateAbility.ServerProcessCmd) (L34)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.StartPryingGate)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp096/TryingNotToCry.cs` | `typeof(Scp096TryNotToCryAbility), nameof(Scp096TryNotToCryAbility.ServerProcessCmd) (L32)`; EventPatch: `typeof(Handlers.Scp096), nameof(Handlers.Scp096.TryingNotToCry)`; Transpiler | review event/rule → scp096.rs / session/scp096.rs |
| `Events/Scp106/Attacking.cs` | `typeof(Scp106Attack), nameof(Scp106Attack.ServerShoot) (L28)`; EventPatch: `typeof(Handlers.Scp106), nameof(Handlers.Scp106.Attacking)`; Transpiler | review event/rule → scp106.rs / session/scp106.rs |
| `Events/Scp106/ExitStalking.cs` | `typeof(Scp106StalkAbility), nameof(Scp106StalkAbility.ServerSetStalk) (L28)`; EventPatch: `typeof(Handlers.Scp106), nameof(Handlers.Scp106.ExitStalking)`; Transpiler | review event/rule → scp106.rs / session/scp106.rs |
| `Events/Scp106/Stalking.cs` | `typeof(Scp106StalkAbility), nameof(Scp106StalkAbility.ServerProcessCmd) (L29)`; EventPatch: `typeof(Handlers.Scp106), nameof(Handlers.Scp106.Stalking)`; Transpiler | review event/rule → scp106.rs / session/scp106.rs |
| `Events/Scp106/Teleporting.cs` | `typeof(Scp106HuntersAtlasAbility), nameof(Scp106HuntersAtlasAbility.GetSafePosition) (L30)`; EventPatch: `typeof(Scp106), nameof(Scp106.Teleporting)`; Transpiler | review event/rule → scp106.rs / session/scp106.rs |
| `Events/Scp1344/Deactivating.cs` | `typeof(Scp1344Item), nameof(Scp1344Item.ServerUpdateDeactivating) (L34)`; EventPatch: `typeof(Handlers.Scp1344), nameof(Handlers.Scp1344.TryingDeactivating)`; `typeof(Handlers.Scp1344), nameof(Handlers.Scp1344.Deactivating)`; `typeof(Handlers.Scp1344), nameof(Handlers.Scp1344.Deactivated)`; Prefix | review event/rule → session/scp1344.rs |
| `Events/Scp1344/Status.cs` | `typeof(Scp1344Item), nameof(Scp1344Item.Status), MethodType.Setter (L31)`; EventPatch: `typeof(Handlers.Scp1344), nameof(Handlers.Scp1344.ChangingStatus)`; `typeof(Handlers.Scp1344), nameof(Handlers.Scp1344.ChangedStatus)`; Transpiler | review event/rule → session/scp1344.rs |
| `Events/Scp1507/AttackingDoor.cs` | `typeof(Scp1507AttackAbility), nameof(Scp1507AttackAbility.TryAttackDoor) (L28)`; EventPatch: `typeof(Handlers.Scp1507), nameof(Handlers.Scp1507.AttackingDoor)`; Transpiler | review event/rule → scp1507.rs / session/scp1507.rs |
| `Events/Scp1507/Scream.cs` | `typeof(Scp1507VocalizeAbility), nameof(Scp1507VocalizeAbility.ServerProcessCmd) (L28)`; EventPatch: `typeof(Handlers.Scp1507), nameof(Handlers.Scp1507.Screaming)`; Transpiler | review event/rule → scp1507.rs / session/scp1507.rs |
| `Events/Scp1507/SpawningFlamingos.cs` | `typeof(Scp1507Spawner), nameof(Scp1507Spawner.Spawn) (L29)`; EventPatch: `typeof(Handlers.Scp1507), nameof(Handlers.Scp1507.SpawningFlamingos)`; Transpiler | review event/rule → scp1507.rs / session/scp1507.rs |
| `Events/Scp1507/TapeUsing.cs` | `typeof(TapeItem), nameof(TapeItem.ServerProcessCmd) (L28)`; EventPatch: `typeof(Handlers.Scp1507), nameof(Handlers.Scp1507.UsingTape)`; Transpiler | review event/rule → scp1507.rs / session/scp1507.rs |
| `Events/Scp1509/InspectingAndTriggeringAttack.cs` | `typeof(Scp1509Item), nameof(Scp1509Item.ServerProcessCmd) (L29)`; EventPatch: `typeof(Handlers.Scp1509), nameof(Handlers.Item.InspectingItem)`; `typeof(Handlers.Scp1509), nameof(Handlers.Item.InspectedItem)`; `typeof(Handlers.Scp1509), nameof(Handlers.Scp1509.TriggeringAttack)`; Transpiler | review event/rule → scp1509.rs / session/scp1509.rs |
| `Events/Scp1509/Resurrecting.cs` | `typeof(Scp1509Item), nameof(Scp1509Item.ServerApplyResurrectEffects) (L27)`; EventPatch: `typeof(Handlers.Scp1509), nameof(Handlers.Scp1509.Resurrecting)`; Transpiler | review event/rule → scp1509.rs / session/scp1509.rs |
| `Events/Scp173/BeingObserved.cs` | `typeof(Scp173ObserversTracker), nameof(Scp173ObserversTracker.IsObservedBy), typeof(ReferenceHub), typeof(float) (L34)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.BeingObserved)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp173/Blinking.cs` | `typeof(Scp173BlinkTimer), nameof(Scp173BlinkTimer.ServerBlink) (L35)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.Blinking)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp173/BlinkingRequest.cs` | `typeof(Scp173TeleportAbility), nameof(Scp173TeleportAbility.ServerProcessCmd) (L32)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.BlinkingRequest)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp173/Observers.cs` | `typeof(Scp173ObserversTracker), nameof(Scp173ObserversTracker.UpdateObserver) (L29)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.AddingObserver)`; `typeof(Handlers.Scp173), nameof(Handlers.Scp173.RemovedObserver)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp173/PlacingTantrum.cs` | `typeof(Scp173TantrumAbility), nameof(Scp173TantrumAbility.ServerProcessCmd) (L31)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.PlacingTantrum)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp173/UsingBreakneckSpeeds.cs` | `typeof(Scp173BreakneckSpeedsAbility), nameof(Scp173BreakneckSpeedsAbility.IsActive), MethodType.Setter (L30)`; EventPatch: `typeof(Handlers.Scp173), nameof(Handlers.Scp173.UsingBreakneckSpeeds)`; Transpiler | review event/rule → scp173.rs |
| `Events/Scp244/DamagingScp244.cs` | `typeof(Scp244DeployablePickup), nameof(Scp244DeployablePickup.Damage) (L31)`; EventPatch: `typeof(Scp244), nameof(Scp244.DamagingScp244)`; Transpiler | review event/rule → scp244.rs / scp244 / session/scp244.rs |
| `Events/Scp244/UpdateScp244.cs` | `typeof(Scp244DeployablePickup), nameof(Scp244DeployablePickup.UpdateRange) (L31)`; EventPatch: `typeof(Scp244), nameof(Scp244.OpeningScp244)`; Transpiler | review event/rule → scp244.rs / scp244 / session/scp244.rs |
| `Events/Scp244/UsingScp244.cs` | `typeof(Scp244Item), nameof(Scp244Item.ServerOnUsingCompleted) (L32)`; EventPatch: `typeof(Scp244), nameof(Scp244.UsingScp244)`; Transpiler | review event/rule → scp244.rs / scp244 / session/scp244.rs |
| `Events/Scp2536/FindingPosition.cs` | `typeof(Scp2536Controller), nameof(Scp2536Controller.CanFindPosition) (L29)`; EventPatch: `typeof(Handlers.Scp2536), nameof(Handlers.Scp2536.FindingPosition)`; Transpiler | review event/rule → scp2536.rs |
| `Events/Scp2536/FoundPosition.cs` | `typeof(Scp2536Controller), nameof(Scp2536Controller.ServerFindTarget) (L27)`; EventPatch: `typeof(Handlers.Scp2536), nameof(Handlers.Scp2536.FoundPosition)`; Transpiler | review event/rule → scp2536.rs |
| `Events/Scp2536/GrantingGift.cs` | `typeof(Scp2536GiftController), nameof(Scp2536GiftController.ServerGrantRandomGift) (L28)`; EventPatch: `typeof(Handlers.Scp2536), nameof(Handlers.Scp2536.GrantingGift)`; Transpiler | review event/rule → scp2536.rs |
| `Events/Scp2536/OpeningGift.cs` | `typeof(Scp2536GiftController), nameof(Scp2536GiftController.ServerInteract) (L27)`; EventPatch: `typeof(Handlers.Scp2536), nameof(Handlers.Scp2536.OpeningGift)`; Transpiler | review event/rule → scp2536.rs |
| `Events/Scp3114/Dancing.cs` | `typeof(Scp3114Dance), nameof(Scp3114Dance.ServerProcessCmd) (L29)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/Disguising.cs` | `typeof(Scp3114Disguise), nameof(Scp3114Disguise.ServerComplete) (L31)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.Disguising)`; `typeof(Scp3114), nameof(Scp3114.Disguised)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/Revealing.cs` | `typeof(Scp3114Identity), nameof(Scp3114Identity.Update) (L32)`; `typeof(Scp3114Reveal), nameof(Scp3114Reveal.ServerProcessCmd) (L122)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.Revealed)`; `typeof(Scp3114), nameof(Scp3114.Revealing)`; `typeof(Scp3114), nameof(Scp3114.Revealed)`; `typeof(Scp3114), nameof(Scp3114.Revealing)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/Slapped.cs` | `typeof(Scp3114Slap), nameof(Scp3114Slap.DamagePlayers) (L30)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.Slapped)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/Strangling.cs` | `typeof(Scp3114Strangle), nameof(Scp3114Strangle.ProcessAttackRequest) (L28)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.Strangling)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/TryUseBody.cs` | `typeof(Scp3114Disguise), nameof(Scp3114Disguise.ServerValidateBegin) (L30)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.TryUseBody)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp3114/VoiceLines.cs` | `typeof(Scp3114VoiceLines), nameof(Scp3114VoiceLines.ServerPlayConditionally) (L30)`; EventPatch: `typeof(Scp3114), nameof(Scp3114.VoiceLines)`; Transpiler | review event/rule → scp3114.rs / session/scp3114.rs |
| `Events/Scp330/DroppingCandy.cs` | `typeof(Scp330NetworkHandler), nameof(Scp330NetworkHandler.ServerDropCandy) (L35)`; EventPatch: `typeof(Scp330), nameof(Scp330.DroppingScp330)`; Transpiler | review event/rule → scp330.rs / session/scp330.rs |
| `Events/Scp330/EatingScp330.cs` | `typeof(Scp330Bag), nameof(Scp330Bag.ServerOnUsingCompleted) (L33)`; EventPatch: `typeof(Scp330), nameof(Scp330.EatingScp330)`; `typeof(Scp330), nameof(Scp330.EatenScp330)`; Transpiler | review event/rule → scp330.rs / session/scp330.rs |
| `Events/Scp330/InteractingScp330.cs` | `typeof(Scp330Interobject), nameof(Scp330Interobject.ServerInteract) (L35)`; EventPatch: `typeof(Handlers.Scp330), nameof(Handlers.Scp330.InteractingScp330)`; Transpiler | review event/rule → scp330.rs / session/scp330.rs |
| `Events/Scp559/Interacting.cs` | `typeof(Scp559Cake), nameof(Scp559Cake.ServerInteract) (L27)`; EventPatch: `typeof(Handlers.Scp559), nameof(Handlers.Scp559.Interacting)`; Transpiler | review event/rule → scp559.rs |
| `Events/Scp559/Spawning.cs` | `typeof(Scp559Cake), nameof(Scp559Cake.SetPosition) (L27)`; EventPatch: `typeof(Handlers.Scp559), nameof(Handlers.Scp559.Spawning)`; Transpiler | review event/rule → scp559.rs |
| `Events/Scp914/InteractingEvents.cs` | `typeof(Scp914Controller), nameof(Scp914Controller.ServerInteract) (L30)`; EventPatch: `typeof(Scp914), nameof(Scp914.ChangingKnobSetting)`; `typeof(Scp914), nameof(Scp914.Activating)`; Transpiler | review event/rule → scp914.rs / session/scp914.rs |
| `Events/Scp914/UpgradedPickup.cs` | `typeof(Scp914Upgrader), nameof(Scp914Upgrader.ProcessPickup) (L30)`; EventPatch: `typeof(Scp914), nameof(Scp914.UpgradedPickup)`; Transpiler | review event/rule → scp914.rs / session/scp914.rs |
| `Events/Scp914/UpgradedPlayer.cs` | `typeof(Scp914Upgrader), nameof(Scp914Upgrader.ProcessPlayer) (L35)`; EventPatch: `typeof(Scp914), nameof(Scp914.UpgradedInventoryItem)`; Transpiler | review event/rule → scp914.rs / session/scp914.rs |
| `Events/Scp914/UpgradingPickup.cs` | `typeof(Scp914Upgrader), nameof(Scp914Upgrader.ProcessPickup) (L30)`; EventPatch: `typeof(Scp914), nameof(Scp914.UpgradingPickup)`; Transpiler | review event/rule → scp914.rs / session/scp914.rs |
| `Events/Scp914/UpgradingPlayer.cs` | `typeof(Scp914Upgrader), nameof(Scp914Upgrader.ProcessPlayer) (L35)`; EventPatch: `typeof(Scp914), nameof(Scp914.UpgradingPlayer)`; `typeof(Scp914), nameof(Scp914.UpgradingInventoryItem)`; Transpiler | review event/rule → scp914.rs / session/scp914.rs |
| `Events/Scp939/Clawed.cs` | `typeof(Scp939ClawAbility), nameof(Scp939ClawAbility.ServerProcessCmd) (L27)`; EventPatch: `typeof(Handlers.Scp939), nameof(Handlers.Scp939.Clawed)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/CreatedAmnesticCloud.cs` | `typeof(Scp939AmnesticCloudInstance), nameof(Scp939AmnesticCloudInstance.State), MethodType.Setter (L29)`; EventPatch: `typeof(Scp939), nameof(Scp939.UpdatedCloudState)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/Focus.cs` | `typeof(Scp939FocusKeySync), nameof(Scp939FocusKeySync.ServerProcessCmd) (L30)`; EventPatch: `typeof(Scp939), nameof(Scp939.ChangingFocus)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/Lunge.cs` | `typeof(Scp939LungeAbility), nameof(Scp939LungeAbility.TriggerLunge) (L28)`; EventPatch: `typeof(Scp939), nameof(Scp939.Lunging)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlacedAmnesticCloud.cs` | `typeof(Scp939AmnesticCloudAbility), nameof(Scp939AmnesticCloudAbility.OnStateEnabled) (L27)`; EventPatch: `typeof(Scp939), nameof(Scp939.PlacedAmnesticCloud)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlacingAmnesticCloud.cs` | `typeof(Scp939AmnesticCloudAbility), nameof(Scp939AmnesticCloudAbility.ServerProcessCmd) (L30)`; EventPatch: `typeof(Scp939), nameof(Scp939.PlacingAmnesticCloud)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlacingMimicPoint.cs` | `typeof(MimicPointController), nameof(MimicPointController.ServerProcessCmd) (L27)`; EventPatch: `typeof(Handlers.Scp939), nameof(Handlers.Scp939.PlacingMimicPoint)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlayingFootstep.cs` | `typeof(FootstepRippleTrigger), nameof(FootstepRippleTrigger.OnFootstepPlayed) (L31)`; EventPatch: `typeof(Scp939), nameof(Scp939.PlayingFootstep)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlayingSound.cs` | `typeof(EnvironmentalMimicry), nameof(EnvironmentalMimicry.ServerProcessCmd) (L31)`; EventPatch: `typeof(Scp939), nameof(Scp939.PlayingSound)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/PlayingVoice.cs` | `typeof(MimicryRecorder), nameof(MimicryRecorder.ServerProcessCmd) (L31)`; EventPatch: `typeof(Scp939), nameof(Scp939.PlayingVoice)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/SavingVoice.cs` | `typeof(MimicryRecorder), nameof(MimicryRecorder.OnAnyPlayerKilled) (L29)`; EventPatch: `typeof(Scp939), nameof(Scp939.SavingVoice)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Scp939/ValidatingVisibility.cs` | `typeof(Scp939VisibilityController), nameof(Scp939VisibilityController.ValidateVisibility) (L35)`; EventPatch: `typeof(Handlers.Scp939), nameof(Handlers.Scp939.ValidatingVisibility)`; Transpiler | review event/rule → scp939.rs / session/scp939.rs |
| `Events/Server/AddingUnitName.cs` | `typeof(NamingRulesManager), nameof(NamingRulesManager.ServerGenerateName) (L28)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.AddingUnitName)`; Transpiler | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Server/ChoosingStartTeamQueue.cs` | `typeof(RoleAssigner), nameof(RoleAssigner.OnRoundStarted) (L26)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.ChoosingStartTeamQueue)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/CompletingObjective.cs` | `typeof(FactionObjectiveBase), nameof(FactionObjectiveBase.ServerSendUpdate) (L26)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.CompletingObjective)`; Transpiler | review event/rule → session/objectives.rs / objectives.rs |
| `Events/Server/Reporting.cs` | `typeof(CheaterReport), @"UserCode_CmdReport__UInt32__String__Byte[]__Boolean" (L32)`; EventPatch: `typeof(Server), nameof(Server.ReportingCheater)`; `typeof(Server), nameof(Server.LocalReporting)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Server/RespawningTeam.cs` | `typeof(WaveSpawner), nameof(WaveSpawner.SpawnWave) (L34)`; EventPatch: `typeof(Server), nameof(Server.RespawningTeam)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/RestartingRound.cs` | `typeof(RoundRestart), nameof(RoundRestart.IsRoundRestarting), MethodType.Setter (L33)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.RestartingRound)`; Prefix | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/RoundEnd.cs` | dynamic/inspect; Transpiler, TargetMethod | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/RoundStarting.cs` | dynamic/inspect; Transpiler, TargetMethod | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/SelectingRespawnTeam.cs` | `typeof(WaveManager), nameof(WaveManager.InitiateRespawn) (L26)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.SelectingRespawnTeam)`; Transpiler | review event/rule → session.rs / roles.rs / respawn.rs / round_end.rs |
| `Events/Server/Unban.cs` | `typeof(BanHandler), nameof(BanHandler.RemoveBan) (L29)`; `typeof(BanHandler), nameof(BanHandler.ValidateBans), typeof(BanHandler.BanType) (L96)`; EventPatch: `typeof(Handlers.Server), nameof(Handlers.Server.Unbanning)`; `typeof(Handlers.Server), nameof(Handlers.Server.Unbanned)`; Transpiler | review event/rule → sl-auth / slrusted/main.rs / admin |
| `Events/Server/WaitingForPlayers.cs` | `typeof(ReferenceHub), nameof(ReferenceHub.Start) (L20)`; Postfix | review event/rule → Owner subsystem — locate at implementation gate |
| `Events/Warhead/ChangingLeverStatus.cs` | `typeof(AlphaWarheadNukesitePanel), nameof(AlphaWarheadNukesitePanel.ServerInteract) (L30)`; EventPatch: `typeof(Warhead), nameof(Warhead.ChangingLeverStatus)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |
| `Events/Warhead/DeadmanSwitchStart.cs` | `typeof(DeadmanSwitch), nameof(DeadmanSwitch.InitiateProtocol) (L26)`; EventPatch: `typeof(Warhead), nameof(Warhead.DeadmanSwitchInitiating)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |
| `Events/Warhead/Detonation.cs` | `typeof(AlphaWarheadController), nameof(AlphaWarheadController.Detonate) (L27)`; EventPatch: `typeof(Warhead), nameof(Warhead.Detonated)`; `typeof(Warhead), nameof(Warhead.Detonating)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |
| `Events/Warhead/Starting.cs` | `typeof(AlphaWarheadController), nameof(AlphaWarheadController.StartDetonation) (L27)`; EventPatch: `typeof(Handlers.Warhead), nameof(Handlers.Warhead.Starting)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |
| `Events/Warhead/Stopping.cs` | `typeof(AlphaWarheadController), nameof(AlphaWarheadController.CancelDetonation), typeof(ReferenceHub) (L29)`; EventPatch: `typeof(Warhead), nameof(Warhead.Stopping)`; Transpiler | review event/rule → session/warhead.rs / warhead.rs |

#### Generic

| Файл | Target / EventPatch / признаки | Задача SLForge |
|---|---|---|
| `Generic/AirlockListAdd.cs` | `typeof(AirlockController), nameof(AirlockController.Start) (L19)`; `typeof(AirlockController), nameof(AirlockController.OnDestroy) (L31)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/AmmoDrain.cs` | `typeof(AutomaticActionModule) (L35)`; `nameof(AutomaticActionModule.ServerShoot) (L87)`; `nameof(AutomaticActionModule.ServerCycleAction) (L129)` (+2); Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/CameraList.cs` | `typeof(Scp079InteractableBase), nameof(Scp079InteractableBase.OnRegistered) (L30)`; `typeof(Scp079InteractableBase), nameof(Scp079InteractableBase.OnDestroy) (L76)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/CanScp049SenseTutorial.cs` | `typeof(Scp049SenseAbility), nameof(Scp049SenseAbility.CanFindTarget) (L29)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/CoffeeListAdd.cs` | `typeof(global::Coffee), nameof(global::Coffee.Start) (L17)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/CommandLogging.cs` | `typeof(CommandProcessor), nameof(CommandProcessor.ProcessQuery) (L29)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/CurrentHint.cs` | `typeof(HintDisplay), nameof(HintDisplay.Show) (L25)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/DestroyRecontainerInstance.cs` | `typeof(Scp079Recontainer), nameof(Scp079Recontainer.OnDestroy) (L25)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/DoorList.cs` | `typeof(DoorVariant), nameof(DoorVariant.RegisterRooms) (L30)`; `typeof(DoorVariant), nameof(DoorVariant.OnDestroy) (L100)`; Prefix, Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/GeneratorList.cs` | `typeof(Scp079Generator), nameof(Scp079Generator.Start) (L26)`; `typeof(Scp079Generator), nameof(Scp079Generator.OnDestroy) (L53)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/GetCustomAmmoLimit.cs` | `typeof(InventoryLimits), nameof(InventoryLimits.GetAmmoLimit), new Type[] { typeof(ItemType), typeof(ReferenceHub) } (L23)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/GetCustomCategoryLimit.cs` | `typeof(InventoryLimits), nameof(InventoryLimits.GetCategoryLimit), new Type[] { typeof(ItemCategory), typeof(ReferenceHub), } (L22)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/GhostModePatch.cs` | `typeof(FpcServerPositionDistributor), nameof(FpcServerPositionDistributor.WriteAll) (L27)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/HazardList.cs` | `typeof(EnvironmentalHazard), nameof(EnvironmentalHazard.Start) (L22)`; `typeof(EnvironmentalHazard), nameof(EnvironmentalHazard.OnDestroy) (L25)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/IndividualFriendlyFire.cs` | `typeof(HitboxIdentity), nameof(HitboxIdentity.IsDamageable), typeof(ReferenceHub), typeof(ReferenceHub) (L173)`; `typeof(AttackerDamageHandler), nameof(AttackerDamageHandler.ProcessDamage) (L213)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/InitRecontainerInstance.cs` | `typeof(Scp079Recontainer), nameof(Scp079Recontainer.Start) (L25)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomItemNameDetailData.cs` | `typeof(CustomItemNameDetail) (L17)`; `nameof(CustomItemNameDetail.WriteNewItem) (L20)`; `nameof(CustomItemNameDetail.WriteNewPickup) (L28)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomLabelDetailData.cs` | `typeof(CustomLabelDetail) (L17)`; `nameof(CustomLabelDetail.WriteNewItem) (L20)`; `nameof(CustomLabelDetail.WriteNewPickup) (L29)`; Prefix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomPermsDetailData.cs` | `typeof(CustomPermsDetail), nameof(CustomPermsDetail.WriteCustom) (L18)`; Prefix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomRankDetailData.cs` | `typeof(CustomRankDetail) (L20)`; `nameof(CustomRankDetail.WriteNewItem) (L23)`; `nameof(CustomRankDetail.WriteNewPickup) (L31)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomSerialNumberDetailData.cs` | `typeof(CustomSerialNumberDetail) (L17)`; `nameof(CustomSerialNumberDetail.WriteNewItem) (L20)`; `nameof(CustomSerialNumberDetail.WriteNewPickup) (L28)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomTintDetailData.cs` | `typeof(CustomTintDetail) (L17)`; `nameof(CustomTintDetail.WriteNewItem) (L20)`; `nameof(CustomTintDetail.WriteNewPickup) (L28)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/CustomWearDetailData.cs` | `typeof(CustomWearDetail) (L17)`; `nameof(CustomWearDetail.WriteNewItem) (L20)`; `nameof(CustomWearDetail.WriteNewPickup) (L28)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/KeycardDetails/NameTagDetailData.cs` | `typeof(NametagDetail) (L18)`; `nameof(NametagDetail.WriteNewItem) (L21)`; `nameof(NametagDetail.WriteNewPickup) (L28)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/LastTarget.cs` | `typeof(LastHumanTracker), nameof(LastHumanTracker.TryGetLastTarget) (L24)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/LiftList.cs` | `typeof(ElevatorChamber), nameof(ElevatorChamber.Start) (L22)`; `typeof(ElevatorChamber), nameof(ElevatorChamber.OnDestroy) (L25)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/LockerList.cs` | `typeof(SpawnableStructure), nameof(SpawnableStructure.Start) (L25)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/MapLayoutGetter.cs` | `typeof(MapGeneration.AtlasZoneGenerator), nameof(MapGeneration.AtlasZoneGenerator.Generate) (L24)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/OfflineModeIds.cs` | `typeof(PlayerAuthenticationManager), nameof(PlayerAuthenticationManager.Start) (L23)`; `typeof(PlayerAuthenticationManager), nameof(PlayerAuthenticationManager.Start) (L53)`; `typeof(ReferenceHub), nameof(ReferenceHub.Start) (L100)` (+1); Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/ParseVisionInformation.cs` | `typeof(Scp096TargetsTracker), nameof(Scp096TargetsTracker.IsObservedBy) (L30)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/PickupControlPatch.cs` | `typeof(InventoryExtensions), nameof(InventoryExtensions.ServerCreatePickup), typeof(ItemBase), typeof(PickupSyncInfo), typeof(Vector3), typeof(Quaternion), typeof(bool), typeof(Action<ItemPickupBase>) (L36)`; `typeof(ItemDistributor), nameof(ItemDistributor.SpawnPickup) (L72)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/PocketDimensionTeleportList.cs` | `typeof(PocketDimensionTeleport), nameof(PocketDimensionTeleport.Awake) (L21)`; `typeof(PocketDimensionTeleport), nameof(PocketDimensionTeleport.OnDestroy) (L24)`; inspect | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/RoleSyncCallerCheck.cs` | `typeof(PlayerRoleManager), nameof(PlayerRoleManager.SendNewRoleInfo) (L23)`; Prefix, Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/RoleSyncExtraFunctionality.cs` | `typeof(FpcServerPositionDistributor), nameof(FpcServerPositionDistributor.WriteAll) (L25)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/RoomLightControllersList.cs` | `typeof(RoomLightController), nameof(RoomLightController.Start) (L18)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/RoomList.cs` | `typeof(RoomIdentifier), nameof(RoomIdentifier.RegisterCoords) (L30)`; `typeof(RoomIdentifier), nameof(RoomIdentifier.OnDestroy) (L57)`; Postfix, Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/RoundTargetCount.cs` | dynamic/inspect; Transpiler, TargetMethod | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp079Recontain.cs` | `typeof(Scp079Recontainer), nameof(Scp079Recontainer.OnServerRoleChanged) (L25)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp079Scan.cs` | `typeof(Scp079ScannerTracker), nameof(Scp079ScannerTracker.AddTarget) (L28)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp127MaxHs.cs` | `typeof(Scp127HumeModule), nameof(Scp127HumeModule.HsMax), MethodType.Getter (L18)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp173BeingLooked.cs` | `typeof(Scp173ObserversTracker), nameof(Scp173ObserversTracker.UpdateObserver) (L29)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp559List.cs` | `typeof(Scp559Cake), nameof(Scp559Cake.Start) (L20)`; Prefix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/Scp956Capybara.cs` | `typeof(Scp956Pinata), nameof(Scp956Pinata.UpdateAi) (L19)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/ServerNamePatch.cs` | `typeof(ServerConsole), nameof(ServerConsole.ReloadServerName) (L17)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/SingleUseKeycardRemainingUses.cs` | `typeof(SingleUseKeycardItem), nameof(SingleUseKeycardItem.OnUsed) (L23)`; Transpiler | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/SpeakerInRoom.cs` | `typeof(Scp079Speaker), nameof(Scp079Speaker.OnRegistered) (L20)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/StaminaRegen.cs` | `typeof(Inventory), nameof(Inventory.StaminaRegenMultiplier), MethodType.Getter (L21)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/StaminaRegenArmor.cs` | `typeof(BodyArmor), nameof(BodyArmor.StaminaRegenMultiplier), MethodType.Getter (L21)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/StaminaUsage.cs` | `typeof(Inventory), nameof(Inventory.StaminaUsageMultiplier), MethodType.Getter (L21)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/TeslaList.cs` | `typeof(TeslaGateController), nameof(TeslaGateController.Start) (L17)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/WearableArmorPatch.cs` | `typeof(WearableSync), nameof(WearableSync.OnHubAdded) (L19)`; Prefix | review lifecycle/cache/network/helpers; no blind patch port |
| `Generic/WorkstationListAdd.cs` | `typeof(WorkstationController), nameof(WorkstationController.Start) (L19)`; `typeof(WorkstationController), nameof(WorkstationController.OnDestroy) (L31)`; Postfix | review lifecycle/cache/network/helpers; no blind patch port |

#### Fixes

| Файл | Target / EventPatch / признаки | Задача SLForge |
|---|---|---|
| `Fixes/Fix106ItemManager.cs` | `typeof(Scp106PocketItemManager), nameof(Scp106PocketItemManager.GetRandomValidSpawnPosition) (L23)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/Fix106RegenerationWithScp244.cs` | `typeof(Hypothermia), nameof(Hypothermia.Update) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/Fix1344Dupe.cs` | `typeof(Scp1344Item), nameof(Scp1344Item.OnPlayerInventoryDropped) (L26)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixCapturePosition.cs` | `typeof(PocketCorroding), nameof(PocketCorroding.CapturePosition), MethodType.Getter (L21)`; Postfix | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixEffectOrder.cs` | `typeof(StatusEffectBase), nameof(StatusEffectBase.ServerSetState) (L29)`; Transpiler, TargetMethods | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixElevatorChamberAwake.cs` | `typeof(ElevatorChamber), nameof(ElevatorChamber.Awake) (L18)`; Postfix | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixNWFlashbangDuration.cs` | `typeof(Flashed), nameof(Flashed.IntensityChanged) (L22)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixOnAddedBeingCallAfterOnRemoved.cs` | `typeof(InventoryExtensions), nameof(InventoryExtensions.ServerAddItem) (L34)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixPickupPreviousOwner.cs` | `typeof(InventoryExtensions), nameof(InventoryExtensions.ServerDropAmmo) (L26)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FixScp1507DestroyingDoor.cs` | `typeof(Scp1507AttackAbility), nameof(Scp1507AttackAbility.TryAttackDoor) (L25)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/FootprintConstructorFix.cs` | `typeof(Footprint), MethodType.Constructor, typeof(ReferenceHub) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/GetAmmoLimitFix.cs` | `typeof(InventoryLimits), nameof(InventoryLimits.GetAmmoLimit), new Type[] { typeof(InventorySystem.Items.Armor.BodyArmor), typeof(ItemType), } (L22)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/GrenadePropertiesFix.cs` | `typeof(ThrowableItem), nameof(ThrowableItem.ServerThrow), typeof(float), typeof(float), typeof(Vector3), typeof(Vector3) (L30)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/Jailbird914CoarseFix.cs` | `typeof(JailbirdDeteriorationTracker), nameof(JailbirdDeteriorationTracker.Setup) (L28)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/KillPlayer.cs` | `typeof(PlayerStats), nameof(PlayerStats.KillPlayer) (L25)`; Prefix | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/LockerFixes.cs` | `typeof(LockerChamber), nameof(LockerChamber.OnFirstTimeOpen) (L26)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/NWFixDetonationTimer.cs` | `typeof(AlphaWarheadController), nameof(AlphaWarheadController.Start) (L20)`; Postfix | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/NWFixScp096BreakingDoor.cs` | `typeof(Scp096HitHandler), nameof(Scp096HitHandler.CheckDoorHit) (L28)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/NameTagDetailFix.cs` | `typeof(NametagDetail), nameof(NametagDetail.WriteNewPickup) (L25)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/RemoteAdminNpcCommandAddToDictionaryFix.cs` | `typeof(SpawnDummyCommand), nameof(SpawnDummyCommand.Execute) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/RoleChangedPatch.cs` | `typeof(InventoryItemProvider), nameof(InventoryItemProvider.RoleChanged) (L24)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/Scp127TryGetCurPairFix.cs` | `typeof(Scp127Hitscan), nameof(Scp127Hitscan.TryGetCurPair) (L23)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/Scp3114FriendlyFireFix.cs` | `typeof(Scp2176Projectile), nameof(Scp2176Projectile.ServerShatter) (L32)`; `typeof(CollisionDetectionPickup), nameof(CollisionDetectionPickup.ProcessCollision) (L77)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/ServerHubMicroHidFix.cs` | `typeof(CycleSyncModule), nameof(CycleSyncModule.Update) (L24)`; Prefix | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/ThrownCustomKeycardFix.cs` | `typeof(KeycardPickup), nameof(KeycardPickup.ProcessCollision) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/TryRaycastRoomFix.cs` | `typeof(RoomUtils), nameof(RoomUtils.TryRaycastRoom) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/VisionInformationFix.cs` | `typeof(VisionInformation), nameof(VisionInformation.CheckIsInDarkness) (L27)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |
| `Fixes/VoiceChatMutesClear.cs` | `typeof(VoiceChatMutes), nameof(VoiceChatMutes.LoadMutes) (L24)`; Transpiler | review native invariant vs already fixed Rust behavior; no event by default |

#### CustomItems

| Файл | Target / EventPatch / признаки | Задача SLForge |
|---|---|---|
| `Exiled.CustomItems/Patches/PlayerInventorySee.cs` | `typeof(PlayerInventoryCommand), nameof(PlayerInventoryCommand.Execute) (L31)`; Transpiler | custom item registry / validated inventory action |

## Приложение C. Каталог обёрток и публичных типов

Индекс всех C# файлов в выбранных директориях. Имена членов извлечены из строк публичных объявлений; перегрузки объединены по имени, вложенные типы/многострочные объявления/унаследованные члены могут не попасть. Не обещание переносить каждое свойство: SDK проектируется через value DTO/handles/команды. `Base`, `ReferenceHub`, `UnityEngine.*`, `NetworkIdentity` и прочие реальные Unity типы не должны пересечь Rust ABI.

### LabAPI 14.2.8 Wrappers (126 файлов)

| Файл | Найденные имена публичных методов и свойств (без перегрузок) |
|---|---|
| `AdminToy.cs` | `Prefab`, `Dictionary`, `List`, `Base`, `GameObject`, `Transform`, `IsDestroyed`, `Position`, `Rotation`, `Scale`, `Parent`, `MovementSmoothing`, `IsStatic`, `SyncInterval`, `Get`, `TryGet`, `Spawn`, `Destroy` |
| `AdrenalineItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `AmmoItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `AmmoPickup.cs` | `Dictionary`, `List`, `Base`, `Ammo`, `Get` |
| `AmnesticCloudHazard.cs` | `Dictionary`, `List`, `SyncedPosition`, `VisualSize`, `PauseDuration`, `AmnesiaDuration`, `Owner`, `State`, `Base`, `Spawn`, `Get`, `Pause` |
| `Announcer.cs` | `IsSpeaking`, `LineDatabase`, `AllLines`, `CollectionNames`, `IsValid`, `CalculateDuration`, `Message`, `GlitchyMessage`, `ScpTermination`, `Clear`, `ConvertTeam`, `ConvertNumber`, `ConvertScp` |
| `AntiScp207Item.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `BaseGameItemProcessor.cs` | `Processor`, `UsePickupMethodOnly`, `UpgradeItem`, `UpgradePickup` |
| `BodyArmorItem.cs` | `Dictionary`, `List`, `Base`, `RemoveExcessOnDrop`, `IsMovementModifierActive`, `ActualMovementSpeedMultiplier`, `IsStaminaModifierActive`, `ActualStaminaUsageMultiplier`, `Get` |
| `BodyArmorPickup.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `BreakableDoor.cs` | `Dictionary`, `List`, `Base`, `Is106Passable`, `MaxHealth`, `Health`, `IsBroken`, `IgnoreDamageSources`, `Get`, `TryDamage`, `TryBreak`, `TryRepair` |
| `BulkheadDoor.cs` | `Dictionary`, `List`, `Base`, `Crusher`, `Get` |
| `Camera.cs` | `Dictionary`, `List`, `Base`, `GameObject`, `Position`, `Rotation`, `Room`, `Zoom`, `IsBeingUsed`, `Get`, `TryGet`, `ToString` |
| `CameraToy.cs` | `Dictionary`, `List`, `Base`, `Camera`, `Label`, `Room`, `VerticalConstraints`, `HorizontalConstraint`, `ZoomConstraints`, `Create`, `Get`, `TryGet` |
| `CapybaraToy.cs` | `Dictionary`, `List`, `Base`, `CollidersEnabled`, `Create`, `Get` |
| `Cassie.cs` | `IsSpeaking`, `LineDatabase`, `AllLines`, `CollectionNames`, `IsValid`, `CalculateDuration`, `Message`, `GlitchyMessage`, `ScpTermination`, `Clear`, `ConvertTeam`, `ConvertNumber`, `ConvertScp` |
| `ChaosWave.cs` | `Base`, `LogicerPercent`, `ShotgunPercent`, `MaxWaveSize` |
| `CheckpointDoor.cs` | `Dictionary`, `List`, `Base`, `SequenceController`, `SubDoors`, `IsSubOpened`, `IsBroken`, `MaxHealth`, `Health`, `SequenceState`, `OpenTime`, `WarningTime`, `HealthPercent`, `Get`, `PlayWarningSound`, `TryDamage`, `TryBreak` |
| `CoinItem.cs` | `Dictionary`, `List`, `Base`, `LastFlipResult`, `LastFlipTime`, `Get` |
| `ConsumableItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `DecayableHazard.cs` | `Dictionary`, `List`, `DecaySpeed`, `LiveDuration`, `Elapsed`, `Base`, `Get`, `Destroy` |
| `Decontamination.cs` | `Status`, `IsDecontaminating`, `ServerTime`, `RoundStartTime`, `Offset`, `ElevatorsText` |
| `Door.cs` | `List`, `IsDestroyed`, `Base`, `DoorName`, `NameTag`, `Rooms`, `Zone`, `IsOpened`, `CanInteract`, `ExactState`, `IsLocked`, `LockReason`, `Permissions`, `Bypass2176`, `Transform`, `GameObject`, `Position`, `Rotation`, `Get`, `Lock`, `PlayLockBypassDeniedSound`, `PlayPermissionDeniedAnimation`, `ToString` |
| `DoorCrusher.cs` | `Base`, `MaxThreshold`, `MinThreshold`, `DeathCollider`, `ScpDamage`, `IgnoreScps`, `DoorCrusher` |
| `DummyDoor.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Elevator.cs` | `Dictionary`, `List`, `Base`, `Doors`, `Rooms`, `CurrentDestination`, `CurrentDestinationLevel`, `NextDestination`, `NextDestinationLevel`, `IsReady`, `GoingUp`, `Group`, `CurrentSequence`, `WorldSpaceBounds`, `WorldSpaceRelativeBounds`, `AnyDoorLockedReason`, `AllDoorsLockedReason`, `DynamicAdminLock`, `LockAll`, `UnlockAll`, `Get`, `GetByGroup`, `ToString`, `SetDestination`, `Interact`, `SendToNextFloor`, `LockAllDoors`, `UnlockAllDoors` |
| `ElevatorDoor.cs` | `Dictionary`, `List`, `Base`, `Elevator`, `Group`, `Get` |
| `ExperimentalWeaponLocker.cs` | `Dictionary`, `List`, `Base`, `Chamber`, `IsOpen`, `CanInteract`, `RequiredPermissions`, `TargetCooldown`, `AcceptableItems`, `Get`, `Fill`, `GetAllItems`, `RemoveAllItems`, `RemoveItem`, `AddItem`, `Interact`, `PlayDeniedSound` |
| `ExplosiveGrenadeProjectile.cs` | `Dictionary`, `List`, `Base`, `DetectionMask`, `MaxRadius`, `ScpDamageMultiplier`, `Get` |
| `FirearmItem.cs` | `Dictionary`, `List`, `Base`, `Weight`, `Length`, `BaseWeight`, `BaseLength`, `IsReloading`, `IsUnloading`, `IsReloadingOrUnloading`, `CanReload`, `CanUnload`, `AmmoType`, `Cocked`, `BoltLocked`, `OpenBolt`, `Firerate`, `AttachmentsCode`, `MagazineInserted`, `StoredAmmo`, `MaxAmmo`, `ChamberedAmmo`, `ChamberMax`, `FlashlightEnabled`, `Attachments`, `Modules`, `AvailableAttachmentsNames`, `ActiveAttachments`, `Get`, `CheckAttachmentsCode`, `ValidateAttachmentsCode`, `GetCodeFromAttachmentNamesRaw`, `Reload`, `Unload` |
| `FirearmPickup.cs` | `Dictionary`, `List`, `Base`, `AttachmentCode`, `Get` |
| `FlashbangProjectile.cs` | `Dictionary`, `List`, `Base`, `BlockingMask`, `BaseBlindTime`, `Get` |
| `FlashlightItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `FlybyDetectorProjectile.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Gate.cs` | `Dictionary`, `List`, `Base`, `Is106Passable`, `Get`, `TryPry`, `Pry` |
| `Generator.cs` | `Dictionary`, `List`, `Base`, `TotalActivationTime`, `TotalDeactivationTime`, `RequiredPermissions`, `DropdownSpeed`, `ActivationReady`, `IsOpen`, `IsUnlocked`, `ActivationTime`, `Engaged`, `Activating`, `RemainingTime`, `Get`, `TryGetFromRoom`, `ServerInteract`, `PlayerDeniedBeep` |
| `Hazard.cs` | `Dictionary`, `List`, `Base`, `AffectedPlayers`, `MaxDistance`, `MaxHeightDistance`, `SourceOffset`, `IsActive`, `SourcePosition`, `IsDestroyed`, `Room`, `Spawn`, `Get`, `TryGet`, `ToString`, `IsInArea`, `Destroy` |
| `InteractableToy.cs` | `Dictionary`, `List`, `Base`, `Shape`, `InteractionDuration`, `IsLocked`, `CanSearch`, `OnInteracted`, `OnSearching`, `OnSearched`, `OnSearchAborted`, `Create`, `Get`, `TryGet` |
| `Item.cs` | `Dictionary`, `List`, `Base`, `GameObject`, `IsDestroyed`, `IsPrefab`, `Type`, `Category`, `TierFlags`, `ThrowSettings`, `AddReason`, `IsEquipped`, `CanEquip`, `CanHolster`, `CanDrop`, `CurrentOwner`, `Serial`, `Weight`, `Get`, `TryGet`, `GetAll`, `DropItem`, `MoveTo`, `ToString` |
| `ItemProcessorAdapter.cs` | `Processor`, `UpgradeInventoryItem`, `UpgradePickup` |
| `JailbirdItem.cs` | `Dictionary`, `List`, `Base`, `WearState`, `TotalChargesPerformed`, `IsCharging`, `Get`, `Reset` |
| `JailbirdPickup.cs` | `Dictionary`, `List`, `Base`, `TotalDamageDealt`, `TotalChargesPerformed`, `WearState`, `Get` |
| `KeycardItem.cs` | `Dictionary`, `List`, `Base`, `Permissions`, `Levels`, `CreateCustomKeycardSite02`, `CreateCustomKeycardTaskForce`, `CreateCustomKeycardMetal`, `CreateCustomKeycardManagement`, `CreateCustomCard`, `Get` |
| `KeycardPickup.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `LanternItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `LargeLocker.cs` | `Dictionary`, `List`, `TopLeft`, `TopMiddle`, `TopRight`, `BottomLeft`, `BottomRight`, `MiddleLeft`, `Center`, `MiddleRight`, `BottomMiddle`, `Drawer` |
| `LightItem.cs` | `Dictionary`, `List`, `Base`, `IsEmitting`, `Get` |
| `LightSourceToy.cs` | `Dictionary`, `List`, `Base`, `Intensity`, `Range`, `Color`, `ShadowType`, `ShadowStrength`, `Type`, `Shape`, `SpotAngle`, `InnerSpotAngle`, `Create`, `Get`, `TryGet`, `ToString` |
| `LightsController.cs` | `List`, `Base`, `Room`, `LightsEnabled`, `OverrideLightsColor`, `Get`, `FlickerLights` |
| `Locker.cs` | `Dictionary`, `List`, `Base`, `Chambers`, `Loot`, `MinChambersToFill`, `MaxChambersToFill`, `IsEmpty`, `Get`, `AddLockerLoot`, `RemoveLockerLoot`, `ClearLockerLoot`, `FillChambers`, `FillAllChambers`, `ClearAllChambers`, `OpenAllChambers`, `CloseAllChambers` |
| `LockerChamber.cs` | `Dictionary`, `Base`, `Locker`, `Id`, `IsOpen`, `CanInteract`, `IsEmpty`, `RequiredPermissions`, `TargetCooldown`, `SpawnOnFirstOpening`, `AcceptableItems`, `Get`, `Fill`, `GetAllItems`, `RemoveAllItems`, `RemoveItem`, `AddItem`, `Interact`, `PlayDeniedSound` |
| `Map.cs` | `Seed`, `Rooms`, `RoomLights`, `Cameras`, `Doors`, `Elevators`, `Teslas`, `Generators`, `Pickups`, `Ragdolls`, `DefaultEscapeZone`, `EscapeZones`, `AddEscapeZone`, `RemoveEscapeZone`, `GetRandomRoom`, `GetRandomDoor`, `GetRandomLight`, `GetRandomCamera`, `GetRandomLocker`, `GetRandomElevator`, `GetRandomTesla`, `GetRandomGenerator`, `GetRandomPickup`, `GetRandomRagdoll`, `TurnOffLights`, `TurnOnLights`, `SetColorOfLights`, `ResetColorOfLights` |
| `MarshmallowItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `MedkitItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `MicroHIDItem.cs` | `Dictionary`, `List`, `Base`, `BaseEnergyManager`, `BaseInputSyncModule`, `BaseBrokenSyncModule`, `BaseCycleController`, `Energy`, `IsBroken`, `Phase`, `FiringMode`, `WindUpProgress`, `PhaseElapsed`, `IsPrimaryHeld`, `IsSecondaryHeld`, `Get`, `TryGetSoundEmissionRange` |
| `MicroHIDPickup.cs` | `Dictionary`, `List`, `Base`, `BaseCycleController`, `Phase`, `FiringMode`, `Energy`, `WindUpProgress`, `PhaseElapsed`, `Get` |
| `MicroPedestal.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `MiniChaosWave.cs` | `Base` |
| `MiniMtfWave.cs` | `Base` |
| `MiniRespawnWave.cs` | `Base`, `MaxWaveSize`, `DefaultRole`, `SpecialRole`, `InitiateRespawn`, `Unlock`, `Lock` |
| `MtfWave.cs` | `Base`, `MaxSergeants`, `SergeantsPercentage`, `MaxCaptains`, `CaptainsPercentage`, `MaxWaveSize` |
| `NonInteractableDoor.cs` | `Dictionary`, `List`, `Base`, `Is106Passable`, `Get` |
| `PainkillersItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `ParticleDisruptorItem.cs` | `Dictionary`, `List`, `Base`, `FiringState`, `SingleShotMode`, `ChamberedAmmo`, `ChamberMax`, `Cocked`, `OpenBolt`, `Get`, `Destroy` |
| `PedestalLocker.cs` | `Dictionary`, `List`, `Base`, `Chamber`, `IsOpen`, `CanInteract`, `RequiredPermissions`, `TargetCooldown`, `AcceptableItems`, `Get`, `Fill`, `GetAllItems`, `RemoveAllItems`, `RemoveItem`, `AddItem`, `Interact`, `PlayDeniedSound` |
| `Pickup.cs` | `SerialCache`, `Dictionary`, `List`, `Base`, `NetworkIdentity`, `PickupStandardPhysics`, `PhysicsModule`, `Rigidbody`, `Transform`, `GameObject`, `IsDestroyed`, `IsPrefab`, `IsSpawned`, `Type`, `LastOwner`, `Serial`, `Weight`, `IsLocked`, `IsInUse`, `Position`, `Rotation`, `Category`, `Tier`, `Room`, `Get`, `TryGet`, `Create`, `Spawn`, `Destroy`, `ToString` |
| `Player.cs` | `Dictionary`, `List`, `ReadyList`, `NpcList`, `UnauthenticatedList`, `DummyList`, `RegularNpcList`, `Host`, `Count`, `NonVerifiedCount`, `ConnectionsCount`, `ReferenceHub`, `GameObject`, `IsHost`, `IsServer`, `IsNpc`, `IsPlayer`, `IsDummy`, `UserId`, `NetworkId`, `Connection`, `ConnectionToClient`, `PlayerId`, `IsOffline`, `IsOnline`, `IsDestroyed`, `IsReady`, `IpAddress`, `Role`, `RoleBase`, `LifeId`, `Nickname`, `DisplayName`, `LogName`, `CustomInfo`, `InfoArea`, `Health`, `MaxHealth`, `ArtificialHealth`, `MaxArtificialHealth`, `HumeShield`, `MaxHumeShield`, `HumeShieldRegenRate`, `HumeShieldRegenCooldown`, `Gravity`, `RemoteAdminAccess`, `DoNotTrack`, `IsOverwatchEnabled`, `CurrentlySpectating`, `CurrentSpectators`, `IsSpectatable`, `CurrentItem`, `ActiveEffects`, `Room`, `CachedRoom`, `Zone`, `Items`, `Ammo`, `GroupColor`, `GroupName`, `UserGroup`, `PermissionsGroupName`, `UnitId`, `HasReservedSlot`, `Velocity`, `Inventory`, `VoiceModule`, `VoiceChannel`, `IsWithoutItems`, `IsInventoryFull`, `IsOutOfAmmo`, `IsDisarmed`, `IsMuted`, `IsIntercomMuted`, `IsUsingRadio`, `IsSpeaking`, `IsGlobalModerator`, `IsNorthwoodStaff`, `IsBypassEnabled`, `IsGodModeEnabled`, `IsNoclipEnabled`, `DisarmedBy`, `Team`, `Faction`, `IsAlive`, `IsSCP`, `IsHuman`, `IsNTF`, `IsChaos`, `IsTutorial`, `Camera`, `Position`, `Rotation`, `LookRotation`, `Scale`, `StaminaRemaining`, `Emotion`, `ValidateCustomInfo`, `GetAll`, `Get`, `GetNonAlloc`, `TryGet`, `GetByDisplayName`, `GetByNickname`, `GetByName`, `TryGetPlayersByName`, `Move`, `Rotate`, `Jump`, `ClearBroadcasts`, `SendBroadcast`, `SendConsoleMessage`, `Mute`, `Unmute`, `IntercomMute`, `IntercomUnmute`, `AddAmmo`, `AddItem`, `RemoveItem`, `DropItem`, `DropAllItems`, `SetAmmo`, `GetAmmo`, `DropAmmo`, `DropAllAmmo`, `DropEverything`, `ClearItems`, `ClearAmmo`, `ClearInventory`, `GiveCandy`, `GiveRandomCandy`, `HasPermission`, `AddRegeneration`, `Heal`, `CreateAhpProcess`, `ServerKillProcess`, `SetRole`, `GetRoleVisibilityFor`, `Disconnect`, `SendHint`, `SendHitMarker`, `GetStatModule`, `HasEffect`, `DisableAllEffects`, `DisableEffect`, `EnableEffect`, `TryGetEffect`, `GetEffect`, `RedirectToServer`, `Reconnect`, `Kill`, `Damage`, `Ban`, `Kick`, `GetDataStore`, `ToString` |
| `PocketDimension.cs` | `Instance`, `PocketTeleports`, `PocketItems`, `RecycleChances`, `MinPocketItemTriggerDelay`, `MaxPocketItemTriggerDelay`, `ForceInside`, `IsPlayerInside`, `GetCaughtPosition`, `ForceExit`, `ForceKill`, `IsPickupInside`, `RandomizeExits`, `GetExitPosesForZone`, `AddExitPosesForZone`, `AddExitPoseForZone`, `RemoveAllExitPosesForZone`, `RemoveExitPosesForZone`, `RemoveExitPoseForZone`, `GetRarity` |
| `PocketItem.cs` | `List`, `Pickup`, `Base`, `TriggerDelay`, `WillBeDestroyed`, `DropPosition`, `IsWarningSent`, `TryGet`, `Get`, `GetOrAdd` |
| `PocketTeleport.cs` | `List`, `Base`, `GameObject`, `Transform`, `Collider`, `IsExit`, `Position`, `Rotation`, `Scale`, `Radius`, `Get`, `Spawn`, `Destroy` |
| `PrimitiveObjectToy.cs` | `Dictionary`, `List`, `Base`, `Type`, `Color`, `Flags`, `Create`, `Get`, `TryGet`, `ToString` |
| `Projectile.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `RadioItem.cs` | `Dictionary`, `List`, `Base`, `IsUsable`, `IsTransmitting`, `BatteryPercent`, `RangeLevel`, `Get` |
| `RadioPickup.cs` | `Dictionary`, `List`, `Base`, `IsEnabled`, `RangeLevel`, `Battery`, `Get` |
| `Ragdoll.cs` | `Dictionary`, `List`, `Base`, `IsDestroyed`, `Role`, `Nickname`, `DamageHandler`, `Position`, `Rotation`, `Scale`, `Serial`, `IsConsumed`, `SpawnRagdoll`, `Get`, `IsRevivableBy`, `Destroy`, `Freeze`, `UnFreeze`, `ToString` |
| `ReservedSlots.cs` | `FilePath`, `WhitelistedPlayers`, `Count`, `HasReservedSlot`, `Reload`, `Add`, `Remove` |
| `RespawnWave.cs` | `Base`, `Faction`, `AdditionalSecondsPerSpawn`, `MaxWaveSize`, `AnimationTime`, `RespawnTokens`, `Influence`, `TimeLeft`, `PausedTime`, `IsForcefullyPaused`, `TimePassed`, `TryGetCurrentMilestone`, `InitiateRespawn`, `InstantRespawn`, `PlayAnnouncement`, `PlayRespawnEffect` |
| `RespawnWaves.cs` | `PrimaryMtfWave`, `PrimaryChaosWave`, `MiniMtfWave`, `MiniChaosWave`, `Get` |
| `RevolverFirearm.cs` | `OpenBolt`, `Chambers`, `Cocked`, `StoredAmmo`, `ChamberedAmmo`, `SetChamberStatus`, `Rotate`, `TrySpin` |
| `RifleRackLocker.cs` | `Dictionary`, `List`, `IsOpen`, `CanInteract`, `RequiredPermissions`, `TargetCooldown`, `MainChamber`, `Bullet1`, `Bullet2`, `Bullet3`, `Bullet4`, `HeGrenade1`, `HeGrenade2` |
| `Room.cs` | `Dictionary`, `List`, `Base`, `IsDestroyed`, `Shape`, `Name`, `Zone`, `ConnectedRooms`, `AdjacentRooms`, `Doors`, `LightController`, `AllLightControllers`, `Transform`, `GameObject`, `Position`, `Rotation`, `Players`, `Cameras`, `FindPath`, `Get`, `TryGetRoomAtPosition`, `GetRoomAtPosition`, `ToString`, `GetClosestLightController` |
| `Round.cs` | `IsRoundStarted`, `IsRoundInProgress`, `IsRoundEnded`, `CanRoundEnd`, `KeepRoundOnOne`, `IsLocked`, `IsLobbyLocked`, `ExtraTargets`, `ScpTargetsAmount`, `TotalDeaths`, `KilledBySCPs`, `EscapedClassD`, `EscapedScientists`, `SurvivingSCPs`, `ChangedIntoZombies`, `Duration`, `Start`, `Restart`, `RestartSilently`, `End` |
| `Scp018Projectile.cs` | `Dictionary`, `List`, `Base`, `CurrentDamage`, `Velocity`, `Get`, `PlayBounceSound` |
| `Scp021JItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp127Firearm.cs` | `OpenBolt`, `Friends`, `Tier`, `Experience`, `ChamberedAmmo`, `ChamberMax`, `MagazineInserted`, `StoredAmmo`, `PlayVoiceline` |
| `Scp1344Item.cs` | `Dictionary`, `List`, `Base`, `IsWorn`, `Status`, `Scp1344Effect`, `BlindnessEffect`, `SeveredEyesEffect`, `Get` |
| `Scp1509Item.cs` | `Dictionary`, `List`, `Base`, `ShieldRegenRate`, `ShieldDecayRate`, `ShieldOnDamagePause`, `UnequipDecayDelay`, `NextResurrectTime`, `ReviveCooldown`, `EquippedHS`, `RevivedPlayerBlurTime`, `RevivedPlayerAOEBonusAHP`, `RevivedPlayerAOEBonusAHPDistance`, `CanResurrect`, `RevivedPlayers`, `Get`, `IsEligible`, `SetEligible` |
| `Scp1509Pickup.cs` | `Dictionary`, `List`, `Base`, `NextReviveTime`, `NextReviveTimeDelta`, `Get` |
| `Scp1576Item.cs` | `Dictionary`, `List`, `TransmitterList`, `ReceiverList`, `Base`, `Get` |
| `Scp1576Pickup.cs` | `Dictionary`, `List`, `Base`, `HornPosition`, `Get` |
| `Scp1853Item.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp207Item.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp2176Projectile.cs` | `Dictionary`, `List`, `Base`, `LockdownDuration`, `Get`, `PlaySound`, `FuseEnd` |
| `Scp244Item.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp244Pickup.cs` | `Dictionary`, `List`, `Base`, `State`, `SizePercent`, `Get` |
| `Scp2536Projectile.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp268Item.cs` | `Dictionary`, `List`, `Base`, `IsWorn`, `Get` |
| `Scp330Item.cs` | `Dictionary`, `List`, `Base`, `Candies`, `SelectedCandyIndex`, `Get`, `AddCandies`, `RemoveCandies`, `SetCandies`, `SyncCandies`, `TryDrop` |
| `Scp330Pickup.cs` | `Dictionary`, `List`, `Base`, `Candies`, `ExposedCandy`, `Get` |
| `Scp500Item.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `Scp914.cs` | `Instance`, `ItemProcessorCache`, `KnobSetting`, `IsUpgrading`, `Mode`, `IntakeChamberTransform`, `OutputChamberTransform`, `ChamberSize`, `KnobChangeSequenceTime`, `UpgradeSequenceTime`, `SequenceCooldown`, `DoorCloseDelay`, `ItemUpgradeDelay`, `DoorOpenDelay`, `Gate`, `Entrance`, `IntakeDoor`, `OutputDoor`, `Interact`, `PlaySound`, `GetItemProcessor`, `GetAllItemProcessors`, `SetItemProcessor` |
| `Server.cs` | `Host`, `IpAddress`, `Port`, `PlayerCount`, `MaxPlayers`, `ReservedSlots`, `DefaultPermissionProvider`, `Tps`, `MaxTps`, `SpawnProtectDuration`, `IdleModeActive`, `PauseIdleMode`, `IdleModeAvailable`, `FriendlyFire`, `AchievementsEnabled`, `ServerListName`, `PlayerListName`, `PlayerListNameRefreshRate`, `IsTransparentlyModded`, `CategoryLimits`, `AmmoLimits`, `RemoteAdminCommandHandler`, `ClientCommandHandler`, `GameConsoleCommandHandler`, `ShutdownState`, `BanPlayer`, `KickPlayer`, `BanUserId`, `BanIpAddress`, `UnbanUserId`, `UnbanIpAddress`, `IsPlayerBanned`, `GetAllBannedPlayers`, `Restart`, `Shutdown`, `RunCommand`, `SendBroadcast`, `SendAdminChatMessage`, `ClearBroadcasts` |
| `ShootingTargetToy.cs` | `Dictionary`, `List`, `Base`, `IsGlobal`, `Create`, `Get`, `TryGet`, `ToString` |
| `ShotgunFirearm.cs` | `OpenBolt`, `Cocked`, `CockedChambers`, `ChamberMax`, `ChamberedAmmo`, `Pump` |
| `SingleTrajectoryProjectile.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `SinkholeHazard.cs` | `Dictionary`, `List`, `Base`, `Spawn`, `Get` |
| `SnowballItem.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `SnowballProjectile.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `SpawnableCullingParent.cs` | `Dictionary`, `List`, `Base`, `GameObject`, `Transform`, `IsDestroyed`, `Position`, `Size`, `Create`, `Get`, `TryGet`, `Spawn`, `Destroy` |
| `SpeakerToy.cs` | `Dictionary`, `List`, `Base`, `ControllerId`, `IsSpatial`, `Volume`, `MinDistance`, `MaxDistance`, `CurrentPosition`, `IsLooping`, `IsPlaying`, `IsPaused`, `CurrentSampleCount`, `CurrentDuration`, `CurrentRemainingSampleCount`, `CurrentRemainingDuration`, `QueuedClipsCount`, `QueuedClipsSampleCount`, `QueuedClipsDuration`, `ValidPlayers`, `Transmitter`, `Play`, `Pause`, `Resume`, `Skip`, `Stop`, `Create`, `Get`, `TryGet`, `GetTransmitter`, `ToString` |
| `StandardLocker.cs` | `Dictionary`, `List`, `MainLeft`, `MainMiddle`, `MainRight`, `BottomLeft`, `BottomMiddle`, `BottomRight` |
| `Structure.cs` | `Dictionary`, `List`, `Base`, `StructurePositionSync`, `GameObject`, `Transform`, `Position`, `RotationY`, `IsDestroyed`, `Room`, `Get`, `TryGet`, `Spawn`, `Destroy`, `ToString` |
| `TantrumHazard.cs` | `Dictionary`, `List`, `SyncedPosition`, `PlaySizzle`, `Base`, `Spawn`, `Get` |
| `Tesla.cs` | `Dictionary`, `List`, `Base`, `Position`, `Rotation`, `InactiveTime`, `Room`, `Get`, `TryGet`, `IsPlayerInIdleRange`, `IsPlayerInRange`, `IsAnyPlayerInIdleRange`, `IsAnyPlayerInRange`, `Trigger`, `InstantTrigger` |
| `TextToy.cs` | `Dictionary`, `List`, `Base`, `TextFormat`, `DisplaySize`, `Arguments`, `Create`, `Get`, `TryGet` |
| `ThrowableItem.cs` | `Dictionary`, `List`, `Base`, `WeakThrowStartVelocity`, `WeakThrowUpwardsFactor`, `WeakThrowStartTorque`, `WeakThrowRelativePosition`, `FullThrowStartVelocity`, `FullThrowUpwardsFactor`, `FullThrowStartTorque`, `FullThrowRelativePosition`, `Get` |
| `Timed173Gate.cs` | `Dictionary`, `List`, `Base`, `Stopwatch`, `SmartOpen`, `Delay`, `Get` |
| `TimedGrenadePickup.cs` | `Dictionary`, `List`, `Base`, `Get` |
| `TimedGrenadeProjectile.cs` | `Dictionary`, `List`, `Base`, `RemainingTime`, `Get`, `PlayEffect`, `SpawnActive`, `FuseEnd` |
| `UsableItem.cs` | `Dictionary`, `List`, `Base`, `IsUsing`, `UseDuration`, `MaxCancellableDuration`, `GlobalCooldownDuration`, `PersonalCooldownDuration`, `CanClientStartUsing`, `Get`, `Use`, `TryGetSoundEmissionRange` |
| `WallCabinet.cs` | `Dictionary`, `List`, `IsOpen`, `CanInteract`, `RequiredPermissions`, `TargetCooldown`, `MainChamber`, `LowerShelf`, `UpperShelf` |
| `Warhead.cs` | `TotalTime`, `BaseController`, `BaseNukesitePanel`, `BaseOutsidePanel`, `BlastDoors`, `Exists`, `LeverStatus`, `IsAuthorized`, `IsLocked`, `IsDetonated`, `IsDetonationInProgress`, `DetonationTime`, `CooldownTime`, `ForceCountdownToggle`, `DeadManSwitchRemaining`, `DeadManSwitchMaxTime`, `Scenario`, `ScenarioType`, `StartScenarios`, `ResumeScenarios`, `DeadmanSwitchScenario`, `Start`, `Stop`, `Detonate`, `OpenBlastDoors`, `CloseBlastDoors`, `Shake` |
| `WaypointToy.cs` | `Dictionary`, `List`, `Base`, `Position`, `Rotation`, `Scale`, `BoundsSize`, `VisualizeBounds`, `PriorityBias`, `Create`, `Get`, `TryGet`, `UpdateWaypointChildren`, `ToString` |
| `Whitelist.cs` | `FilePath`, `WhitelistedPlayers`, `Count`, `WhitelistEnabled`, `IsOnWhitelist`, `IsWhitelisted`, `Reload`, `Add`, `Remove` |
| `Window.cs` | `Dictionary`, `List`, `Base`, `GameObject`, `Transform`, `IsDestroyed`, `IsBroken`, `Health`, `Position`, `Rotation`, `ToString`, `Get`, `TryGet` |
| `Workstation.cs` | `Dictionary`, `List`, `BaseController`, `Status`, `Stopwatch`, `KnownUser`, `Get`, `IsInRange`, `Interact` |

### EXILED API Features (233 файлов)

| Файл | Найденные имена публичных методов и свойств (без перегрузок) |
|---|---|
| `Attributes/CustomAbilityAttribute.cs` | — (inspect) |
| `Attributes/CustomItemAttribute.cs` | `CustomItemAttribute`, `ItemType` |
| `Attributes/CustomRoleAttribute.cs` | `CustomRoleAttribute`, `RoleTypeId` |
| `Attributes/DynamicEventDispatcherAttribute.cs` | — (inspect) |
| `Attributes/PatchGroupAttribute.cs` | `PatchGroupAttribute`, `GroupId` |
| `Attributes/PrefabAttribute.cs` | `PrefabAttribute`, `AssetId`, `Name` |
| `Attributes/ValidateChildrenAttribute.cs` | — (inspect) |
| `Attributes/Validators/AvailableValuesAttribute.cs` | `AvailableValuesAttribute`, `Values`, `Check` |
| `Attributes/Validators/CustomValidatorAttribute.cs` | `CustomValidatorAttribute`, `ValidatorInstances`, `CustomFunctionType`, `Check` |
| `Attributes/Validators/GreaterOrEqualAttribute.cs` | `GreaterOrEqualAttribute`, `Value`, `Check` |
| `Attributes/Validators/GreaterThanAttribute.cs` | `GreaterThanAttribute`, `Value`, `Check` |
| `Attributes/Validators/LessOrEqualAttribute.cs` | `LessOrEqualAttribute`, `Value`, `Check` |
| `Attributes/Validators/LessThanAttribute.cs` | `LessThanAttribute`, `Value`, `Check` |
| `Attributes/Validators/NonNegativeAttribute.cs` | `Check` |
| `Attributes/Validators/NonPositiveAttribute.cs` | `Check` |
| `Attributes/Validators/RangeAttribute.cs` | `RangeAttribute`, `Max`, `Min`, `Inclusive`, `Check` |
| `Badge.cs` | `Badge`, `Text`, `Color`, `IsGlobal`, `IsValidColor`, `GetHexColor`, `ToString` |
| `BanManager.cs` | `OfflineBanPlayer`, `UnbanPlayer` |
| `Broadcast.cs` | `Broadcast`, `Content`, `Duration`, `Type`, `Show`, `ToString` |
| `Camera.cs` | `List`, `Random`, `Base`, `GameObject`, `Transform`, `IsMain`, `Name`, `Id`, `Room`, `Zone`, `Type`, `Position`, `Rotation`, `Zoom`, `IsBeingUsed`, `Get`, `TryGet`, `ToString` |
| `Cassie.cs` | `IsSpeaking`, `VoiceLines`, `Message`, `MessageTranslated`, `GlitchyMessage`, `DelayedMessage`, `DelayedGlitchyMessage`, `CalculateDuration`, `ConvertTeam`, `ConvertNumber`, `ScpTermination`, `CustomScpTermination`, `Clear`, `IsValid`, `IsValidSentence` |
| `Coffee.cs` | `Coffee`, `BlacklistedPlayers`, `List`, `Base`, `IsConsumed`, `CoffeeTranslation`, `TranslationAuthor`, `DrinkColor`, `Get`, `Interact` |
| `Components/CollisionHandler.cs` | `Owner`, `Grenade`, `Init` |
| `Components/FakeConnection.cs` | `FakeConnection`, `address`, `Send` |
| `ComponentsEqualityComparer.cs` | `Equals`, `GetHashCode` |
| `Core/Attributes/ManagedObjectTypeAttribute.cs` | `ManagedObjectTypeAttribute` |
| `Core/Attributes/StateAttribute.cs` | — (inspect) |
| `Core/EActor.cs` | `ComponentsInChildren`, `Transform`, `Position`, `Rotation`, `Scale`, `CanEverTick`, `FixedTickRate`, `AttachTo`, `AddComponent`, `GetComponent`, `TryGetComponent`, `HasComponent` |
| `Core/EBehaviour.cs` | `Owner` |
| `Core/EObject.cs` | `RegisteredTypes`, `Base`, `Name`, `Tag`, `IsEditable`, `bool`, `string`, `GetObjectTypeByName`, `RegisterObjectType`, `UnregisterObjectType`, `FindObjectDefinedTypeByName`, `GetObjectTypeFromRegisteredTypes`, `GetObjectTypeFromRegisteredTypesByName`, `CreateDefaultSubobject`, `DestroyAllObjects`, `DestroyAllObjectsOfType`, `FindActiveObjectOfType`, `FindActiveObjectsOfType`, `FindActiveObjectsWithTagOfType`, `DestroyActiveObjectsOfType`, `DestroyActiveObject`, `FindMostAppropriateEntry`, `Destroy`, `GetHashCode`, `Equals` |
| `Core/Generic/EBehaviour.cs` | — (inspect) |
| `Core/Generic/EnumClass.cs` | `Values`, `Value`, `Name`, `TSource`, `EnumClass`, `TObject`, `Cast`, `GetValues`, `SafeCast`, `Parse`, `ToString`, `Equals`, `GetHashCode`, `CompareTo`, `Compare` |
| `Core/Generic/Singleton.cs` | `Singleton`, `Instance`, `T`, `TryGet`, `Create`, `Destroy` |
| `Core/Generic/StaticActor.cs` | `IsInitialized`, `IsStarted`, `IsDestroyed`, `FindExistingInstance`, `CreateNewInstance`, `Get` |
| `Core/Generic/UnmanagedEnumClass.cs` | `Values`, `Value`, `Name`, `TSource`, `UnmanagedEnumClass`, `TObject`, `Cast`, `SafeCast`, `GetValues`, `Parse`, `ToString`, `Equals`, `GetHashCode`, `CompareTo`, `Compare` |
| `Core/Interfaces/IEntity.cs` | `AddComponent`, `GetComponent`, `TryGetComponent`, `HasComponent` |
| `Core/StateMachine/IState.cs` | `Id`, `Name`, `Description`, `OnEnter`, `OnExit` |
| `Core/StateMachine/State.cs` | `List`, `Id`, `Name`, `Description`, `Controllers`, `ActiveControllers`, `InactiveControllers`, `InitializeStates`, `Get`, `TryGet`, `ToString`, `OnEnter`, `OnExit` |
| `Core/StateMachine/StateController.cs` | `States`, `CurrentState`, `PreviousState`, `BeginStateMulticastDispatcher`, `EndStateMulticastDispatcher`, `StateUpdate` |
| `Core/StaticActor.cs` | `IsInitialized`, `IsStarted`, `IsDestroyed`, `CreateNewInstance`, `Get` |
| `Core/TickComponent.cs` | `TickRate`, `CanEverTick`, `Instructions`, `BoundHandles`, `BindHandle`, `UnbindHandle`, `UnbindAllHandles` |
| `Core/TypeCastObject.cs` | `Cast`, `As`, `Is` |
| `Core/UserSettings/ButtonSetting.cs` | `ButtonSetting`, `Base`, `LastPress`, `Text`, `HoldTime`, `UpdateSetting`, `ToString` |
| `Core/UserSettings/DropdownSetting.cs` | `DropdownSetting`, `Base`, `Options`, `DefaultOptionIndex`, `DefaultOption`, `DropdownType`, `SelectedIndex`, `SelectedOption`, `UpdateSetting`, `UpdateValue`, `ToString` |
| `Core/UserSettings/HeaderSetting.cs` | `HeaderSetting`, `Base`, `ReducedPaddling`, `ToString` |
| `Core/UserSettings/KeybindSetting.cs` | `KeybindSetting`, `Base`, `IsPressed`, `PreventInteractionOnGUI`, `AllowSpectatorTrigger`, `KeyCode`, `ToString` |
| `Core/UserSettings/SettingBase.cs` | `SyncedList`, `List`, `SyncOnJoin`, `Base`, `Id`, `Label`, `HintDescription`, `IsServerOnly`, `CollectionId`, `ResponseMode`, `OriginalDefinition`, `Header`, `OnChanged`, `TryGetSetting`, `Create`, `SendToAll`, `SendToPlayer`, `Register`, `Unregister`, `UpdateLabelAndHint`, `ToString` |
| `Core/UserSettings/SliderSetting.cs` | `SliderSetting`, `MinimumValue`, `MaximumValue`, `DefaultValue`, `IsInteger`, `IsBeingDragged`, `SliderValue`, `StringFormat`, `DisplayFormat`, `Base`, `UpdateSetting`, `UpdateValue`, `ToString` |
| `Core/UserSettings/TextInputSetting.cs` | `TextInputSetting`, `Base`, `Label`, `FoldoutMode`, `Alignment`, `ToString` |
| `Core/UserSettings/TwoButtonsSetting.cs` | `TwoButtonsSetting`, `Base`, `IsSecond`, `IsFirst`, `IsSecondDefault`, `FirstOption`, `SecondOption`, `UpdateSetting`, `UpdateValue`, `ToString` |
| `Core/UserSettings/UserTextInputSetting.cs` | `UserTextInputSetting`, `Base`, `Text`, `PlaceHolder`, `ContentType`, `CharacterLimit`, `RequestClear`, `UpdateSetting`, `UpdateValue`, `ToString` |
| `CustomStats/CustomHumeShieldStat.cs` | `ShieldRegenerationMultiplier`, `Update` |
| `DamageHandlers/AttackerDamageHandler.cs` | `ForceFullFriendlyFire`, `IsSuicide`, `AllowSelfDamage`, `IsFriendlyFire`, `ProcessDamage` |
| `DamageHandlers/CustomDamageHandler.cs` | `CustomDamageHandler`, `CustomBase`, `ApplyDamage` |
| `DamageHandlers/DamageHandler.cs` | `DamageHandler`, `Target`, `Attacker`, `TargetFootprint`, `AttackerFootprint`, `Damage`, `StartVelocity`, `DealtHealthDamage`, `AbsorbedAhpDamage`, `ApplyDamage`, `ToString` |
| `DamageHandlers/DamageHandlerBase.cs` | `Base`, `CassieDeathAnnouncement`, `ServerLogsText`, `Type`, `DeathTranslation`, `BaseHandler`, `ApplyDamage`, `ProcessDamage`, `As`, `BaseAs`, `Is`, `BaseIs`, `CassieAnnouncement`, `Default`, `Announcement`, `SubtitleParts` |
| `DamageHandlers/FirearmDamageHandler.cs` | `FirearmDamageHandler`, `Type`, `Item`, `Hitbox`, `Penetration`, `UseHumanHitboxes`, `ProcessDamage`, `ToString` |
| `DamageHandlers/GenericDamageHandler.cs` | `GenericDamageHandler`, `Base`, `CassieDeathAnnouncement`, `Attacker`, `AllowSelfDamage`, `Damage`, `ServerLogsText`, `ApplyDamage` |
| `DamageHandlers/ScpDamageHandler.cs` | `ScpDamageHandler`, `Type` |
| `Doors/AirlockController.cs` | `AirlockController`, `List`, `Base`, `DoorA`, `DoorB`, `DoorsLocked`, `AirlockDisabled`, `Get`, `Toggle`, `ToString` |
| `Doors/BasicDoor.cs` | `BasicDoor`, `Base`, `Scp106Colliders`, `Cooldown`, `RemainingCooldown` |
| `Doors/BasicNonInteractableDoor.cs` | `BasicNonInteractableDoor`, `Base`, `IgnoreLockdowns`, `IgnoreRemoteAdmin` |
| `Doors/BreakableDoor.cs` | `Base`, `BrokenDoorPrefab`, `MaxHealth`, `IsDestroyed`, `IsBreakable`, `Health`, `IgnoredDamage`, `IgnoreLockdowns`, `IgnoreRemoteAdmin`, `Repair`, `Damage`, `Break`, `ToString` |
| `Doors/CheckpointDoor.cs` | `Base`, `Subdoors`, `CurrentStage`, `MainTimer`, `WaitTime`, `WarningTime`, `IsDestroyed`, `IsBreakable`, `Health`, `MaxHealth`, `IgnoredDamage`, `Repair`, `ToggleAllDoors`, `Damage`, `Break`, `ToString` |
| `Doors/Door.cs` | `List`, `Base`, `GameObject`, `Transform`, `Type`, `Room`, `Rooms`, `IsFullyClosed`, `IsFullyOpen`, `IsMoving`, `ExactState`, `IsConsideredOpen`, `IsOpen`, `IsGate`, `IsCheckpoint`, `IsElevator`, `IsDamageable`, `IsNonInteractable`, `IsPartOfCheckpoint`, `ParentCheckpointDoor`, `IsKeycardDoor`, `KeycardPermissions`, `Position`, `AllowsScp106`, `IsLocked`, `DoorLockType`, `InstanceId`, `Nametag`, `Name`, `RequiredPermissions`, `RequireAllPermissions`, `PermissionsPolicy`, `Rotation`, `Scale`, `Zone`, `Buttons`, `Get`, `GetClosest`, `Random`, `LockAll`, `UnlockAll`, `PlaySound`, `ChangeLock`, `Lock`, `Unlock`, `IsAllowToInteract`, `ToString` |
| `Doors/ElevatorDoor.cs` | `Base`, `Group`, `Panel`, `ElevatorType`, `Lift`, `ToString` |
| `Doors/EmergencyReleaseButton.cs` | `List`, `Base`, `Door`, `IsReady`, `InitialTimer`, `ReleaseTimer`, `Get` |
| `Doors/Gate.cs` | `Gate`, `Base`, `PryPositions`, `IsFullyClosed`, `IsFullyOpen`, `IsMoving`, `RemainingPryCooldown`, `BlockingPryingMask`, `TryPry`, `ToString` |
| `Draw.cs` | `Line`, `Path`, `Circle`, `Sphere`, `Bounds`, `RelativeBounds`, `Collider`, `Capsule`, `Mesh`, `Box` |
| `DynamicEvents/DynamicDelegate.cs` | `DynamicDelegate`, `Target`, `Delegate` |
| `DynamicEvents/DynamicEventDispatcher.cs` | `DynamicEventDispatcher`, `BoundDelegates`, `Bind`, `Unbind`, `Invoke`, `InvokeAll`, `UnbindAll` |
| `DynamicEvents/DynamicEventManager.cs` | `CreateFromTypeInstance`, `DestroyFromTypeInstance`, `InvokeSafely`, `BindAllFromTypeInstance`, `UnbindAllFromTypeInstance` |
| `DynamicEvents/IDynamicEventDispatcher.cs` | — (inspect) |
| `DynamicEvents/TDynamicDelegate.cs` | `TDynamicDelegate`, `Target`, `Delegate` |
| `DynamicEvents/TDynamicEventDispatcher.cs` | `TDynamicEventDispatcher`, `BoundDelegates`, `Bind`, `Unbind`, `Invoke`, `InvokeAll`, `UnbindAll` |
| `Effect.cs` | `Effect`, `Type`, `Duration`, `Intensity`, `AddDurationIfActive`, `IsEnabled`, `ToString` |
| `Generator.cs` | `List`, `Base`, `GameObject`, `Transform`, `Room`, `State`, `CurrentTime`, `DropdownSpeed`, `IsReady`, `IsEngaged`, `IsActivating`, `IsOpen`, `IsUnlocked`, `LeverDelay`, `InteractionCooldown`, `ActivationTime`, `DeactivationTime`, `TogglePanelCooldown`, `UnlockCooldown`, `DeniedUnlockCooldown`, `LastActivator`, `Position`, `Rotation`, `PositionSync`, `KeycardPermissions`, `Get`, `TryGet`, `DenyUnlock`, `DenyUnlockAndResetCooldown`, `SetPermissionFlag`, `ToString` |
| `GlobalPatchProcessor.cs` | `PatchedMethods`, `PatchedGroupMethods`, `PatchAll`, `UnpatchAll` |
| `Hazards/AmnesticCloudHazard.cs` | `AmnesticCloudHazard`, `AmnesticCloudPrefab`, `Base`, `Type`, `Ability`, `Owner`, `State`, `EffectDuration`, `MinHoldTime`, `MaxHoldTime`, `TotalDuration`, `TargetState` |
| `Hazards/Hazard.cs` | `Hazard`, `List`, `Base`, `Type`, `AffectedPlayers`, `MaxDistance`, `MaxHeightDistance`, `IsActive`, `PositionOffset`, `Room`, `Position`, `Get`, `IsInArea` |
| `Hazards/SinkholeHazard.cs` | `SinkholeHazard`, `Base`, `Type` |
| `Hazards/TantrumHazard.cs` | `TantrumHazard`, `TantrumPrefab`, `Base`, `Type`, `PlaySizzle`, `SynchronisedPosition`, `CorrectPosition`, `PlaceTantrum` |
| `Hazards/TemporaryHazard.cs` | `TemporaryHazard`, `Base`, `IsDestroyed`, `TotalDuration`, `Duration`, `Destroy` |
| `Hint.cs` | `Hint`, `Content`, `Duration`, `Show`, `ToString` |
| `Intercom.cs` | `IntercomDisplay`, `DisplayText`, `State`, `GameObject`, `Transform`, `InUse`, `Speaker`, `RemainingCooldown`, `SpeechRemainingTime`, `PlaySound`, `TrySetOverride`, `HasOverride`, `Reset`, `Timeout` |
| `Items/Ammo.cs` | `Ammo`, `Base`, `Clone` |
| `Items/Armor.cs` | `Armor`, `Base`, `Equippable`, `Holsterable`, `IsWorn`, `RemoveExcessOnDrop`, `Weight`, `HelmetEfficacy`, `VestEfficacy`, `StaminaUseMultiplier`, `StaminaRegenMultiplier`, `MovementSpeedMultiplier`, `CivilianDownsideMultiplier`, `AmmoLimits`, `CategoryLimits`, `Clone` |
| `Items/Consumable.cs` | `Consumable`, `Base` |
| `Items/ExplosiveGrenade.cs` | `ExplosiveGrenade`, `Projectile`, `MaxRadius`, `ScpDamageMultiplier`, `BurnDuration`, `DeafenDuration`, `ConcussDuration`, `FuseTime`, `SpawnActive`, `ToString`, `Clone` |
| `Items/Firearm.cs` | `Firearm`, `BaseCodes`, `AvailableAttachments`, `PlayerPreferences`, `Base`, `PrimaryMagazine`, `BarrelMagazine`, `HitscanHitregModule`, `AnimatorReloaderModule`, `ImpactEffectsModule`, `AutomaticActionModule`, `AudioModule`, `MagazineAmmo`, `BarrelAmmo`, `TotalAmmo`, `MaxMagazineAmmo`, `Damage`, `Inaccuracy`, `Penetration`, `DamageFalloffDistance`, `EffectiveDamage`, `EffectiveInaccuracy`, `EffectivePenetration`, `MaxBarrelAmmo`, `TotalMaxAmmo`, `AmmoDrain`, `IsReloading`, `FirearmType`, `AmmoType`, `Aiming`, `FlashlightEnabled`, `NightVisionEnabled`, `CanSeeThroughDark`, `IsAutomatic`, `Attachments`, `AttachmentIdentifiers`, `BaseCode`, `Recoil`, `Create`, `AddAttachment`, `RemoveAttachment`, `ClearAttachments`, `GetAttachment`, `TryGetAttachment`, `AddPreference`, `RemovePreference`, `ClearPreferences`, `Reload`, `TryReload`, `TryUnload`, `Unload`, `PlaySound`, `FakeFire`, `Clone` |
| `Items/FirearmModules/Barrel/AutomaticBarrelMagazine.cs` | `AutomaticBarrelMagazine`, `AutomaticBarrel`, `Firearm`, `Ammo`, `MaxAmmo`, `IsCocked`, `IsOpenBolted`, `BoltLocked`, `FireRate`, `Resync` |
| `Items/FirearmModules/Barrel/BarrelMagazine.cs` | `BarrelMagazine`, `IsCocked` |
| `Items/FirearmModules/Barrel/PumpBarrelMagazine.cs` | `PumpBarrelMagazine`, `PumpBarrel`, `Firearm`, `Ammo`, `CockedAmmo`, `MaxAmmo`, `IsCocked`, `Resync` |
| `Items/FirearmModules/Magazine.cs` | `Magazine`, `AmmoContainerModule`, `Ammo`, `MaxAmmo`, `Firearm`, `Get`, `ModifyAmmo`, `Fill`, `Resync` |
| `Items/FirearmModules/Primary/CylinderMagazine.cs` | `CylinderMagazine`, `CylinderModule`, `Firearm`, `MaxAmmo`, `ConstantMaxAmmo`, `AmmoType`, `AmmoItemType`, `Chambers`, `Resync`, `Rotate`, `State` |
| `Items/FirearmModules/Primary/NormalMagazine.cs` | `NormalMagazine`, `MagazineModule`, `Firearm`, `MaxAmmo`, `Ammo`, `ConstantMaxAmmo`, `AmmoType`, `AmmoItemType`, `MagazineInserted`, `RemoveMagazine`, `InsertMagazine`, `Resync` |
| `Items/FirearmModules/Primary/PrimaryMagazine.cs` | `PrimaryMagazine`, `Magazine`, `MaxAmmo`, `ConstantMaxAmmo`, `Ammo`, `AmmoType`, `AmmoItemType` |
| `Items/FirearmModules/Primary/Scp127Magazine.cs` | `Scp127Magazine`, `MagazineModule`, `KillBonus`, `RankUpBonus`, `RegenerationPerTier`, `ActiveSetting`, `RemainingRegenPause`, `RegenProgress` |
| `Items/FlashGrenade.cs` | `FlashGrenade`, `Projectile`, `MinimalDurationEffect`, `AdditionalBlindedEffect`, `SurfaceDistanceIntensifier`, `FuseTime`, `SpawnActive`, `Clone`, `ToString` |
| `Items/Flashlight.cs` | `Flashlight`, `Base`, `IsEmittingLight`, `NextAllowedTime`, `Clone`, `ToString` |
| `Items/Item.cs` | `Item`, `List`, `Serial`, `IsInInventory`, `Scale`, `Base`, `Type`, `Category`, `TierFlags`, `Weight`, `IsAmmo`, `IsArmor`, `IsKeycard`, `IsConsumable`, `IsThrowable`, `IsUsable`, `IsWeapon`, `IsFirearm`, `IsLightEmitter`, `IsDisarmer`, `Owner`, `DummyEmulator`, `AddReason`, `Identifier`, `Get`, `Create`, `Give`, `Destroy`, `CreatePickup`, `Clone`, `ToString`, `ChangeItemOwner` |
| `Items/Jailbird.cs` | `Jailbird`, `Base`, `MeleeDamage`, `ChargeDamage`, `FlashDuration`, `ConcussionDuration`, `Radius`, `TotalDamageDealt`, `TotalCharges`, `WearState`, `GetDamage`, `GetCharge`, `Break`, `Clone`, `ToString` |
| `Items/Keycard.cs` | `Keycard`, `Base`, `Permissions`, `ToString` |
| `Items/Keycards/ChaosKeycard.cs` | `Base`, `SnakeEngine`, `ToString` |
| `Items/Keycards/CustomKeycardItem.cs` | `Base`, `Permissions`, `KeycardLevels`, `PermissionsColor`, `ItemName`, `Color`, `FindMatch`, `Resync`, `ToString` |
| `Items/Keycards/KeycardData.cs` | `PermissionsColor`, `ItemName`, `Color`, `NameTag`, `Label`, `LabelColor`, `Wear`, `SerialNumber`, `Rank` |
| `Items/Keycards/ManagementKeycard.cs` | `Label`, `LabelColor`, `Create` |
| `Items/Keycards/MetalKeycard.cs` | `NameTag`, `Label`, `LabelColor`, `Wear`, `SerialNumber`, `Create` |
| `Items/Keycards/PermissionsProvider.cs` | `PermissionsProvider`, `Flags`, `Type`, `Serial`, `PermissionsUsedCallback`, `GetPermissions` |
| `Items/Keycards/SingleUseKeycard.cs` | `Base`, `Uses`, `TimeToDestroy`, `Permissions`, `AllowClosingDoors`, `IsDestroyed`, `ToString` |
| `Items/Keycards/Site02Keycard.cs` | `NameTag`, `Label`, `LabelColor`, `Wear`, `Create` |
| `Items/Keycards/TaskForceKeycard.cs` | `NameTag`, `SerialNumber`, `Rank`, `Create` |
| `Items/Marshmallow.cs` | `Marshmallow`, `Base`, `Evil`, `EvilAhpProcess`, `Cackle`, `MakeEvil` |
| `Items/MicroHid.cs` | `MicroHid`, `EnergyManager`, `BrokenModule`, `InputModule`, `CycleController`, `Energy`, `Base`, `IsBroken`, `BrokeTime`, `State`, `WindUpProgress`, `LastFiringMode`, `LastReceived`, `IsPrimary`, `Fire`, `Recharge`, `Explode`, `TryGetFireController`, `TryGetLastFireController`, `Clone`, `ToString` |
| `Items/Radio.cs` | `Radio`, `Base`, `BatteryLevel`, `Range`, `RangeSettings`, `IsEnabled`, `SetRangeSettings`, `Clone`, `ToString` |
| `Items/Scp018.cs` | `Scp018`, `Projectile`, `FriendlyFireTime`, `FuseTime`, `SpawnActive`, `ToString`, `Clone` |
| `Items/Scp127.cs` | `Scp127`, `ActiveHumeShieldSessions`, `HumeModule`, `TierManagerModule`, `VoiceLineManagerModule`, `HsMax`, `ShieldRegenRate`, `ShieldDecayRate`, `ShieldOnDamagePause`, `UnequipDecayDelay`, `HsRegeneration`, `KillBonus`, `PassiveExpAmount`, `PassiveExpInterval`, `TierThresholds`, `CurrentTier`, `Experience`, `InstanceRecord`, `OwnerStats`, `VoiceTriggers`, `Friends`, `IncreaseExperience`, `SetOwnerStats`, `SendTierStats`, `TryPlayVoiceLine`, `HasFriendship`, `AddFriend` |
| `Items/Scp1344.cs` | `Scp1344`, `Base`, `IsWorn`, `CanStartUsing`, `Status`, `Deactivate`, `Actived` |
| `Items/Scp1509.cs` | `Scp1509`, `Base`, `RespawnCriteriaManager`, `ShieldRegenRate`, `ShieldDecayRate`, `ShieldOnDamagePause`, `UnequipDecayDelay`, `NextResurrectTime`, `MeleeCooldown`, `RevivedAhpBonus`, `RevivedAhpBonusDistance`, `MaxHs`, `RevivedBlurTime`, `RevivedPlayers`, `GetEligibleSpectator`, `IsAnyEligibleSpectators`, `Clone` |
| `Items/Scp1576.cs` | `Scp1576`, `Base`, `PlaybackTemplate`, `StopTransmitting` |
| `Items/Scp2176.cs` | `Scp2176`, `Projectile`, `FuseTime`, `SpawnActive`, `Clone`, `ToString` |
| `Items/Scp244.cs` | `Scp244`, `Base`, `Primed`, `Health`, `ActivationDot`, `MaxDiameter`, `CreatePickup`, `Clone`, `ToString` |
| `Items/Scp330.cs` | `Scp330`, `AvailableCandies`, `Base`, `Candies`, `ExposedType`, `AddCandy`, `RemoveCandy`, `RemoveAllCandy`, `DropCandy`, `CreatePickup`, `Clone`, `ToString` |
| `Items/Throwable.cs` | `Throwable`, `Scale`, `Base`, `Projectile`, `PinPullTime`, `Repickable`, `Throw`, `CancelThrow`, `Clone`, `ToString` |
| `Items/Usable.cs` | `Usable`, `Base`, `Equippable`, `Holsterable`, `Weight`, `IsUsing`, `UseTime`, `MaxCancellableTime`, `RemainingCooldown`, `PlayerGetCooldown`, `CreatePickup`, `Use` |
| `Lift.cs` | `List`, `Random`, `Base`, `ElevatorAutoReturn`, `Doors`, `Players`, `Name`, `GameObject`, `Transform`, `Position`, `Rotation`, `Status`, `Bounds`, `RelativeBounds`, `Type`, `Group`, `IsOperative`, `IsMoving`, `IsLocked`, `AnimationTime`, `RotationTime`, `DoorOpenTime`, `DoorCloseTime`, `MoveTime`, `CurrentLevel`, `CurrentDestination`, `Get`, `TryMeltPlayer`, `TryStart`, `ChangeLock`, `IsInElevator`, `ToString` |
| `Lockers/Chamber.cs` | `Chamber`, `List`, `Base`, `Locker`, `Position`, `Rotation`, `GameObject`, `Transform`, `ToBeSpawned`, `Spawnpoints`, `AcceptableTypes`, `RequiredPermissions`, `UseMultipleSpawnpoints`, `Spawnpoint`, `InitiallySpawn`, `Cooldown`, `IsOpen`, `Id`, `CurrentCooldown`, `CanInteract`, `AddItem`, `SpawnItem`, `AddItemToSpawn`, `GetRandomSpawnPoint`, `ToString` |
| `Lockers/Locker.cs` | `Locker`, `List`, `Base`, `Type`, `GameObject`, `Transform`, `Position`, `Rotation`, `PositionSync`, `Room`, `Zone`, `Chambers`, `OpenedChambers`, `RandomChamberPosition`, `Get`, `Random`, `AddItem`, `ToString` |
| `Log.cs` | `DebugEnabled`, `Info`, `Debug`, `DebugObject`, `Warn`, `Error`, `Send`, `SendRaw`, `Assert` |
| `Map.cs` | `IsLczDecontaminated`, `DecontaminationState`, `RemainingDecontaminationTime`, `PocketDimensionTeleports`, `Seed`, `LczLayout`, `HczLayout`, `EzLayout`, `IsDecontaminationEnabled`, `EscapeZones`, `AmbientSoundPlayer`, `SqueakSpawner`, `StaffMessage`, `Broadcast`, `ShowHint`, `ShowRoundSummary`, `HideRoundSummary`, `DimScreens`, `UndimScreens`, `WarheadExplosionEffect`, `PlaySquishSound`, `ClearBroadcasts`, `StartDecontamination`, `TurnOnAllLights`, `TurnOffAllLights`, `ChangeLightsColor`, `ResetLightsColor`, `GetRandomPickup`, `PlayAmbientSound`, `CleanAllItems`, `CleanAllRagdolls`, `Clean`, `PlaceBlood`, `SpawnBlood`, `SpawnDecal`, `GetNearCameras`, `Explode`, `ExplodeEffect`, `PlayGunSound`, `SpawnMice` |
| `Message.cs` | `Message`, `Content`, `Duration`, `Type`, `Show`, `ToString` |
| `Npc.cs` | `Npc`, `List`, `Position`, `FollowedPlayer`, `MaxDistance`, `MinDistance`, `Speed`, `Get`, `Spawn`, `DestroyAll`, `Follow`, `Destroy`, `LateDestroy`, `TryMoveRelative`, `TryAddHorizontalLook`, `TryAddVerticalLook`, `TryLookAtPoint`, `TryLookAtDirection`, `TryJump`, `TryEatCandy`, `GetActions`, `EquipItem`, `HolsterItem`, `CancelUseItem`, `TryShoot`, `TryReload`, `TryZoom`, `TryRunItemAction`, `TryStopItemAction`, `IsBeingDone`, `TryRunSubroutineAction`, `TryStopSubroutineAction`, `TryRunAction`, `TryStopAction` |
| `Objectives/EscapeObjective.cs` | `Base`, `Type`, `Escape` |
| `Objectives/GeneratorActivatedObjective.cs` | `Base`, `Type`, `Activate` |
| `Objectives/HumanDamageObjective.cs` | `Base`, `Type`, `Damage` |
| `Objectives/HumanKillObjective.cs` | `Base`, `Type`, `IsValidEnemy`, `Kill` |
| `Objectives/HumanObjective.cs` | `Base`, `ObjectiveFootprint`, `TimeReward`, `InfluenceReward`, `Achiever`, `Achieve` |
| `Objectives/Objective.cs` | `List`, `Base`, `Type`, `Get`, `ReduceTimer`, `GrantInfluence`, `Achieve`, `IsValidFaction` |
| `Objectives/ScpItemPickupObjective.cs` | `Base`, `Type`, `AddItem` |
| `Paths.cs` | `AppData`, `ManagedAssemblies`, `ServerConfig`, `Exiled`, `Plugins`, `Dependencies`, `Configs`, `IndividualConfigs`, `LoaderConfig`, `Config`, `BackupConfig`, `Translations`, `IndividualTranslations`, `BackupTranslations`, `Log`, `Reload`, `GetConfigPath`, `GetTranslationPath` |
| `Pickups/AmmoPickup.cs` | `Base`, `MaxDisplayedAmmo`, `AmmoType`, `Ammo`, `ToString` |
| `Pickups/BodyArmorPickup.cs` | `Base`, `Equippable`, `Holsterable`, `IsWorn`, `RemoveExcessOnDrop`, `HelmetEfficacy`, `VestEfficacy`, `StaminaUseMultiplier`, `StaminaRegenMultiplier`, `MovementSpeedMultiplier`, `AmmoLimits`, `CategoryLimits`, `ToString` |
| `Pickups/ExplosiveGrenadePickup.cs` | `MaxRadius`, `ScpDamageMultiplier`, `BurnDuration`, `DeafenDuration`, `ConcussDuration` |
| `Pickups/FirearmPickup.cs` | `Base`, `IsDistributed`, `AmmoType`, `AmmoItemType`, `MaxAmmo`, `Ammo`, `AmmoDrain`, `Attachments`, `Damage`, `Inaccuracy`, `Penetration`, `DamageFalloffDistance`, `Distribute`, `ToString` |
| `Pickups/FlashGrenadePickup.cs` | `MinimalDurationEffect`, `AdditionalBlindedEffect`, `SurfaceDistanceIntensifier` |
| `Pickups/GrenadePickup.cs` | `FuseTime`, `ProjectileType`, `Base`, `Explode` |
| `Pickups/JailbirdPickup.cs` | `Base`, `MeleeDamage`, `ChargeDamage`, `FlashDuration`, `ConcussionDuration`, `Radius`, `TotalDamageDealt`, `TotalCharges`, `WearState`, `ToString` |
| `Pickups/KeycardPickup.cs` | `Permissions`, `Base` |
| `Pickups/Keycards/ChaosKeycardPickup.cs` | `SnakeEngine`, `ToString` |
| `Pickups/Keycards/CustomKeycardPickup.cs` | `Permissions`, `KeycardLevels`, `PermissionsColor`, `ItemName`, `Color`, `FindMatch`, `Resync`, `ToString` |
| `Pickups/Keycards/ManagementKeycardPickup.cs` | `Label`, `LabelColor`, `Create` |
| `Pickups/Keycards/MetalKeycardPickup.cs` | `NameTag`, `Label`, `LabelColor`, `Wear`, `SerialNumber`, `Create` |
| `Pickups/Keycards/SingleUseKeycardPickup.cs` | `Uses`, `TimeToDestroy`, `Permissions`, `AllowClosingDoors`, `ToString` |
| `Pickups/Keycards/Site02KeycardPickup.cs` | `NameTag`, `Label`, `LabelColor`, `Wear`, `Create` |
| `Pickups/Keycards/TaskForceKeycardPickup.cs` | `NameTag`, `SerialNumber`, `Rank`, `Create` |
| `Pickups/MicroHIDPickup.cs` | `Base`, `CycleController`, `Energy`, `State`, `WindUpProgress`, `LastFiringMode`, `Fire`, `Explode`, `TryGetFireController`, `TryGetLastFireController`, `ToString` |
| `Pickups/Pickup.cs` | `List`, `GameObject`, `Transform`, `Rigidbody`, `Room`, `PhysicsModule`, `Serial`, `Scale`, `Weight`, `PickupTime`, `Base`, `Type`, `Category`, `IsLocked`, `Info`, `PreviousOwner`, `InUse`, `Position`, `RelativePosition`, `Rotation`, `IsSpawned`, `Get`, `Create`, `CreateAndSpawn`, `PickupTimeForPlayer`, `Spawn`, `UnSpawn`, `Destroy`, `Clone`, `ToString` |
| `Pickups/Projectiles/EffectGrenadeProjectile.cs` | `EffectGrenadeProjectile`, `Base`, `ToString` |
| `Pickups/Projectiles/ExplosionGrenadeProjectile.cs` | `ExplosionGrenadeProjectile`, `Base`, `MaxRadius`, `MinimalDurationEffect`, `BurnDuration`, `DeafenDuration`, `ConcussDuration`, `ScpDamageMultiplier`, `ToString` |
| `Pickups/Projectiles/FlashbangProjectile.cs` | `FlashbangProjectile`, `Base`, `MinimalDurationEffect`, `AdditionalBlindedEffect`, `SurfaceDistanceIntensifier`, `ToString` |
| `Pickups/Projectiles/Projectile.cs` | `Base`, `ProjectileType`, `Create`, `CreateAndSpawn`, `Activate`, `Spawn`, `ToString` |
| `Pickups/Projectiles/Scp018Projectile.cs` | `Scp018Projectile`, `Base`, `PhysicsModule`, `MaxVelocity`, `VelocityPerBounce`, `IgnoreFriendlyFire`, `FriendlyFireTime`, `Damage`, `ToString` |
| `Pickups/Projectiles/Scp2176Projectile.cs` | `Scp2176Projectile`, `Base`, `IsAlreadyTriggered`, `DropSound`, `ToString` |
| `Pickups/Projectiles/TimeGrenadeProjectile.cs` | `Base`, `IsAlreadyDetonated`, `FuseTime`, `IsActive`, `Explode`, `ToString` |
| `Pickups/RadioPickup.cs` | `Base`, `BatteryLevel`, `Range`, `IsEnabled`, `ToString` |
| `Pickups/Scp1509Pickup.cs` | `Base`, `ShieldRegenRate`, `ShieldDecayRate`, `ShieldOnDamagePause`, `UnequipDecayDelay`, `ToString` |
| `Pickups/Scp1576Pickup.cs` | `Base`, `ToString` |
| `Pickups/Scp244Pickup.cs` | `Base`, `Lifetime`, `GrowSpeed`, `TimeToGrow`, `CurrentDiameter`, `CurrentSizePercent`, `MaxDiameter`, `Health`, `IsBreakable`, `IsBroken`, `State`, `ActivationDot`, `Damage`, `ToString` |
| `Pickups/Scp330Pickup.cs` | `Base`, `ExposedCandy`, `Candies`, `ToString` |
| `Pickups/UsablePickup.cs` | `UseTime`, `MaxCancellableTime` |
| `Player.cs` | `Player`, `Dictionary`, `List`, `Enumerable`, `Count`, `ConnectedCount`, `UserIdsCache`, `CustomHumeShieldStat`, `ComponentsInChildren`, `FriendlyFireMultiplier`, `CustomRoleFriendlyFireMultiplier`, `UniqueRole`, `ReferenceHub`, `RoleManager`, `Ammo`, `GameObject`, `Transform`, `CurrentHint`, `HasHint`, `RadioPlayback`, `HintDisplay`, `Inventory`, `CameraTransform`, `VoiceChatMuteFlags`, `Id`, `UserId`, `RawUserId`, `AuthenticationToken`, `AuthenticationType`, `IsVerified`, `IsNPC`, `HasCustomName`, `DisplayNickname`, `CustomName`, `Nickname`, `InfoArea`, `AspectRatio`, `CustomInfo`, `InfoViewRange`, `SessionVariables`, `FakeRoles`, `DoNotTrack`, `IsConnected`, `HasReservedSlot`, `IsWhitelisted`, `RemoteAdminAccess`, `AdminChatAccess`, `KickPower`, `IsOverwatchEnabled`, `IsNoclipPermitted`, `IsNoclipEnabled`, `Cuffer`, `Position`, `RelativePosition`, `Rotation`, `Velocity`, `LeadingTeam`, `RemoteAdminPermissions`, `Role`, `FakeRoleGenerator`, `PreviousRole`, `ScpPreferences`, `IsCuffed`, `IsReloading`, `IsAimingDownWeapon`, `HasFlashlightModuleEnabled`, `IsJumping`, `IPAddress`, `Sender`, `Connection`, `NetworkIdentity`, `NetId`, `IsHost`, `IsAlive`, `IsDead`, `IsFoundationForces`, `IsNTF`, `IsCHI`, `IsScp`, `IsHuman`, `IsTutorial`, `IsFriendlyFireEnabled`, `Scale`, `IsBypassModeEnabled`, `Emotion`, `IsMuted`, `IsGlobalMuted`, `IsIntercomMuted`, `IsSpeaking`, `VoiceColor`, `VoiceChannel`, `Wearables`, `IsTransmitting`, `IsGodModeEnabled`, `UnitName`, `UnitId`, `Dangers`, `ActiveDangers`, `Health`, `MaxHealth`, `ArtificialHealth`, `MaxArtificialHealth`, `HumeShield`, `MaxHumeShield`, `HumeShieldRegenerationMultiplier`, `ActiveArtificialHealthProcesses`, `HumeShieldStat`, `CurrentItem`, `CurrentArmor`, `StaminaStat`, `Stamina`, `IsStaffBypassEnabled`, `GroupName`, `CurrentRoom`, `Zone`, `LevelName`, `Lift`, `ActiveEffects`, `Group`, `RankColor`, `RankName`, `GlobalBadge`, `BadgeHidden`, `IsNorthwoodStaff`, `IsGlobalModerator`, `IsInPocketDimension`, `IsUsingStamina`, `Ping`, `Items`, `IsInventoryEmpty`, `IsInventoryFull`, `AgreedToRecording`, `IsSpectatable`, `CurrentSpectatingPlayers`, `Preferences`, `Footprint`, `LifeIdentifier`, `IsSpawnProtected`, `Get`, `TryGet`, `GetProcessedData`, `AddReservedSlot`, `AddToWhitelist`, `ReloadReservedSlots`, `ReloadWhitelist`, `GiveReservedSlot`, `GrantWhitelist`, `SetFriendlyFire`, `TryAddFriendlyFire`, `SetCustomRoleFriendlyFire`, `TryAddCustomRoleFriendlyFire`, `TrySetCustomRoleFriendlyFire`, `TryRemoveFriendlyFire`, `TryRemoveCustomeRoleFriendlyFire`, `SetAppearance`, `ReloadWeapon`, `TryReloadWeapon`, `UnloadWeapon`, `TryUnloadWeapon`, `TryGetItem`, `SetRank`, `TrySetRank`, `Handcuff`, `RemoveHandcuffs`, `Broadcast`, `CassieAnnouncement`, `DropItem`, `DropHeldItem`, `HasItem`, `CountItem`, `RemoveItem`, `RemoveHeldItem`, `SendConsoleMessage`, `Disconnect`, `ResetStamina`, `SetScale`, `SetFakeScale`, `GetScpPreference`, `Hurt`, `Heal`, `UseItem`, `Kill`, `Vaporize`, `Ban`, `Kick`, `Mute`, `UnMute`, `BlinkTag`, `RemoteAdminMessage`, `SendStaffMessage`, `SendStaffPing`, `ClearBroadcasts`, `EnableWearables`, `DisableWearables`, `AddAmmo`, `SetAmmo`, `GetAmmo`, `DropAmmo`, `GetAmmoLimit`, `SetAmmoLimit`, `ResetAmmoLimit`, `HasCustomAmmoLimit`, `GetCategoryLimit`, `SetCategoryLimit`, `ResetCategoryLimit`, `HasCustomCategoryLimit`, `GrantLoadout`, `AddItem`, `TryAddCandy`, `TryRemoveCandу`, `ResetInventory`, `ClearInventory`, `ClearItems`, `ClearAmmo`, `DropItems`, `ThrowGrenade`, `ThrowItem`, `ShowHint`, `ShowRoundSummary`, `HideRoundSummary`, `DimScreen`, `UndimScreen`, `SendWarheadExplosionEffect`, `PlaySquishSound`, `Message`, `ShowHitMarker`, `TryGetSessionVariable`, `PlayShieldBreakSound`, `GetModule`, `IsEffectActive`, `DisableAllEffects`, `DisableEffect`, `DisableEffects`, `EnableEffect`, `SyncEffect`, `ApplyRandomEffect`, `EnableEffects`, `SyncEffects`, `GetEffect`, `TryGetEffect`, `GetEffectIntensity`, `ChangeEffectIntensity`, `GetDanger`, `TryGetDanger`, `OpenReportWindow`, `PlaceTantrum`, `AddAhp`, `AddRegeneration`, `Reconnect`, `PlayGunSound`, `PlaceBlood`, `SendHitEffect`, `GetNearCameras`, `Teleport`, `RandomTeleport`, `AddComponent`, `GetComponent`, `TryGetComponent`, `TryGetRaycast`, `TryGetRaycastedHitbox`, `TryGetRaycastedPlayer`, `HasComponent`, `GetCooldownItem`, `SetCooldownItem`, `Explode`, `ExplodeEffect`, `Equals`, `GetHashCode`, `ToString` |
| `Plugin.cs` | `Plugin`, `Assembly`, `Name`, `Prefix`, `Author`, `Priority`, `Version`, `RequiredExiledVersion`, `IgnoreRequiredVersionCheck`, `Commands`, `Config`, `InternalTranslation`, `ConfigPath`, `TranslationPath`, `OnEnabled`, `OnDisabled`, `OnReloaded`, `OnRegisteringCommands`, `GetCommand`, `OnUnregisteringCommands`, `CompareTo`, `Translation` |
| `Pools/DictionaryPool.cs` | `Pool`, `Get`, `Return`, `ToArrayReturn` |
| `Pools/HashSetPool.cs` | `Pool`, `Get`, `Return`, `ToArrayReturn` |
| `Pools/IPool.cs` | `Get`, `Return` |
| `Pools/ListPool.cs` | `Pool`, `Get`, `Return`, `ToArrayReturn` |
| `Pools/QueuePool.cs` | `Pool`, `Get`, `Return`, `ToArrayReturn` |
| `Pools/StringBuilderPool.cs` | `Pool`, `Get`, `Return`, `ToStringReturn` |
| `PrefabHelper.cs` | `PrefabToGameObjectAndComponent`, `PrefabToGameObject`, `GetPrefabAttribute`, `GetPrefab`, `TryGetPrefab`, `Spawn` |
| `Ragdoll.cs` | `List`, `FreezeTime`, `AllowCleanUp`, `Base`, `GameObject`, `Transform`, `NetworkInfo`, `DamageHandler`, `SpecialRigidbodies`, `DeathAnimations`, `IsFrozen`, `CanBeCleanedUp`, `Name`, `Nickname`, `Scale`, `ExistenceTime`, `Owner`, `CreationTime`, `Role`, `IsExpired`, `IsConsumed`, `IsSpawned`, `Room`, `Zone`, `Position`, `Rotation`, `RagdollScale`, `DeathReason`, `GetLast`, `TryCreate`, `CreateAndSpawn`, `Get`, `Destroy`, `Spawn`, `UnSpawn`, `ToString` |
| `Recontainer.cs` | `Base`, `ContainmentGates`, `IsCassieBusy`, `EngagedGeneratorCount`, `IsContainmentZoneOpen`, `IsContainmentZoneLocked`, `OverchargeDelay`, `LockdownDuration`, `ActivatorButton`, `ActivatorButtonPosition`, `ActivatorWindow`, `ActivatorPosition`, `ActivatorLerpSpeed`, `ProgressAnnouncement`, `CountdownAnnouncement`, `ContainmentSuccessAnnouncement`, `ContainmentFailureAnnouncement`, `AllGeneratorsActivatedAnnouncement`, `IsContainmentSequenceDone`, `IsContainmentSequenceSuccessful`, `LockedDoors`, `TryKillScp079`, `PlayAnnouncement`, `BeginOvercharge`, `EndOvercharge`, `AnnounceEngagementStatus`, `RefreshEngamentStatus`, `Recontain`, `RefreshActivator`, `BreakGlass` |
| `Respawn.cs` | `PausedWaves`, `FactionInfluence`, `NtfHelicopter`, `ChaosVan`, `NextKnownSpawnableFaction`, `CurrentState`, `IsSpawning`, `ProtectionEnabled`, `ProtectionTime`, `ProtectedCanShoot`, `ProtectedTeams`, `TryGetWaveBase`, `TryGetWaveBases`, `AdvanceTimer`, `PlayEffect`, `SummonNtfChopper`, `SummonChaosInsurgencyVan`, `GrantTokens`, `RemoveTokens`, `ModifyTokens`, `TryGetTokens`, `SetTokens`, `GrantInfluence`, `RemoveInfluence`, `GetInfluence`, `SetInfluence`, `ForceWave`, `PauseWave`, `PauseWaves`, `ResumeWaves`, `RestartWave`, `RestartWaves`, `TryGetFactionInfluence` |
| `Roles/DestroyedRole.cs` | `Type` |
| `Roles/FilmMakerRole.cs` | `Type`, `CameraRotation`, `Base` |
| `Roles/FpcRole.cs` | `FirstPersonController`, `RelativePosition`, `ClientRelativePosition`, `Model`, `Gravity`, `Scale`, `IsFallDamageEnable`, `FallDamageMultiplier`, `RotationDetected`, `WalkingSpeed`, `SprintingSpeed`, `JumpingSpeed`, `CrouchingSpeed`, `Velocity`, `MovementDetected`, `CanSendInputs`, `IsInvisible`, `IsUsingStamina`, `StaminaUsageMultiplier`, `StaminaRegenMultiplier`, `IsInvisibleFor`, `MoveState`, `IsCrouching`, `IsGrounded`, `MovementSpeed`, `IsInDarkness`, `VerticalRotation`, `HorizontalRotation`, `IsAfk`, `IsHumeShieldedRole`, `IsNoclipEnabled`, `Ragdoll`, `VoiceModule`, `VisibilityController`, `SpectatableModuleBase`, `TryGetBoneTransform`, `ResetStamina`, `Jump` |
| `Roles/HumanRole.cs` | `Type`, `UnitName`, `UnitNameId`, `UsesUnitNames`, `Base`, `HumeShieldModule`, `GetArmorEfficacy` |
| `Roles/IHumeShieldRole.cs` | — (inspect) |
| `Roles/ISubroutinedScpRole.cs` | — (inspect) |
| `Roles/IVoiceRole.cs` | `VoiceModule` |
| `Roles/NoneRole.cs` | `Type`, `VoiceModule` |
| `Roles/OverwatchRole.cs` | `Type`, `Base`, `GetObfuscatedRole` |
| `Roles/Role.cs` | `Owner`, `Type`, `Base`, `SpawnReason`, `SpawnFlags`, `Team`, `Side`, `Color`, `Name`, `ActiveTime`, `IsDead`, `IsAlive`, `IsValid`, `LifeIdentifier`, `RandomSpawnLocation`, `RoleTypeId`, `Equals`, `ToString`, `GetHashCode`, `Set` |
| `Roles/Scp0492Role.cs` | `Type`, `SubroutineModule`, `HumeShieldModule`, `AttackAbility`, `BloodlustAbility`, `ConsumeAbility`, `ResurrectNumber`, `AttackDamage`, `SimulatedStare`, `BloodlustActive`, `IsConsuming`, `RagdollConsuming`, `AttackCooldown`, `IsInConsumeRange` |
| `Roles/Scp049Role.cs` | `TurnedPlayers`, `Type`, `SubroutineModule`, `HumeShieldModule`, `ResurrectAbility`, `AttackAbility`, `CallAbility`, `SenseAbility`, `IsRecalling`, `IsCallActive`, `RecallingPlayer`, `RecallingRagdoll`, `DeadZombies`, `ResurrectedPlayers`, `RespectPreferences`, `AllowFallback`, `CallCooldown`, `GoodSenseCooldown`, `RemainingAttackCooldown`, `RemainingCallDuration`, `RemainingGoodSenseDuration`, `SenseDistance`, `Base`, `LoseSenseTarget`, `Resurrect`, `Attack`, `Sense`, `RefreshCallDuration`, `GetResurrectionCount`, `CanResurrect`, `IsInRecallRange`, `GetSpawnChance` |
| `Roles/Scp079Role.cs` | `TurnedPlayers`, `Type`, `SubroutineModule`, `SpeakerAbility`, `DoorStateChanger`, `DoorLockChanger`, `AuxManager`, `TierManager`, `RewardManager`, `PingAbility`, `TeslaAbility`, `LockdownRoomAbility`, `BlackoutRoomAbility`, `BlackoutZoneAbility`, `LostSignalHandler`, `CurrentCameraSync`, `ScannerTracker`, `ScannerZoneSelector`, `Camera`, `CanTransmit`, `MarkedRooms`, `Speaker`, `LockedDoor`, `RespectPreferences`, `AllowFallback`, `Abilities`, `Experience`, `CameraPosition`, `RelativeExperience`, `Level`, `LevelIndex`, `NextLevelThreshold`, `Energy`, `MaxEnergy`, `RoomLockdownCooldown`, `RemainingLockdownDuration`, `BlackoutCount`, `BlackoutCapacity`, `BlackoutZoneCooldown`, `Scp2176LostTime`, `RollRotation`, `IsLost`, `LostTime`, `EnergyRegenerationSpeed`, `VoiceModule`, `Base`, `UnlockAllDoors`, `LoseSignal`, `AddExperience`, `LockDoor`, `UnlockDoor`, `MarkRoom`, `MarkRooms`, `UnmarkRoom`, `ClearMarkedRooms`, `GetSwitchCost`, `GetCost`, `BlackoutRoom`, `BlackoutZone`, `Ping`, `LockdownRoom`, `CancelLockdown`, `ActivateTesla`, `GetSpawnChance` |
| `Roles/Scp096Role.cs` | `TurnedPlayers`, `Type`, `SubroutineModule`, `HumeShieldModule`, `RageCycleAbility`, `RageManager`, `TargetsTracker`, `AttackAbility`, `TryNotToCryAbility`, `ChargeAbility`, `RespectPreferences`, `AllowFallback`, `AbilityState`, `RageState`, `CanReceiveTargets`, `AttackPossible`, `HeadTransform`, `ChargeCooldown`, `RemainingChargeDuration`, `EnrageCooldown`, `EnragedTimeLeft`, `TotalEnrageTime`, `TryNotToCryActive`, `Targets`, `Base`, `AddTarget`, `RemoveTarget`, `Enrage`, `Calm`, `HasTarget`, `IsObserved`, `ClearTargets`, `Attack`, `Charge`, `ShowRageInput`, `GetSpawnChance` |
| `Roles/Scp106Role.cs` | `Type`, `SubroutineModule`, `HumeShieldModule`, `VigorAbility`, `VigorComponent`, `Attack`, `StalkAbility`, `HuntersAtlasAbility`, `SinkholeController`, `MovementModule`, `RespectPreferences`, `AllowFallback`, `Vigor`, `IsSubmerged`, `CanActivateTesla`, `CanStopStalk`, `IsSlowdown`, `SinkholeCurrentTime`, `IsDuringAnimation`, `IsSinkholeHidden`, `SinkholeState`, `SinkholeTargetDuration`, `AttackDamage`, `CaptureCooldown`, `RemainingSinkholeCooldown`, `IsStalking`, `Base`, `UsePortal`, `CapturePlayer`, `GetSpawnChance` |
| `Roles/Scp1507Role.cs` | `Type`, `SubroutineModule`, `HumeShieldModule`, `Base`, `RespectPreferences`, `AllowFallback`, `GetSpawnChance` |
| `Roles/Scp173Role.cs` | `TurnedPlayers`, `Type`, `SubroutineModule`, `HumeShieldModule`, `MovementModule`, `ObserversTracker`, `BlinkTimer`, `TeleportAbility`, `TantrumAbility`, `BreakneckSpeedsAbility`, `AudioPlayer`, `RespectPreferences`, `AllowFallback`, `RemainingBreakneckCooldown`, `RemainingTantrumCooldown`, `IsObserved`, `ObservingPlayers`, `MaxMovementSpeed`, `MovementSpeed`, `SimulatedStare`, `BlinkReady`, `BlinkCooldown`, `BlinkDistance`, `BreakneckActive`, `Base`, `PlaceTantrum`, `SendAudio`, `Blink`, `GetSpawnChance` |
| `Roles/Scp3114Role.cs` | `Type`, `SubroutineModule`, `HumeShieldModule`, `Slap`, `Dance`, `Reveal`, `Identity`, `History`, `FakeModelManager`, `Disguise`, `VoiceLines`, `Base`, `RespectPreferences`, `AllowFallback`, `SlapDamage`, `StrangleTarget`, `StolenRole`, `IdentityRagdoll`, `UnitId`, `DisguiseStatus`, `DisguiseDuration`, `WarningTime`, `NextDanceType`, `UpdateIdentity`, `ResetIdentity`, `PlaySound`, `GetSpawnChance`, `StartDancing`, `StopDancing` |
| `Roles/Scp939Role.cs` | `Type`, `SubroutineModule`, `HumeShieldModule`, `ClawAbility`, `FocusAbility`, `LungeAbility`, `MimicPointController`, `AmnesticCloudAbility`, `EnvironmentalMimicry`, `FootstepRippleTrigger`, `FirearmRippleTrigger`, `MimicryRecorder`, `RespectPreferences`, `AllowFallback`, `AttackCooldown`, `IsFocused`, `IsLunging`, `LungeState`, `AmnesticCloudCooldown`, `AmnesticCloudDuration`, `MimicryCooldown`, `SavedVoices`, `MimicryPointActive`, `MimicryPointPosition`, `VisiblePlayers`, `Base`, `ClearRecordings`, `PlayRippleSound`, `CreateCloud`, `PlaceMimicPoint`, `DestroyCurrentMimicPoint`, `GetSpawnChance` |
| `Roles/SpectatorRole.cs` | `Type`, `DeathTime`, `DeadTime`, `DeathPosition`, `IsReadyToRespawn`, `SpectatedPlayer`, `Base`, `VoiceModule` |
| `Room.cs` | `List`, `Name`, `GameObject`, `Transform`, `Position`, `Rotation`, `Zone`, `RoomName`, `LevelName`, `RoomShape`, `Type`, `Identifier`, `TeslaGate`, `Players`, `Windows`, `Doors`, `Speakers`, `Cameras`, `RoomLightControllers`, `NearestRooms`, `Pickups`, `Color`, `AreLightsOff`, `RoomLightControllerNetIdentity`, `RoomLightController`, `Get`, `FindParentRoom`, `Random`, `LocalPosition`, `WorldPosition`, `TurnOffLights`, `LockDown`, `Blackout`, `UnlockAll`, `ResetColor`, `ToString` |
| `Round.cs` | `IgnoredPlayers`, `ElapsedTime`, `StartedTime`, `IsStarted`, `InProgress`, `IsEnded`, `IsLobby`, `LastClassList`, `ExtraTargetCount`, `IsLocked`, `IsLobbyLocked`, `EscapedDClasses`, `EscapedScientists`, `Kills`, `SurvivingSCPs`, `KillsByScp`, `ChangedIntoZombies`, `LobbyWaitingTime`, `NextRoundAction`, `UptimeRounds`, `AliveSides`, `Restart`, `RestartSilently`, `EndRound`, `Start` |
| `Scp3114Ragdoll.cs` | `Base`, `DisguiseRole`, `RevealDelay`, `RevealDuration`, `RevealElapsed`, `IsPlayingAnimation` |
| `Scp559.cs` | `Scp559`, `List`, `PopulatedRooms`, `SpawnPositions`, `AvailableSpawnpoints`, `PedestalOffset`, `Base`, `RemainingSlices`, `IsSpawned`, `RemainingTime`, `RespawnTime`, `Position`, `Get`, `TryGetSpawnpoint` |
| `Scp914.cs` | `Scp914Controller`, `KnobStatus`, `ConfigMode`, `GameObject`, `Transform`, `IntakePosition`, `OutputPosition`, `MovingVector`, `IsWorking`, `InsideIntake`, `IntakeBooth`, `OutputBooth`, `Doors`, `Scp914InputObject`, `PlaySound`, `Start` |
| `Scp956.cs` | `Singleton`, `IsSpawned`, `Position`, `InitPos`, `Rotation`, `InitRotation`, `IsFlying`, `CurrentTarget`, `IsCapybara`, `AvailableZones`, `SpawnBehindTarget` |
| `Server.cs` | `PluginAssemblies`, `Host`, `Broadcast`, `SendSpawnMessage`, `Name`, `Version`, `StreamingAllowed`, `IsBeta`, `BuildType`, `PermissionsHandler`, `IpAddress`, `IsDedicated`, `Port`, `Tps`, `SmoothTps`, `MaxTps`, `Frametime`, `FriendlyFire`, `PlayerCount`, `PlayerConnectedCount`, `MaxPlayerCount`, `LateJoinEnabled`, `LateJoinTime`, `IsHeavilyModded`, `IsTransparentlyModded`, `IsWhitelisted`, `WhitelistedPlayers`, `IsVerified`, `IsIdleModeEnabled`, `SessionVariables`, `Restart`, `Shutdown`, `RestartRedirect`, `ShutdownRedirect`, `ExecuteCommand`, `TryGetSessionVariable` |
| `Spawn/DynamicSpawnPoint.cs` | `Location`, `Chance`, `Name`, `Position` |
| `Spawn/LockerSpawnPoint.cs` | `Zone`, `UseChamber`, `Offset`, `Type`, `Chance`, `Name`, `Position`, `GetSpawningInfo` |
| `Spawn/RoleSpawnPoint.cs` | `Role`, `Chance`, `Name`, `Position` |
| `Spawn/RoomSpawnPoint.cs` | `Room`, `Offset`, `Chance`, `Name`, `Position` |
| `Spawn/SpawnLocation.cs` | `SpawnLocation`, `RoleType`, `Position`, `HorizontalRotation` |
| `Spawn/SpawnPoint.cs` | `Name`, `Chance`, `Position`, `Deconstruct` |
| `Spawn/SpawnProperties.cs` | `Limit`, `DynamicSpawnPoints`, `StaticSpawnPoints`, `RoleSpawnPoints`, `RoomSpawnPoints`, `LockerSpawnPoints`, `Count` |
| `Spawn/StaticSpawnPoint.cs` | `Name`, `Chance`, `Position` |
| `TeslaGate.cs` | `List`, `IgnoredPlayers`, `IgnoredRoles`, `IgnoredTeams`, `Base`, `GameObject`, `Transform`, `Position`, `Rotation`, `Room`, `IsShocking`, `InactiveTime`, `HurtRange`, `TriggerRange`, `IdleRange`, `ActivationTime`, `CooldownTime`, `IsIdling`, `UseInstantBurst`, `TantrumsToDestroy`, `PlayersInHurtRange`, `PlayersInIdleRange`, `PlayersInTriggerRange`, `Get`, `TryGet`, `Trigger`, `ForceTrigger`, `IsPlayerInHurtRange`, `IsPlayerInIdleRange`, `IsPlayerInTriggerRange`, `CanBeIdle`, `CanBeTriggered` |
| `Toys/AdminToy.cs` | `List`, `AdminToyBase`, `ToyType`, `Player`, `Footprint`, `Position`, `Rotation`, `Scale`, `GameObject`, `Transform`, `MovementSmoothing`, `IsStatic`, `Get`, `Spawn`, `UnSpawn`, `Destroy` |
| `Toys/CameraToy.cs` | `EzArmCameraPrefab`, `EzCameraPrefab`, `HczCameraPrefab`, `LczCameraPrefab`, `SzCameraPrefab`, `Base`, `VerticalConstraint`, `HorizontalConstraint`, `ZoomConstraint`, `Room`, `Name`, `Create` |
| `Toys/Capybara.cs` | `Prefab`, `Base`, `Collidable`, `Create` |
| `Toys/InteractableToy.cs` | `Prefab`, `Base`, `Shape`, `InteractionDuration`, `IsLocked`, `Create` |
| `Toys/Light.cs` | `Prefab`, `Base`, `Intensity`, `Range`, `SpotAngle`, `InnerSpotAngle`, `ShadowStrength`, `Color`, `LightShape`, `LightType`, `ShadowType`, `Create`, `Get` |
| `Toys/Primitive.cs` | `Prefab`, `Base`, `Type`, `Color`, `Collidable`, `Visible`, `Flags`, `Create`, `Get` |
| `Toys/ShootingTargetToy.cs` | `SportShootingTargetPrefab`, `DboyShootingTargetPrefab`, `BinaryShootingTargetPrefab`, `Base`, `GameObject`, `Bullseye`, `VerificationRule`, `BullseyePosition`, `BullseyeRadius`, `MaxHealth`, `Health`, `AutoResetTime`, `Scale`, `IsSynced`, `Type`, `Create`, `Get`, `Clear`, `Damage` |
| `Toys/Speaker.cs` | `Prefab`, `Base`, `Volume`, `IsSpatial`, `MaxDistance`, `MinDistance`, `ControllerId`, `Create`, `Play` |
| `Toys/Text.cs` | `Prefab`, `Base`, `TextFormat`, `DisplaySize`, `Create` |
| `Toys/Waypoint.cs` | `Prefab`, `Base`, `Priority`, `VisualizeBounds`, `Bounds`, `BoundsSize`, `WaypointId`, `Create` |
| `Warhead.cs` | `Controller`, `SitePanel`, `OutsitePanel`, `Lever`, `DeadmanSwitchEnabled`, `AutoDetonate`, `OpenDoors`, `BlastDoors`, `LeverStatus`, `IsKeycardActivated`, `Status`, `IsDetonated`, `IsInProgress`, `IsOnCooldown`, `DetonationTimer`, `RealDetonationTimer`, `IsLocked`, `Kills`, `CanBeStarted`, `CloseBlastDoors`, `OpenBlastDoors`, `TriggerDoors`, `Start`, `Stop`, `Detonate`, `Shake`, `CanBeDetonated` |
| `Waves/TimedWave.cs` | `TimedWave`, `Base`, `Name`, `IsMiniWave`, `Timer`, `Faction`, `Team`, `SpawnableFaction`, `MaxAmount`, `Announcement`, `TryGetTimedWaves`, `TryGetTimedWave`, `GetTimedWaves`, `Destroy`, `PopulateQueue`, `PlayAnnouncement` |
| `Waves/WaveTimer.cs` | `WaveTimer`, `Base`, `Name`, `IsMiniWave`, `TimeLeft`, `TimePassed`, `PauseTimeLeft`, `PausedFor`, `IsPaused`, `IsReady`, `IsRespawnable`, `DefaultSpawnInterval`, `SpawnInterval`, `TryGetWaveTimers`, `GetWaveTimers`, `Destroy`, `Pause`, `Unpause`, `Reset`, `Update`, `AddTime`, `SetTime` |
| `Window.cs` | `List`, `Base`, `GameObject`, `Transform`, `Room`, `Type`, `Zone`, `Position`, `IsBreakable`, `IsBroken`, `Health`, `Rotation`, `DisableScpDamage`, `SyncStatus`, `LastAttacker`, `Get`, `TryGet`, `BreakWindow`, `DamageWindow`, `ToString` |
| `Workstation.cs` | `List`, `Base`, `GameObject`, `Transform`, `Room`, `Zone`, `Position`, `Rotation`, `PositionSync`, `Status`, `Stopwatch`, `KnownUser`, `Get`, `TryGet`, `IsInRange`, `Interact`, `ToString` |

### EXILED CustomItems API (13 файлов)

| Файл | Найденные имена публичных методов и свойств (без перегрузок) |
|---|---|
| `EventArgs/OwnerChangingRoleEventArgs.cs` | `OwnerChangingRoleEventArgs`, `Item` |
| `EventArgs/OwnerDyingEventArgs.cs` | `OwnerDyingEventArgs`, `Item` |
| `EventArgs/OwnerEscapingEventArgs.cs` | `OwnerEscapingEventArgs`, `Item` |
| `EventArgs/OwnerHandcuffingEventArgs.cs` | `OwnerHandcuffingEventArgs`, `Item` |
| `EventArgs/UpgradingEventArgs.cs` | `UpgradingEventArgs`, `Item` |
| `EventArgs/UpgradingItemEventArgs.cs` | `UpgradingItemEventArgs` |
| `Extensions.cs` | `ResetInventory`, `Register`, `Unregister` |
| `Features/CustomArmor.cs` | `Type`, `StaminaUseMultiplier`, `HelmetEfficacy`, `VestEfficacy`, `AmmoLimits`, `CategoryLimits`, `Give` |
| `Features/CustomGoggles.cs` | `Type`, `WearingTime`, `RemovingTime`, `Remove1344Effect`, `CanBeRemoveSafely` |
| `Features/CustomGrenade.cs` | `Type`, `ExplodeOnCollision`, `FuseTime`, `Throw`, `Check` |
| `Features/CustomItem.cs` | `Registered`, `Id`, `Name`, `Description`, `Weight`, `SpawnProperties`, `Scale`, `Type`, `TrackedSerials`, `ShouldMessageOnGban`, `Get`, `TryGet`, `TrySpawn`, `TryGive`, `RegisterItems`, `UnregisterItems`, `Spawn`, `SpawnAll`, `Give`, `Init`, `Destroy`, `Check`, `ToString` |
| `Features/CustomKeycard.cs` | `Type`, `KeycardName`, `KeycardLabel`, `KeycardLabelColor`, `TintColor`, `Permissions`, `KeycardPermissionsColor`, `Wear`, `SerialNumber`, `Rank`, `Give`, `Spawn` |
| `Features/CustomWeapon.cs` | `Attachments`, `Type`, `Damage`, `ClipSize`, `FriendlyFire`, `Spawn`, `Give` |

### EXILED CustomRoles API (13 файлов)

| Файл | Найденные имена публичных методов и свойств (без перегрузок) |
|---|---|
| `Extensions.cs` | `GetCustomRoles`, `HasAnyCustomRole`, `Register`, `Unregister`, `GetActiveAbilities`, `GetSelectedAbility` |
| `Features/ActiveAbility.cs` | `AllActiveAbilities`, `Duration`, `Cooldown`, `CanUseOverride`, `LastUsed`, `ActivePlayers`, `SelectedPlayers`, `UseAbility`, `EndAbility`, `SelectAbility`, `UnSelectAbility`, `Check`, `CanUseAbility` |
| `Features/CustomAbility.cs` | `CustomAbility`, `Registered`, `Name`, `Description`, `Players`, `AbilityType`, `Get`, `TryGet`, `RegisterAbilities`, `UnregisterAbilities`, `Check`, `AddAbility`, `RemoveAbility`, `Init`, `Destroy` |
| `Features/CustomRole.cs` | `Registered`, `IsEnabled`, `Id`, `MaxHealth`, `Name`, `Description`, `CustomInfo`, `TrackedPlayers`, `Role`, `CustomAbilities`, `Inventory`, `Ammo`, `SpawnProperties`, `MinPlayers`, `KeepPositionOnSpawn`, `KeepInventoryOnSpawn`, `RemovalKillsPlayer`, `KeepRoleOnDeath`, `SpawnChance`, `IgnoreSpawnSystem`, `KeepRoleOnChangingRole`, `Broadcast`, `DisplayCustomItemMessages`, `Scale`, `Gravity`, `CustomRoleFFMultiplier`, `ConsoleMessage`, `AbilityUsage`, `SpawnedPlayers`, `Get`, `TryGet`, `RegisterRoles`, `RegisterRolesFromSource`, `UnregisterRoles`, `UnregisterFromSource`, `SyncPlayerFriendlyFire`, `ForceSyncSetPlayerFriendlyFire`, `Check`, `Init`, `Destroy`, `AddRole`, `RemoveRole`, `SetFriendlyFire`, `TryAddFriendlyFire`, `ToString` |
| `Features/Enums/CheckType.cs` | — (inspect) |
| `Features/Enums/KeypressActivationType.cs` | — (inspect) |
| `Features/Extensions/ParserExtension.cs` | `TryFindMappingEntry` |
| `Features/Interfaces/ITypeDiscriminator.cs` | — (inspect) |
| `Features/KeypressActivator.cs` | — (inspect) |
| `Features/Parsers/AbstractClassNodeTypeResolver.cs` | `AbstractClassNodeTypeResolver`, `Deserialize` |
| `Features/Parsers/AggregateExpectationTypeResolver.cs` | `AggregateExpectationTypeResolver`, `BaseType`, `TryResolve` |
| `Features/Parsers/ParsingEventBuffer.cs` | `ParsingEventBuffer`, `Current`, `MoveNext`, `Reset` |
| `Features/PassiveAbility.cs` | — (inspect) |

## Приложение D. Сверка API 15.0 по фактическим DLL Public Beta Early

Источник: `SCPSL_Data.rar`, `SCPSL_Data/Managed/LabApi.dll` (assembly version 1.2.0.0, SHA-256 `a719eb0ca3c80d89784f8ce07ad1f4e610df639822b35f1a16e10844e8b9c5f9`), `Northwood.SCPSL.dll` (assembly version 0.0.0.0, SHA-256 `54d3a309280764d230a262f8c0285bd2b340691547892d2bb5c4250532e25f07`). Игровая сборка содержит AssemblyRef LabApi 1.2.0.0. Версия assembly сама по себе не доказывает версию публичного клиента. Исследование локальное, без запуска DLL.

В отличие от предоставленного C# 14.2.8, в этой сборке 15.0 Handlers содержат **417 публичных статических полей объектов `LabEvent` / `LabEvent<T>`**, а не CLR EventDef; извлечены точные типы из FieldSig. В CLR EventDef LabApi.dll отдельно 8 событий InteractableToy, они не включены в счётчик Handlers. **44 новых ключей и 4 исчезнувших** относительно 377 объявлений 14.2.8. Игровая сборка имеет 412 MemberRef на `Handlers.*.On*` (412 уникальных ключей), из них на 412 ключей найдены 491 прямых IL call/callvirt в 28129 просмотренных методах с IL body. Декодирование размеров инструкций: 0 методов с несогласованным концом тела. Это статический индекс вызовов, не decompiler или полный граф вызовов; наличие вызова не подтверждает использование изменённого поля или фазу. Индиректные вызовы/внешние сборки не включены.

Исчезнувшие ключи: `ServerEvents.CassieAnnounced`, `ServerEvents.CassieAnnouncing`, `ServerEvents.DoorDamaged`, `ServerEvents.DoorDamaging`.

Колонки: `+` — ключ не найден в C# 14.2.8; `=` — имя сохранилось (не гарантия сигнатуры/семантики). Указаны метод и точный IL offset из предоставленного бинарника, все найденные прямые места вызова. P0 сверяет все выбранные тела методов с ILSpy и native поведением перед реализацией. Не считать каждый объект события обязательным публичным hook в SLForge.

### ObjectiveEvents (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `ActivatedGeneratorCompleted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.GeneratorActivatedObjectiveEventArgs>` | `Respawning.Objectives.GeneratorActivatedObjective.OnGeneratorEngaged` (0x060016C8, IL_012E) |
| `ActivatingGeneratorCompleting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.GeneratorActivatingObjectiveEventArgs>` | `Respawning.Objectives.GeneratorActivatedObjective.OnGeneratorEngaged` (0x060016C8, IL_006A) |
| `Completed` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ObjectiveCompletedBaseEventArgs>` | `Respawning.Objectives.EscapeObjective.OnServerRoleSet` (0x060016C3, IL_0160); `Respawning.Objectives.GeneratorActivatedObjective.OnGeneratorEngaged` (0x060016C8, IL_0133); `Respawning.Objectives.HumanDamageObjective.OnPlayerDamaged` (0x060016D0, IL_01C4); `Respawning.Objectives.HumanKillObjective.OnKill` (0x060016D6, IL_019B); `Respawning.Objectives.ScpItemPickupObjective.OnItemAdded` (0x060016E4, IL_012C) |
| `Completing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ObjectiveCompletingBaseEventArgs>` | `Respawning.Objectives.EscapeObjective.OnServerRoleSet` (0x060016C3, IL_00C0); `Respawning.Objectives.GeneratorActivatedObjective.OnGeneratorEngaged` (0x060016C8, IL_007B); `Respawning.Objectives.HumanDamageObjective.OnPlayerDamaged` (0x060016D0, IL_00E5); `Respawning.Objectives.HumanKillObjective.OnKill` (0x060016D6, IL_00BF); `Respawning.Objectives.ScpItemPickupObjective.OnItemAdded` (0x060016E4, IL_008C) |
| `DamagedScpCompleted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ScpDamagedObjectiveEventArgs>` | `Respawning.Objectives.HumanDamageObjective.OnPlayerDamaged` (0x060016D0, IL_01BF) |
| `DamagingScpCompleting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ScpDamagingObjectiveEventArgs>` | `Respawning.Objectives.HumanDamageObjective.OnPlayerDamaged` (0x060016D0, IL_00D4) |
| `EscapedCompleted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.EscapedObjectiveEventArgs>` | `Respawning.Objectives.EscapeObjective.OnServerRoleSet` (0x060016C3, IL_015B) |
| `EscapingCompleting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.EscapingObjectiveEventArgs>` | `Respawning.Objectives.EscapeObjective.OnServerRoleSet` (0x060016C3, IL_00AF) |
| `KilledEnemyCompleted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.EnemyKilledObjectiveEventArgs>` | `Respawning.Objectives.HumanKillObjective.OnKill` (0x060016D6, IL_0196) |
| `KillingEnemyCompleting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.EnemyKillingObjectiveEventArgs>` | `Respawning.Objectives.HumanKillObjective.OnKill` (0x060016D6, IL_00AE) |
| `PickedScpItemCompleted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ScpItemPickedObjectiveEventArgs>` | `Respawning.Objectives.ScpItemPickupObjective.OnItemAdded` (0x060016E4, IL_0127) |
| `PickingScpItemCompleting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ObjectiveEvents.ScpItemPickingObjectiveEventArgs>` | `Respawning.Objectives.ScpItemPickupObjective.OnItemAdded` (0x060016E4, IL_007B) |

### PlayerEvents (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `ActivatedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerActivatedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0288) |
| `ActivatingGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerActivatingGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0213) |
| `AimedWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerAimedWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.LinearAdsModule.ServerProcessCmd` (0x06006725, IL_002F) |
| `Banned` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerBannedEventArgs>` | `BanPlayer.BanUser` (0x06000981, IL_00FF) |
| `Banning` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerBanningEventArgs>` | `BanPlayer.BanUser` (0x06000981, IL_0057) |
| `CancelledUsingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerCancelledUsingItemEventArgs>` | `InventorySystem.Items.Usables.UsableItemsController.ServerReceivedStatus` (0x06005C09, IL_019A) |
| `CancellingUsingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerCancellingUsingItemEventArgs>` | `InventorySystem.Items.Usables.UsableItemsController.ServerReceivedStatus` (0x06005C09, IL_0159) |
| `ChangedAttachments` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedAttachmentsEventArgs>` | `InventorySystem.Items.Firearms.Attachments.AttachmentsServerHandler.ServerReceiveChangeRequest` (0x06006BEB, IL_008F) |
| `ChangedBadgeVisibility` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedBadgeVisibilityEventArgs>` | `ServerRoles.RefreshGlobalTag` (0x060006D3, IL_00B6); `ServerRoles.RefreshLocalTag` (0x060006D4, IL_0066); `ServerRoles.TryHideTag` (0x060006D5, IL_013D) |
| `ChangedItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedItemEventArgs>` | `InventorySystem.Inventory.ServerSelectItem` (0x0600585D, IL_0114) |
| `ChangedNickname` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedNicknameEventArgs>` | `NicknameSync.set_DisplayName` (0x0600058E, IL_0058) |
| `ChangedRadioRange` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedRadioRangeEventArgs>` | `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_0107) |
| `ChangedRole` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedRoleEventArgs>` | `PlayerRoles.PlayerRoleManager.ServerSetRole` (0x06001A6F, IL_00AA) |
| `ChangedSpectator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangedSpectatorEventArgs>` | `PlayerRoles.Spectating.SpectatorNetworking+<>c.<Init>b__0_2` (0x06001DEE, IL_00AE) |
| `ChangingAttachments` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingAttachmentsEventArgs>` | `InventorySystem.Items.Firearms.Attachments.AttachmentsServerHandler.ServerReceiveChangeRequest` (0x06006BEB, IL_0054) |
| `ChangingBadgeVisibility` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingBadgeVisibilityEventArgs>` | `ServerRoles.RefreshGlobalTag` (0x060006D3, IL_0039); `ServerRoles.RefreshLocalTag` (0x060006D4, IL_0023); `ServerRoles.TryHideTag` (0x060006D5, IL_0063); `ServerRoles.TryHideTag` (0x060006D5, IL_00BF); `ServerRoles.TryHideTag` (0x060006D5, IL_00EF) |
| `ChangingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingItemEventArgs>` | `InventorySystem.Inventory.ServerSelectItem` (0x0600585D, IL_00BA) |
| `ChangingNickname` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingNicknameEventArgs>` | `NicknameSync.set_DisplayName` (0x0600058E, IL_0016) |
| `ChangingRadioRange` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingRadioRangeEventArgs>` | `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_00DC) |
| `ChangingRole` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerChangingRoleEventArgs>` | `PlayerRoles.PlayerRoleManager.ServerSetRole` (0x06001A6F, IL_002B) |
| `CheckedHitmarker` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerCheckedHitmarkerEventArgs>` | `Hitmarker.CheckHitmarkerPerms` (0x06000394, IL_0030); `Hitmarker.CheckHitmarkerPerms` (0x06000394, IL_007C); `Hitmarker.CheckHitmarkerPerms` (0x06000394, IL_00A3) |
| `ClosedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerClosedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0129) |
| `ClosingGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerClosingGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_00A0) |
| `Cuffed` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerCuffedEventArgs>` | `InventorySystem.Disarming.DisarmingHandlers.ServerProcessDisarmMessage` (0x0600597F, IL_00B8) |
| `Cuffing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerCuffingEventArgs>` | `InventorySystem.Disarming.DisarmingHandlers.ServerProcessDisarmMessage` (0x0600597F, IL_0073) |
| `DamagedShootingTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDamagedShootingTargetEventArgs>` | `AdminToys.ShootingTarget.Damage` (0x060056D3, IL_00B5) |
| `DamagedWindow` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDamagedWindowEventArgs>` | `MapGeneration.Spawnables.BreakableGlass.Damage` (0x060042C9, IL_006E) |
| `DamagingShootingTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDamagingShootingTargetEventArgs>` | `AdminToys.ShootingTarget.Damage` (0x060056D3, IL_002C) |
| `DamagingWindow` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDamagingWindowEventArgs>` | `MapGeneration.Spawnables.BreakableGlass.Damage` (0x060042C9, IL_003B) |
| `DeactivatedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDeactivatedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0296) |
| `DeactivatingGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDeactivatingGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_022C) |
| `Death` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDeathEventArgs>` | `PlayerStatsSystem.PlayerStats.KillPlayer` (0x06001922, IL_0177) |
| `DetectedByScp1344` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDetectedByScp1344EventArgs>` | `CustomPlayerEffects.Scp1344Detected.ServerRegisterObserver` (0x0600495E, IL_003C) |
| `DoorDamaged` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDoorDamagedEventArgs>` | `Interactables.Interobjects.BreakableDoor.ServerDamage` (0x06003887, IL_00A4) |
| `DoorDamaging` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDoorDamagingEventArgs>` | `Interactables.Interobjects.BreakableDoor.ServerDamage` (0x06003887, IL_0069) |
| `DroppedAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDroppedAmmoEventArgs>` | `InventorySystem.InventoryExtensions.ServerDropAmmo` (0x0600589E, IL_013F) |
| `DroppedItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDroppedItemEventArgs>` | `InventorySystem.Inventory.ServerDropItem` (0x0600585E, IL_006E) |
| `DroppingAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDroppingAmmoEventArgs>` | `InventorySystem.InventoryExtensions.ServerDropAmmo` (0x0600589E, IL_00A9) |
| `DroppingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDroppingItemEventArgs>` | `InventorySystem.Inventory.ServerDropItem` (0x0600585E, IL_0042) |
| `DryFiredWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDryFiredWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AutomaticActionModule.UpdateServer` (0x0600650E, IL_0178); `InventorySystem.Items.Firearms.Modules.DoubleActionModule.FireDry` (0x06006605, IL_004B) |
| `DryFiringWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDryFiringWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AutomaticActionModule.UpdateServer` (0x0600650E, IL_011C); `InventorySystem.Items.Firearms.Modules.DoubleActionModule.FireDry` (0x06006605, IL_001F) |
| `Dying` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerDyingEventArgs>` | `PlayerStatsSystem.PlayerStats.KillPlayer` (0x06001922, IL_0047) |
| `EnteredHazard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEnteredHazardEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudInstance.OnEnter` (0x0600243E, IL_002B); `Hazards.SinkholeEnvironmentalHazard.OnEnter` (0x060045EE, IL_0037); `Hazards.TantrumEnvironmentalHazard.OnEnter` (0x060045FE, IL_0037) |
| `EnteredPocketDimension` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEnteredPocketDimensionEventArgs>` | `CustomPlayerEffects.PocketCorroding.Enabled` (0x06004917, IL_00D6) |
| `EnteringHazard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEnteringHazardEventArgs>` | `Hazards.EnvironmentalHazard.OnEnter` (0x060045AC, IL_0008) |
| `EnteringPocketDimension` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEnteringPocketDimensionEventArgs>` | `CustomPlayerEffects.PocketCorroding.Enabled` (0x06004917, IL_006C) |
| `Escaped` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEscapedEventArgs>` | `Escape.ServerHandlePlayer` (0x0600052D, IL_00F7) |
| `Escaping` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEscapingEventArgs>` | `Escape.ServerHandlePlayer` (0x0600052D, IL_0073) |
| `FlippedCoin` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerFlippedCoinEventArgs>` | `InventorySystem.Items.Coin.Coin.ServerProcessCmd` (0x06006D50, IL_00B3) |
| `FlippingCoin` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerFlippingCoinEventArgs>` | `InventorySystem.Items.Coin.Coin.ServerProcessCmd` (0x06006D50, IL_0062) |
| `GroupChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerGroupChangedEventArgs>` | `ServerRoles.FinalizeSetGroup` (0x060006C2, IL_01AA) |
| `GroupChanging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerGroupChangingEventArgs>` | `ServerRoles.SetGroup` (0x060006C1, IL_0023) |
| `HitregApplyingDamage` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerHitregApplyingDamageEventArgs>` | `InventorySystem.Items.Firearms.Modules.HitscanHitregModuleBase.ServerApplyDamage` (0x0600669A, IL_0015) |
| `Hurt` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerHurtEventArgs>` | `PlayerStatsSystem.PlayerStats.DealDamage` (0x06001921, IL_00A5) |
| `Hurting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerHurtingEventArgs>` | `PlayerStatsSystem.PlayerStats.DealDamage` (0x06001921, IL_007D) |
| `IdledTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerIdledTeslaEventArgs>` | `TeslaGateController.FixedUpdate` (0x06000746, IL_012B) |
| `IdlingTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerIdlingTeslaEventArgs>` | `TeslaGateController.FixedUpdate` (0x06000746, IL_009D) |
| `InspectedItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInspectedItemEventArgs>` | `InventorySystem.Items.Usables.Scp1344.Scp1344NetworkHandler.TryInspect` (0x06005E70, IL_0054); `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessCmd` (0x06005F39, IL_012A); `InventorySystem.Items.MicroHID.Modules.DrawAndInspectorModule.ServerProcessCmd` (0x060060D7, IL_0070); `InventorySystem.Items.Jailbird.JailbirdItem.ServerProcessCmd` (0x0600632F, IL_0164); `InventorySystem.Items.Firearms.Modules.SimpleInspectorModule.ServerProcessCmd` (0x06006827, IL_0051) |
| `InspectedKeycard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInspectedKeycardEventArgs>` | `InventorySystem.Items.Keycards.KeycardItem.ServerProcessCmd` (0x0600629B, IL_00AB) |
| `InspectingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInspectingItemEventArgs>` | `InventorySystem.Items.Usables.Scp1344.Scp1344NetworkHandler.TryInspect` (0x06005E70, IL_002F); `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessCmd` (0x06005F39, IL_0109); `InventorySystem.Items.MicroHID.Modules.DrawAndInspectorModule.ServerProcessCmd` (0x060060D7, IL_0027); `InventorySystem.Items.Jailbird.JailbirdItem.ServerProcessCmd` (0x0600632F, IL_0143); `InventorySystem.Items.Firearms.Modules.SimpleInspectorModule.ServerProcessCmd` (0x06006827, IL_0027) |
| `InspectingKeycard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInspectingKeycardEventArgs>` | `InventorySystem.Items.Keycards.KeycardItem.ServerProcessCmd` (0x0600629B, IL_006D) |
| `InteractedDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedDoorEventArgs>` | `Interactables.Interobjects.DoorUtils.DoorVariant.ServerInteract` (0x06003A91, IL_006F); `Interactables.Interobjects.DoorUtils.DoorVariant.ServerInteract` (0x06003A91, IL_0168) |
| `InteractedElevator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedElevatorEventArgs>` | `Interactables.Interobjects.ElevatorChamber.ServerInteract` (0x06003958, IL_007A) |
| `InteractedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_02BB) |
| `InteractedLocker` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedLockerEventArgs>` | `MapGeneration.Distributors.Locker.ServerInteract` (0x0600444A, IL_009C); `MapGeneration.Distributors.Locker.ServerInteract` (0x0600444A, IL_00DB) |
| `InteractedScp330` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedScp330EventArgs>` | `Interactables.Interobjects.Scp330Interobject.ServerInteract` (0x06003A03, IL_0154) |
| `InteractedShootingTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedShootingTargetEventArgs>` | `AdminToys.ShootingTarget.ServerInteract` (0x060056D7, IL_0088) |
| `InteractedToy` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedToyEventArgs>` | `AdminToys.InvisibleInteractableToy.ServerInteract` (0x06005658, IL_0027) |
| `InteractedWarheadLever` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractedWarheadLeverEventArgs>` | `AlphaWarheadNukesitePanel.ServerInteract` (0x06000128, IL_00C0) |
| `InteractingDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingDoorEventArgs>` | `Interactables.Interobjects.DoorUtils.DoorVariant.ServerInteract` (0x06003A91, IL_008D); `Interactables.Interobjects.DoorUtils.DoorVariant.TryResolveLock` (0x06003A9E, IL_0062) |
| `InteractingElevator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingElevatorEventArgs>` | `Interactables.Interobjects.ElevatorChamber.ServerInteract` (0x06003958, IL_0056) |
| `InteractingGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0052) |
| `InteractingLocker` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingLockerEventArgs>` | `MapGeneration.Distributors.Locker.ServerInteract` (0x0600444A, IL_003D) |
| `InteractingScp330` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingScp330EventArgs>` | `Interactables.Interobjects.Scp330Interobject.ServerInteract` (0x06003A03, IL_00BF) |
| `InteractingShootingTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingShootingTargetEventArgs>` | `AdminToys.ShootingTarget.ServerInteract` (0x060056D7, IL_0021) |
| `InteractingWarheadLever` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerInteractingWarheadLeverEventArgs>` | `AlphaWarheadNukesitePanel.ServerInteract` (0x06000128, IL_0075) |
| `ItemUsageEffectsApplying` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerItemUsageEffectsApplyingEventArgs>` | `InventorySystem.Items.Usables.UsableItemsController.Update` (0x06005C08, IL_010E) |
| `Joined` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerJoinedEventArgs>` | `NicknameSync.UserCode_CmdSetNick__String` (0x060005AE, IL_0173); `CentralAuth.PlayerAuthenticationManager.ProcessAuthenticationResponse` (0x0600553A, IL_082C) |
| `Jumped` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerJumpedEventArgs>` | `PlayerRoles.FirstPersonControl.FpcJumpController.ProcessJump` (0x060032DD, IL_003C); `PlayerRoles.FirstPersonControl.FpcJumpController.ForceJump` (0x060032DE, IL_0074) |
| `Kicked` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerKickedEventArgs>` | `BanPlayer.KickUser` (0x0600097A, IL_0057) |
| `Kicking` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerKickingEventArgs>` | `BanPlayer.KickUser` (0x0600097A, IL_0022) |
| `Leaving` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeavingEventArgs>` | `CustomNetworkManager.OnServerDisconnect` (0x060007D2, IL_001A) |
| `LeavingHazard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeavingHazardEventArgs>` | `Hazards.EnvironmentalHazard.OnExit` (0x060045AE, IL_0008) |
| `LeavingPocketDimension` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeavingPocketDimensionEventArgs>` | `PocketDimensionTeleport.TryExit` (0x06000613, IL_001D); `PocketDimensionTeleport.TryKill` (0x06000615, IL_000A) |
| `Left` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeftEventArgs>` | `ReferenceHub.OnDestroy` (0x060002DF, IL_000E) |
| `LeftHazard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeftHazardEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudInstance.OnExit` (0x06002440, IL_0012); `Hazards.SinkholeEnvironmentalHazard.OnExit` (0x060045F0, IL_0024); `Hazards.TantrumEnvironmentalHazard.OnExit` (0x06004600, IL_0037) |
| `LeftPocketDimension` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerLeftPocketDimensionEventArgs>` | `PocketDimensionTeleport.Exit` (0x06000614, IL_0080); `PocketDimensionTeleport.Kill` (0x06000616, IL_0024) |
| `MovementStateChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerMovementStateChangedEventArgs>` | `PlayerRoles.FirstPersonControl.NetworkMessages.FpcSyncData.TryApply` (0x06003483, IL_0063) |
| `Muted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerMutedEventArgs>` | `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.IntercomMuteCommand.Execute` (0x06005349, IL_00B7); `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.MuteCommand.Execute` (0x0600535B, IL_00B7) |
| `Muting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerMutingEventArgs>` | `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.IntercomMuteCommand.Execute` (0x06005349, IL_0090); `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.MuteCommand.Execute` (0x0600535B, IL_0090) |
| `OpenedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerOpenedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_013A) |
| `OpeningGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerOpeningGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_00CE) |
| `PickedUpAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickedUpAmmoEventArgs>` | `InventorySystem.Searching.AmmoSearchCompletor.Complete` (0x060058C6, IL_016D) |
| `PickedUpArmor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickedUpArmorEventArgs>` | `InventorySystem.Searching.ArmorSearchCompletor.Complete` (0x060058CB, IL_00E3) |
| `PickedUpItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickedUpItemEventArgs>` | `InventorySystem.Searching.ItemSearchCompletor.Complete` (0x060058D2, IL_009A); `InventorySystem.Searching.Scp244SearchCompletor.Complete` (0x060058DE, IL_00B6) |
| `PickedUpScp330` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickedUpScp330EventArgs>` | `InventorySystem.Searching.Scp330SearchCompletor.Complete` (0x060058E2, IL_00B3) |
| `PickingUpAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickingUpAmmoEventArgs>` | `InventorySystem.Searching.AmmoSearchCompletor.Complete` (0x060058C6, IL_006D) |
| `PickingUpArmor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickingUpArmorEventArgs>` | `InventorySystem.Searching.ArmorSearchCompletor.Complete` (0x060058CB, IL_002D) |
| `PickingUpItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickingUpItemEventArgs>` | `InventorySystem.Searching.ItemSearchCompletor.Complete` (0x060058D2, IL_0018); `InventorySystem.Searching.Scp244SearchCompletor.Complete` (0x060058DE, IL_0038) |
| `PickingUpScp330` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPickingUpScp330EventArgs>` | `InventorySystem.Searching.Scp330SearchCompletor.Complete` (0x060058E2, IL_0033) |
| `PlacedBlood` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPlacedBloodEventArgs>` | `InventorySystem.Items.Firearms.Modules.ImpactEffectsModule.ServerSendPlayerHit` (0x060066F2, IL_00BB) |
| `PlacedBulletHole` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPlacedBulletHoleEventArgs>` | `InventorySystem.Items.Firearms.Modules.ImpactEffectsModule.ServerSendImpactDecal` (0x060066F0, IL_00AE) |
| `PlacingBlood` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPlacingBloodEventArgs>` | `InventorySystem.Items.Firearms.Modules.ImpactEffectsModule.ServerSendPlayerHit` (0x060066F2, IL_006F) |
| `PlacingBulletHole` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPlacingBulletHoleEventArgs>` | `InventorySystem.Items.Firearms.Modules.ImpactEffectsModule.ServerSendImpactDecal` (0x060066F0, IL_0056) |
| `PreAuthenticated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPreAuthenticatedEventArgs>` | `CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest` (0x060007B0, IL_0A62); `CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest` (0x060007B0, IL_12EF) |
| `PreAuthenticating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerPreAuthenticatingEventArgs>` | `CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest` (0x060007B0, IL_09BE); `CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest` (0x060007B0, IL_116D) |
| `ProcessedJailbirdMessage` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerProcessedJailbirdMessageEventArgs>` | `InventorySystem.Items.Jailbird.JailbirdItem.ServerProcessCmd` (0x0600632F, IL_026B) |
| `ProcessedScp1509Message` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerProcessedScp1509MessageEventArgs>` | `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessCmd` (0x06005F39, IL_013C) |
| `ProcessingJailbirdMessage` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerProcessingJailbirdMessageEventArgs>` | `InventorySystem.Items.Jailbird.JailbirdItem.ServerProcessCmd` (0x0600632F, IL_0057) |
| `ProcessingScp1509Message` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerProcessingScp1509MessageEventArgs>` | `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessCmd` (0x06005F39, IL_004A) |
| `RaPlayerListAddedPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRaPlayerListAddedPlayerEventArgs>` | `RemoteAdmin.Communication.RaPlayerList.ReceiveData` (0x060011B0, IL_0235) |
| `RaPlayerListAddingPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRaPlayerListAddingPlayerEventArgs>` | `RemoteAdmin.Communication.RaPlayerList.ReceiveData` (0x060011B0, IL_01AF) |
| `ReceivedAchievement` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReceivedAchievementEventArgs>` | `Achievements.AchievementHandlerBase.ServerAchieve` (0x06005743, IL_004D) |
| `ReceivedLoadout` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReceivedLoadoutEventArgs>` | `InventorySystem.InventoryItemProvider.ServerGrantLoadout` (0x060058B9, IL_0130) |
| `ReceivingLoadout` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReceivingLoadoutEventArgs>` | `InventorySystem.InventoryItemProvider.ServerGrantLoadout` (0x060058B9, IL_003F) |
| `ReceivingVoiceMessage` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReceivingVoiceMessageEventArgs>` | `VoiceChat.Networking.VoiceTransceiver.ServerReceiveMessage` (0x06001508, IL_0100) |
| `ReloadedWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReloadedWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AnimatorReloaderModuleBase.StopReloadingAndUnloading` (0x06006472, IL_005F) |
| `ReloadingWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReloadingWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AnimatorReloaderModuleBase.ServerProcessCmd` (0x06006474, IL_0079) |
| `ReportedCheater` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReportedCheaterEventArgs>` | `CheaterReport.UserCode_CmdReport__UInt32__String__Byte[]__Boolean` (0x0600034D, IL_04DE) |
| `ReportedPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReportedPlayerEventArgs>` | `CheaterReport.UserCode_CmdReport__UInt32__String__Byte[]__Boolean` (0x0600034D, IL_034A) |
| `ReportingCheater` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReportingCheaterEventArgs>` | `CheaterReport.UserCode_CmdReport__UInt32__String__Byte[]__Boolean` (0x0600034D, IL_03CA) |
| `ReportingPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerReportingPlayerEventArgs>` | `CheaterReport.UserCode_CmdReport__UInt32__String__Byte[]__Boolean` (0x0600034D, IL_0215) |
| `RequestedCustomRaInfo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestedCustomRaInfoEventArgs>` | `RemoteAdmin.Communication.RaPlayer.HandleNoPlayers` (0x060011A8, IL_0030) |
| `RequestedRaPlayerInfo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestedRaPlayerInfoEventArgs>` | `RemoteAdmin.Communication.RaPlayer.HandleSinglePlayer` (0x060011AA, IL_0573) |
| `RequestedRaPlayerList` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestedRaPlayerListEventArgs>` | `RemoteAdmin.Communication.RaPlayerList.ReceiveData` (0x060011B0, IL_027A) |
| `RequestedRaPlayersInfo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestedRaPlayersInfoEventArgs>` | `RemoteAdmin.Communication.RaPlayer.HandleMultiplePlayers` (0x060011A9, IL_01D2) |
| `RequestingRaPlayerInfo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestingRaPlayerInfoEventArgs>` | `RemoteAdmin.Communication.RaPlayer.HandleSinglePlayer` (0x060011AA, IL_002C) |
| `RequestingRaPlayerList` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestingRaPlayerListEventArgs>` | `RemoteAdmin.Communication.RaPlayerList.ReceiveData` (0x060011B0, IL_00A7) |
| `RequestingRaPlayersInfo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRequestingRaPlayersInfoEventArgs>` | `RemoteAdmin.Communication.RaPlayer.HandleMultiplePlayers` (0x060011A9, IL_001D) |
| `RoomChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerRoomChangedEventArgs>` | `MapGeneration.CurrentRoomPlayerCache.ValidateCache` (0x06004235, IL_00AA) |
| `Scp1509Resurrected` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerScp1509ResurrectedEventArgs>` | `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessKill` (0x06005F2F, IL_0102) |
| `Scp1509Resurrecting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerScp1509ResurrectingEventArgs>` | `InventorySystem.Items.Scp1509.Scp1509Item.ServerProcessKill` (0x06005F2F, IL_007A) |
| `SearchToyAborted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchToyAbortedEventArgs>` | `AdminToys.InvisibleInteractableToy.ServerHandleAbort` (0x0600565C, IL_0019) |
| `SearchedAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchedAmmoEventArgs>` | — |
| `SearchedArmor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchedArmorEventArgs>` | — |
| `SearchedPickup` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchedPickupEventArgs>` | `InventorySystem.Searching.AmmoSearchCompletor.Complete` (0x060058C6, IL_0011); `InventorySystem.Searching.ArmorSearchCompletor.Complete` (0x060058CB, IL_0011); `InventorySystem.Searching.PickupSearchCompletor.Complete` (0x060058DB, IL_0011); `InventorySystem.Searching.Scp244SearchCompletor.Complete` (0x060058DE, IL_0021); `InventorySystem.Searching.Scp330SearchCompletor.Complete` (0x060058E2, IL_0021) |
| `SearchedToy` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchedToyEventArgs>` | `AdminToys.InvisibleInteractableToy+InteractableToySearchCompletor.Complete` (0x0600566F, IL_002D) |
| `SearchingAmmo` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchingAmmoEventArgs>` | `InventorySystem.Searching.AmmoSearchCompletor.ValidateStart` (0x060058C4, IL_0021) |
| `SearchingArmor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchingArmorEventArgs>` | `InventorySystem.Searching.ArmorSearchCompletor.ValidateStart` (0x060058CA, IL_0049) |
| `SearchingPickup` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchingPickupEventArgs>` | `InventorySystem.Searching.PickupSearchCompletor.ValidateStart` (0x060058D9, IL_0012) |
| `SearchingToy` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSearchingToyEventArgs>` | `AdminToys.InvisibleInteractableToy+InteractableToySearchCompletor.ValidateStart` (0x0600566D, IL_0012) |
| `SendingAttachmentsPrefs` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSendingAttachmentsPrefsEventArgs>` | `InventorySystem.Items.Firearms.Attachments.AttachmentsServerHandler.ServerReceivePreference` (0x06006BEC, IL_0036) |
| `SendingHitmarker` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSendingHitmarkerEventArgs>` | `Hitmarker.SendHitmarkerDirectly` (0x06000391, IL_0038) |
| `SendingVoiceMessage` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSendingVoiceMessageEventArgs>` | `VoiceChat.Networking.VoiceTransceiver.ServerReceiveMessage` (0x06001508, IL_0077) |
| `SentAttachmentsPrefs` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSentAttachmentsPrefsEventArgs>` | `InventorySystem.Items.Firearms.Attachments.AttachmentsServerHandler.ServerReceivePreference` (0x06006BEC, IL_0066) |
| `SentHitmarker` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSentHitmarkerEventArgs>` | `Hitmarker.SendHitmarkerDirectly` (0x06000391, IL_0095) |
| `ShootingWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerShootingWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AutomaticActionModule.UpdateServer` (0x0600650E, IL_00BD); `InventorySystem.Items.Firearms.Modules.DisruptorActionModule.ServerProcessStartCmd` (0x0600658E, IL_0042); `InventorySystem.Items.Firearms.Modules.DoubleActionModule.FireLive` (0x06006604, IL_0045); `InventorySystem.Items.Firearms.Modules.PumpActionModule.UpdateServer` (0x060067BA, IL_004A) |
| `ShotWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerShotWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AutomaticActionModule.UpdateServer` (0x0600650E, IL_00FE); `InventorySystem.Items.Firearms.Modules.DisruptorActionModule.ServerProcessStartCmd` (0x0600658E, IL_00BE); `InventorySystem.Items.Firearms.Modules.DoubleActionModule.FireLive` (0x06006604, IL_00CE); `InventorySystem.Items.Firearms.Modules.PumpActionModule.UpdateServer` (0x060067BA, IL_0086) |
| `Spawned` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpawnedEventArgs>` | `PlayerRoles.FirstPersonControl.Spawnpoints.RoleSpawnpointManager.SetPosition` (0x060033CE, IL_0094); `PlayerRoles.FirstPersonControl.Spawnpoints.RoleSpawnpointManager.SetPosition` (0x060033CE, IL_00CE) |
| `SpawnedRagdoll` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpawnedRagdollEventArgs>` | `PlayerRoles.Ragdolls.RagdollManager.ServerSpawnRagdoll` (0x06001F05, IL_00AB) |
| `Spawning` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpawningEventArgs>` | `PlayerRoles.FirstPersonControl.Spawnpoints.RoleSpawnpointManager.SetPosition` (0x060033CE, IL_0060) |
| `SpawningRagdoll` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpawningRagdollEventArgs>` | `PlayerRoles.Ragdolls.RagdollManager.ServerSpawnRagdoll` (0x06001F05, IL_0036) |
| `SpinnedRevolver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpinnedRevolverEventArgs>` | `InventorySystem.Items.Firearms.Modules.RevolverRouletteModule.EndSpin` (0x0600680E, IL_001D) |
| `SpinningRevolver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerSpinningRevolverEventArgs>` | `InventorySystem.Items.Firearms.Modules.RevolverRouletteModule.ServerTrySpin` (0x0600680C, IL_002F) |
| `StayingInHazard` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayersStayingInHazardEventArgs>` | `Hazards.EnvironmentalHazard.UpdateTargets` (0x060045B0, IL_00B7) |
| `ThrewItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerThrewItemEventArgs>` | `InventorySystem.Inventory.ServerDropItem` (0x0600585E, IL_0253) |
| `ThrewProjectile` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerThrewProjectileEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.ThrowableItem.ServerProcessThrowConfirmation` (0x06006F2A, IL_014B) |
| `ThrowingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerThrowingItemEventArgs>` | `InventorySystem.Inventory.ServerDropItem` (0x0600585E, IL_00A6) |
| `ThrowingProjectile` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerThrowingProjectileEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.ThrowableItem.ServerProcessThrowConfirmation` (0x06006F2A, IL_0096) |
| `ToggledDisruptorFiringMode` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerToggledDisruptorFiringModeEventArgs>` | `InventorySystem.Items.Firearms.Modules.DisruptorModeSelector.ServerProcessCmd` (0x060065DB, IL_0066) |
| `ToggledFlashlight` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerToggledFlashlightEventArgs>` | `InventorySystem.Items.ToggleableLights.FlashlightNetworkHandler.ServerProcessMessage` (0x06005E9E, IL_0097) |
| `ToggledNoclip` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerToggledNoclipEventArgs>` | `PlayerRoles.FirstPersonControl.NetworkMessages.FpcNoclipToggleMessage.ProcessMessage` (0x06003489, IL_008C) |
| `ToggledRadio` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerToggledRadioEventArgs>` | `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_006C); `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_00AE) |
| `ToggledWeaponFlashlight` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerToggledWeaponFlashlightEventArgs>` | `InventorySystem.Items.Firearms.Attachments.FlashlightAttachment.ServerProcessCmd` (0x06006C10, IL_0092) |
| `TogglingFlashlight` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTogglingFlashlightEventArgs>` | `InventorySystem.Items.ToggleableLights.FlashlightNetworkHandler.ServerProcessMessage` (0x06005E9E, IL_0061) |
| `TogglingNoclip` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTogglingNoclipEventArgs>` | `PlayerRoles.FirstPersonControl.NetworkMessages.FpcNoclipToggleMessage.ProcessMessage` (0x06003489, IL_0040) |
| `TogglingRadio` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTogglingRadioEventArgs>` | `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_004B); `InventorySystem.Items.Radio.RadioItem.ServerProcessCmd` (0x06005FAF, IL_008D) |
| `TogglingWeaponFlashlight` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTogglingWeaponFlashlightEventArgs>` | `InventorySystem.Items.Firearms.Attachments.FlashlightAttachment.ServerProcessCmd` (0x06006C10, IL_004E) |
| `TriggeredTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTriggeredTeslaEventArgs>` | `TeslaGateController.FixedUpdate` (0x06000746, IL_010B) |
| `TriggeringTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerTriggeringTeslaEventArgs>` | `TeslaGateController.FixedUpdate` (0x06000746, IL_00CF) |
| `Uncuffed` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUncuffedEventArgs>` | `InventorySystem.Disarming.DisarmingHandlers.ServerProcessDisarmMessage` (0x0600597F, IL_010F) |
| `Uncuffing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUncuffingEventArgs>` | `InventorySystem.Disarming.DisarmingHandlers.ServerProcessDisarmMessage` (0x0600597F, IL_00DE) |
| `UnloadedWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnloadedWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AnimatorReloaderModuleBase.StopReloadingAndUnloading` (0x06006472, IL_0082) |
| `UnloadingWeapon` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnloadingWeaponEventArgs>` | `InventorySystem.Items.Firearms.Modules.AnimatorReloaderModuleBase.ServerProcessCmd` (0x06006474, IL_00A8) |
| `UnlockedGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnlockedGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_01EF) |
| `UnlockedWarheadButton` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnlockedWarheadButtonEventArgs>` | `AlphaWarheadActivationPanel.ServerInteractKeycard` (0x060000D8, IL_0059) |
| `UnlockingGenerator` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnlockingGeneratorEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerInteract` (0x0600442A, IL_0164) |
| `UnlockingWarheadButton` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnlockingWarheadButtonEventArgs>` | `AlphaWarheadActivationPanel.ServerInteractKeycard` (0x060000D8, IL_0025) |
| `Unmuted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnmutedEventArgs>` | `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.IntercomUnmuteCommand.Execute` (0x06005355, IL_00B7); `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.UnmuteCommand.Execute` (0x06005361, IL_00B7) |
| `Unmuting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUnmutingEventArgs>` | `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.IntercomUnmuteCommand.Execute` (0x06005355, IL_0090); `CommandSystem.Commands.RemoteAdmin.MutingAndIntercom.UnmuteCommand.Execute` (0x06005361, IL_0090) |
| `UpdatedEffect` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEffectUpdatedEventArgs>` | `CustomPlayerEffects.StatusEffectBase.ServerChangeDuration` (0x06004A90, IL_0077); `CustomPlayerEffects.StatusEffectBase.ForceIntensity` (0x06004A91, IL_0096) |
| `UpdatingEffect` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerEffectUpdatingEventArgs>` | `CustomPlayerEffects.StatusEffectBase.ServerChangeDuration` (0x06004A90, IL_0041); `CustomPlayerEffects.StatusEffectBase.ForceIntensity` (0x06004A91, IL_003A) |
| `UsedIntercom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsedIntercomEventArgs>` | `PlayerRoles.Voice.Intercom.Update` (0x06001C6E, IL_00EB) |
| `UsedItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsedItemEventArgs>` | `InventorySystem.Items.Usables.UsableItemsController.Update` (0x06005C08, IL_0183) |
| `UsedRadio` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsedRadioEventArgs>` | `InventorySystem.Items.Radio.RadioItem.Update` (0x06005FB1, IL_00EF) |
| `UsingIntercom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsingIntercomEventArgs>` | `PlayerRoles.Voice.Intercom.CheckPlayer` (0x06001C74, IL_0053) |
| `UsingItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsingItemEventArgs>` | `InventorySystem.Items.Usables.UsableItemsController.ServerReceivedStatus` (0x06005C09, IL_00B4); `InventorySystem.Items.Usables.Scp330.Scp330NetworkHandler.ServerSelectCandy` (0x06005D05, IL_001E) |
| `UsingRadio` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerUsingRadioEventArgs>` | `InventorySystem.Items.Radio.RadioItem.Update` (0x06005FB1, IL_0077) |
| `ValidatedVisibility` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerValidatedVisibilityEventArgs>` | `PlayerRoles.FirstPersonControl.NetworkMessages.FpcServerPositionDistributor.WriteAll` (0x06003475, IL_0098) |
| `ZoneChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.PlayerEvents.PlayerZoneChangedEventArgs>` | `MapGeneration.CurrentRoomPlayerCache.ValidateCache` (0x06004235, IL_0107) |

### Scp0492Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `ConsumedCorpse` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp0492Events.Scp0492ConsumedCorpseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConsumeAbility.ServerComplete` (0x06003152, IL_0094) |
| `ConsumingCorpse` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp0492Events.Scp0492ConsumingCorpseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConsumeAbility.ServerComplete` (0x06003152, IL_0018) |
| `StareTimeUpdated` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp0492Events.Scp0492StareTimeUpdatedEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Zombies.ZombieBloodlustAbility.RefreshChaseState` (0x0600313B, IL_0058) |
| `StartedConsumingCorpse` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp0492Events.Scp0492StartedConsumingCorpseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConsumeAbility.ServerProcessCmd` (0x0600314D, IL_002A) |
| `StartingConsumingCorpse` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp0492Events.Scp0492StartingConsumingCorpseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConsumeAbility.ServerValidateBegin` (0x0600314E, IL_00B0) |

### Scp049Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Attacked` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049AttackedEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049AttackAbility.ServerProcessCmd` (0x060030BB, IL_0171) |
| `Attacking` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049AttackingEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049AttackAbility.ServerProcessCmd` (0x060030BB, IL_009E) |
| `ResurrectedBody` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049ResurrectedBodyEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049ResurrectAbility.ServerComplete` (0x060030E2, IL_0111) |
| `ResurrectingBody` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049ResurrectingBodyEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049ResurrectAbility.ServerComplete` (0x060030E2, IL_002A) |
| `SenseKilledTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049SenseKilledTargetEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049SenseAbility.ServerProcessKilledPlayer` (0x06003113, IL_0064) |
| `SenseLostTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049SenseLostTargetEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049SenseAbility.ServerLoseTarget` (0x06003112, IL_003E) |
| `StartingResurrection` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049StartingResurrectionEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049ResurrectAbility.ServerValidateBegin` (0x060030E7, IL_002F) |
| `UsedDoctorsCall` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049UsedDoctorsCallEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049CallAbility.ServerProcessCmd` (0x060030CA, IL_005C) |
| `UsedSense` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049UsedSenseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049SenseAbility.ServerProcessCmd` (0x0600311D, IL_0131) |
| `UsingDoctorsCall` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049UsingDoctorsCallEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049CallAbility.ServerProcessCmd` (0x060030CA, IL_0022) |
| `UsingSense` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp049Events.Scp049UsingSenseEventArgs>` | `PlayerRoles.PlayableScps.Scp049.Scp049SenseAbility.ServerProcessCmd` (0x0600311D, IL_00DF) |

### Scp079Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `AuxChanged` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079AuxChangedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079AuxManager.set_CurrentAux` (0x06002BFF, IL_0074) |
| `AuxChanging` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079AuxChangingEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079AuxManager.set_CurrentAux` (0x06002BFF, IL_0033) |
| `BlackedOutRoom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079BlackedOutRoomEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079BlackoutRoomAbility.ServerProcessCmd` (0x06002C22, IL_00BE) |
| `BlackedOutZone` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079BlackedOutZoneEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079BlackoutZoneAbility.ServerProcessCmd` (0x06002C38, IL_00D9) |
| `BlackingOutRoom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079BlackingOutRoomEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079BlackoutRoomAbility.ServerProcessCmd` (0x06002C22, IL_0037) |
| `BlackingOutZone` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079BlackingOutZoneEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079BlackoutZoneAbility.ServerProcessCmd` (0x06002C38, IL_002F) |
| `CancelledRoomLockdown` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079CancelledRoomLockdownEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LockdownRoomAbility.ServerCancelLockdown` (0x06002CF7, IL_0095) |
| `CancellingRoomLockdown` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079CancellingRoomLockdownEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LockdownRoomAbility.ServerCancelLockdown` (0x06002CF7, IL_0012) |
| `ChangedCamera` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ChangedCameraEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Cameras.Scp079CurrentCameraSync.ServerProcessCmd` (0x06003050, IL_019C) |
| `ChangingCamera` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ChangingCameraEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Cameras.Scp079CurrentCameraSync.ServerProcessCmd` (0x06003050, IL_0129) |
| `GainedExperience` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079GainedExperienceEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Rewards.Scp079RewardManager.GrantExp` (0x06002E07, IL_0061) |
| `GainingExperience` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079GainingExperienceEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Rewards.Scp079RewardManager.GrantExp` (0x06002E07, IL_0017) |
| `LeveledUp` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LeveledUpEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079TierManager.set_AccessTierIndex` (0x06002DD4, IL_0080) |
| `LevelingUp` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LevelingUpEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079TierManager.set_AccessTierIndex` (0x06002DD4, IL_004D) |
| `LockedDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LockedDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079DoorLockChanger.ServerProcessCmd` (0x06002C6B, IL_0106) |
| `LockedDownRoom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LockedDownRoomEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LockdownRoomAbility.ServerProcessCmd` (0x06002CFD, IL_009D) |
| `LockingDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LockingDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079DoorLockChanger.ServerProcessCmd` (0x06002C6B, IL_0060) |
| `LockingDownRoom` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LockingDownRoomEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LockdownRoomAbility.ServerProcessCmd` (0x06002CFD, IL_0045) |
| `LostSignalChanged` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LostSignalChangedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LostSignalHandler.HandleShatter` (0x06002D11, IL_00A1) |
| `LostSignalChanging` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079LostSignalChangingEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079LostSignalHandler.HandleShatter` (0x06002D11, IL_0077) |
| `MapToggled` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079MapToggledEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Map.Scp079MapToggler.ServerProcessCmd` (0x06002EFE, IL_007A) |
| `Pinged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079PingedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Pinging.Scp079PingAbility.ServerProcessCmd` (0x06002E3D, IL_0114) |
| `Pinging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079PingingEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Pinging.Scp079PingAbility.ServerProcessCmd` (0x06002E3D, IL_0084) |
| `Recontained` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079RecontainedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079Recontainer.TryKill079` (0x06002D22, IL_00E7) |
| `Recontaining` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079RecontainingEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079Recontainer.TryKill079` (0x06002D22, IL_0074) |
| `ScanCountdownRestarted` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanCountdownRestartedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerSequence.UpdateSequence` (0x06002D69, IL_0088) |
| `ScanFailed` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanFailedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerSequence.UpdateSequence` (0x06002D69, IL_0294) |
| `ScanStarted` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanStartedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerSequence.UpdateSequence` (0x06002D69, IL_0266) |
| `ScanSuccessful` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanSuccessfulEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerSequence.UpdateSequence` (0x06002D69, IL_02F3) |
| `ScanTeamSelected` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanTeamSelectedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerTeamFilterSelector.ServerProcessCmd` (0x06002D76, IL_0051) |
| `ScanZoneSelected` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079ScanZoneSelectedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079ScannerZoneSelector.ServerProcessCmd` (0x06002D9B, IL_0050) |
| `SpeakerChanged` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079SpeakerChangedEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079SpeakerAbility.RefreshNearestSpeaker` (0x06002DB1, IL_0042) |
| `UnlockedDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079UnlockedDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079DoorLockChanger.ServerUnlock` (0x06002C68, IL_0090) |
| `UnlockingDoor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079UnlockingDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079DoorLockChanger.ServerUnlock` (0x06002C68, IL_002A) |
| `UsedTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079UsedTeslaEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079TeslaAbility.ServerProcessCmd` (0x06002DC7, IL_00C9) |
| `UsingTesla` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp079Events.Scp079UsingTeslaEventArgs>` | `PlayerRoles.PlayableScps.Scp079.Scp079TeslaAbility.ServerProcessCmd` (0x06002DC7, IL_0053) |

### Scp096Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `AddedTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AddedTargetEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TargetsTracker.AddTarget` (0x06002BA9, IL_00AB) |
| `AddingTarget` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AddingTargetEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TargetsTracker.AddTarget` (0x06002BA9, IL_0027) |
| `AttackedDoor` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackedDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.CheckDoorHit` (0x06002B1F, IL_00AF) |
| `AttackedPlayer` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackedPlayerEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.AttackHitboxIdentity` (0x06002B1D, IL_00A9) |
| `AttackedWindow` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackingWindowEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.AttackWindow` (0x06002B1C, IL_005B) |
| `AttackingDoor` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackingDoorEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.CheckDoorHit` (0x06002B1F, IL_004E) |
| `AttackingPlayer` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackingPlayerEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.AttackHitboxIdentity` (0x06002B1D, IL_0055) |
| `AttackingWindow` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096AttackingWindowEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096HitHandler.AttackWindow` (0x06002B1C, IL_001D) |
| `ChangedState` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096ChangedStateEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096StateController.SetRageState` (0x06002B99, IL_0037) |
| `ChangingState` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096ChangingStateEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096StateController.SetRageState` (0x06002B99, IL_000E) |
| `Charged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096ChargedEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096ChargeAbility.ServerProcessCmd` (0x06002AE1, IL_006B) |
| `Charging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096ChargingEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096ChargeAbility.ServerProcessCmd` (0x06002AE1, IL_001C) |
| `Enraged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096EnragedEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096RageManager.ServerEnrage` (0x06002B74, IL_0084) |
| `Enraging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096EnragingEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096RageManager.ServerEnrage` (0x06002B74, IL_0016) |
| `PriedGate` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096PriedGateEventArgs>` | `Interactables.Interobjects.PryableDoor.TryPryGate` (0x060039E2, IL_00E1) |
| `PryingGate` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096PryingGateEventArgs>` | `Interactables.Interobjects.PryableDoor.TryPryGate` (0x060039E2, IL_0068) |
| `StartCrying` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096StartCryingEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TryNotToCryAbility.set_IsActive` (0x06002BC4, IL_0090) |
| `StartedCrying` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096StartedCryingEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TryNotToCryAbility.set_IsActive` (0x06002BC4, IL_00C4) |
| `TriedNotToCry` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096TriedNotToCryEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TryNotToCryAbility.set_IsActive` (0x06002BC4, IL_0076) |
| `TryingNotToCry` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp096Events.Scp096TryingNotToCryEventArgs>` | `PlayerRoles.PlayableScps.Scp096.Scp096TryNotToCryAbility.set_IsActive` (0x06002BC4, IL_0036) |

### Scp106Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Attacked` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106AttackedEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_00DD); `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_0198); `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_0226) |
| `Attacking` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106AttackingEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_0046) |
| `ChangedStalkMode` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangedStalkModeEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106StalkAbility.ServerSetStalk` (0x06002A75, IL_0037) |
| `ChangedSubmersionStatus` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangedSubmersionStatusEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106SinkholeController.ServerSetSubmerged` (0x06002A5A, IL_0095) |
| `ChangedVigor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangedVigorEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106VigorAbilityBase.set_VigorAmount` (0x06002A92, IL_0064) |
| `ChangingStalkMode` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangingStalkModeEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106StalkAbility.ServerSetStalk` (0x06002A75, IL_0017) |
| `ChangingSubmersionStatus` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangingSubmersionStatusEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106SinkholeController.ServerSetSubmerged` (0x06002A5A, IL_002A) |
| `ChangingVigor` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106ChangingVigorEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106VigorAbilityBase.set_VigorAmount` (0x06002A92, IL_002B) |
| `TeleportedPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106TeleportedPlayerEvent>` | `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_01EA) |
| `TeleportingPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106TeleportingPlayerEvent>` | `PlayerRoles.PlayableScps.Scp106.Scp106Attack.ServerShoot` (0x0600298D, IL_0179) |
| `UsedHunterAtlas` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106UsedHunterAtlasEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106HuntersAtlasAbility.UpdateServerside` (0x060029C0, IL_008E) |
| `UsingHunterAtlas` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp106Events.Scp106UsingHunterAtlasEventArgs>` | `PlayerRoles.PlayableScps.Scp106.Scp106HuntersAtlasAbility.ServerProcessCmd` (0x060029CA, IL_00EE) |

### Scp127Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `GainExperience` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127GainExperienceEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127TierManagerModule.ServerIncreaseExp` (0x06006901, IL_0049) |
| `GainingExperience` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127GainingExperienceEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127TierManagerModule.ServerIncreaseExp` (0x06006901, IL_001E) |
| `LevelUp` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127LevelUpEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127TierManagerModule.ServerIncreaseExp` (0x06006901, IL_013B) |
| `LevellingUp` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127LevellingUpEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127TierManagerModule.ServerIncreaseExp` (0x06006901, IL_0076) |
| `Talked` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127TalkedEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127VoiceLineManagerModule.ServerSendVoiceLine` (0x0600692F, IL_00F4) |
| `Talking` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp127Events.Scp127TalkingEventArgs>` | `InventorySystem.Items.Firearms.Modules.Scp127.Scp127VoiceLineManagerModule.ServerSendVoiceLine` (0x0600692F, IL_004D) |

### Scp173Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `AddedObserver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173AddedObserverEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173ObserversTracker.UpdateObserver` (0x060028A3, IL_0074) |
| `AddingObserver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173AddingObserverEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173ObserversTracker.UpdateObserver` (0x060028A3, IL_004D) |
| `BreakneckSpeedChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173BreakneckSpeedChangedEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173BreakneckSpeedsAbility.set_IsActive` (0x0600284D, IL_008D) |
| `BreakneckSpeedChanging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173BreakneckSpeedChangingEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173BreakneckSpeedsAbility.set_IsActive` (0x0600284D, IL_0017) |
| `CreatedTantrum` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173CreatedTantrumEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173TantrumAbility.ServerProcessCmd` (0x060028D1, IL_00D8) |
| `CreatingTantrum` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173CreatingTantrumEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173TantrumAbility.ServerProcessCmd` (0x060028D1, IL_0025) |
| `PlayedSound` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173PlayedSoundEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173AudioPlayer.ServerSendSound` (0x06002831, IL_00A7) |
| `PlayingSound` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173PlayingSoundEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173AudioPlayer.ServerSendSound` (0x06002831, IL_0029) |
| `RemovedObserver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173RemovedObserverEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173ObserversTracker.UpdateObserver` (0x060028A3, IL_00B4) |
| `RemovingObserver` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173RemovingObserverEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173ObserversTracker.UpdateObserver` (0x060028A3, IL_008D) |
| `Snapped` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173SnappedEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173SnapAbility.ServerProcessCmd` (0x060028C8, IL_01E6) |
| `Snapping` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173SnappingEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173SnapAbility.ServerProcessCmd` (0x060028C8, IL_0065) |
| `Teleported` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173TeleportedEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173TeleportAbility.TryBlink` (0x060028E6, IL_00B1) |
| `Teleporting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp173Events.Scp173TeleportingEventArgs>` | `PlayerRoles.PlayableScps.Scp173.Scp173TeleportAbility.TryBlink` (0x060028E6, IL_004D) |

### Scp3114Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Dance` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StartedDanceEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Dance.ServerProcessCmd` (0x060026D6, IL_0092) |
| `Disguised` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114DisguisedEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Disguise.ServerComplete` (0x060026E6, IL_002B) |
| `Disguising` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114DisguisingEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Disguise.ServerValidateBegin` (0x060026E7, IL_001D) |
| `Revealed` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114RevealedEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Identity.Update` (0x06002748, IL_0061); `PlayerRoles.PlayableScps.Scp3114.Scp3114Reveal.ServerProcessCmd` (0x060027A6, IL_0039) |
| `Revealing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114RevealingEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Identity.Update` (0x06002748, IL_0036); `PlayerRoles.PlayableScps.Scp3114.Scp3114Reveal.ServerProcessCmd` (0x060027A6, IL_0014) |
| `StartDancing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StartingDanceEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Dance.ServerProcessCmd` (0x060026D6, IL_0045) |
| `StrangleAborted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StrangleAbortedEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Strangle.set_SyncTarget` (0x060027DB, IL_00B1) |
| `StrangleAborting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StrangleAbortingEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Strangle.set_SyncTarget` (0x060027DB, IL_005A) |
| `StrangleStarted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StrangleStartedEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Strangle.set_SyncTarget` (0x060027DB, IL_008F) |
| `StrangleStarting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp3114Events.Scp3114StrangleStartingEventArgs>` | `PlayerRoles.PlayableScps.Scp3114.Scp3114Strangle.set_SyncTarget` (0x060027DB, IL_0031) |

### Scp914Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Activated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ActivatedEventArgs>` | `Scp914.Scp914Controller.ServerInteract` (0x060057DD, IL_00C7) |
| `Activating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ActivatingEventArgs>` | `Scp914.Scp914Controller.ServerInteract` (0x060057DD, IL_0099) |
| `KnobChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914KnobChangedEventArgs>` | `Scp914.Scp914Controller.ServerInteract` (0x060057DD, IL_0083) |
| `KnobChanging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914KnobChangingEventArgs>` | `Scp914.Scp914Controller.ServerInteract` (0x060057DD, IL_004C) |
| `ProcessedInventoryItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessedInventoryItemEventArgs>` | `Scp914.Scp914Upgrader.ProcessPlayer` (0x060057F7, IL_01B7) |
| `ProcessedPickup` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessedPickupEventArgs>` | `Scp914.Scp914Upgrader.ProcessPickup` (0x060057F8, IL_00CB) |
| `ProcessedPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessedPlayerEventArgs>` | `Scp914.Scp914Upgrader.ProcessPlayer` (0x060057F7, IL_01F1) |
| `ProcessingInventoryItem` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessingInventoryItemEventArgs>` | `Scp914.Scp914Upgrader.ProcessPlayer` (0x060057F7, IL_013C) |
| `ProcessingPickup` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessingPickupEventArgs>` | `Scp914.Scp914Upgrader.ProcessPickup` (0x060057F8, IL_0058) |
| `ProcessingPlayer` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp914Events.Scp914ProcessingPlayerEventArgs>` | `Scp914.Scp914Upgrader.ProcessPlayer` (0x060057F7, IL_0047) |

### Scp939Events (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Attacked` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939AttackedEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939ClawAbility.DamagePlayer` (0x06002494, IL_0047); `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.ServerProcessCmd` (0x060024FD, IL_0242); `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.ServerProcessCmd` (0x060024FD, IL_0387) |
| `Attacking` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939AttackingEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939ClawAbility.DamagePlayer` (0x06002494, IL_000F); `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.ServerProcessCmd` (0x060024FD, IL_01EF); `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.ServerProcessCmd` (0x060024FD, IL_0332) |
| `CreatedAmnesticCloud` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939CreatedAmnesticCloudEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudAbility.OnStateEnabled` (0x06002414, IL_0050) |
| `CreatingAmnesticCloud` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939CreatingAmnesticCloudEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudAbility.OnStateEnabled` (0x06002414, IL_000C) |
| `Focused` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939FocusedEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939FocusAbility.set_TargetState` (0x060024BA, IL_0078) |
| `Lunged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939LungedEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.set_State` (0x060024EF, IL_009B) |
| `Lunging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939LungingEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939LungeAbility.set_State` (0x060024EF, IL_0018) |
| `MimickedEnvironment` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939MimickedEnvironmentEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Mimicry.EnvironmentalMimicry.ServerProcessCmd` (0x060025FB, IL_0087) |
| `MimickingEnvironment` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939MimickingEnvironmentEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Mimicry.EnvironmentalMimicry.ServerProcessCmd` (0x060025FB, IL_0041) |
| `RequestAmnesticCloud` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.Scp939Events.Scp939RequestAmnesticCloudEventArgs>` | `PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudAbility.ServerProcessCmd` (0x0600241F, IL_0063) |

### ScpEvents (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `HumeShieldBroken` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ScpEvents.ScpHumeShieldBrokenEventArgs>` | `PlayerRoles.PlayableScps.HumeShield.DynamicHumeShieldController.OnHsValueChanged` (0x060031A2, IL_004E) |

### ServerEvents (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `AchievedMilestone` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.AchievedMilestoneEventArgs>` | `Respawning.RespawnTokensManager.TryAchieveMilestone` (0x060015AD, IL_007B) |
| `AchievingMilestone` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.AchievingMilestoneEventArgs>` | `Respawning.RespawnTokensManager.TryAchieveMilestone` (0x060015AD, IL_004B) |
| `BanIssued` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanIssuedEventArgs>` | `BanHandler.IssueBan` (0x060004B5, IL_0145) |
| `BanIssuing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanIssuingEventArgs>` | `BanHandler.IssueBan` (0x060004B5, IL_00EC) |
| `BanRevoked` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanRevokedEventArgs>` | `BanHandler.RemoveBan` (0x060004BA, IL_00C4) |
| `BanRevoking` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanRevokingEventArgs>` | `BanHandler.RemoveBan` (0x060004BA, IL_0032) |
| `BanUpdated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanUpdatedEventArgs>` | `BanHandler.IssueBan` (0x060004B5, IL_01CE) |
| `BanUpdating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BanUpdatingEventArgs>` | `BanHandler.IssueBan` (0x060004B5, IL_0175) |
| `BlastDoorChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BlastDoorChangedEventArgs>` | `BlastDoor.SetDoorState` (0x060001B9, IL_004E) |
| `BlastDoorChanging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.BlastDoorChangingEventArgs>` | `BlastDoor.SetDoorState` (0x060001B9, IL_0008) |
| `CassieCancelledAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieCancelledAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.Cancel` (0x0600556D, IL_0033) |
| `CassieCancellingAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieCancellingAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.Cancel` (0x0600556D, IL_0019) |
| `CassieClearedQueue` + | `LabApi.Events.LabEvent` | `Cassie.CassieAnnouncementDispatcher.ClearAll` (0x0600556F, IL_005C) |
| `CassieFinishedAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieFinishedAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.UpdateCurrentAnnouncement` (0x06005574, IL_0031) |
| `CassiePlayedAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassiePlayedAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.PlayNewAnnouncement` (0x06005575, IL_0076) |
| `CassiePlayingAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassiePlayingAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.PlayNewAnnouncement` (0x06005575, IL_0008) |
| `CassieQueuedAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieQueuedAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.AddToQueue` (0x0600556C, IL_003F) |
| `CassieQueuedScpTermination` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieQueuedScpTerminationEventArgs>` | `Cassie.CassieScpTerminationAnnouncement.AnnounceScpTermination` (0x060055AD, IL_0116) |
| `CassieQueuingAnnouncement` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieQueuingAnnouncementEventArgs>` | `Cassie.CassieAnnouncementDispatcher.AddToQueue` (0x0600556C, IL_0017) |
| `CassieQueuingScpTermination` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CassieQueuingScpTerminationEventArgs>` | `Cassie.CassieScpTerminationAnnouncement.AnnounceScpTermination` (0x060055AD, IL_00DE) |
| `CheckpointDoorSequenceChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CheckpointDoorSequenceChangedEventArgs>` | `Interactables.Interobjects.CheckpointDoor.set_CurSequence` (0x060038A2, IL_0059) |
| `CheckpointDoorSequenceChanging` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CheckpointDoorSequenceChangingEventArgs>` | `Interactables.Interobjects.CheckpointDoor.set_CurSequence` (0x060038A2, IL_001C) |
| `CommandExecuted` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CommandExecutedEventArgs>` | `RemoteAdmin.CommandProcessor.ProcessQuery` (0x06001139, IL_00F3); `RemoteAdmin.CommandProcessor.ProcessQuery` (0x06001139, IL_0166); `RemoteAdmin.QueryProcessor.ProcessGameConsoleQuery` (0x06001152, IL_0154); `GameCore.Console.TypeCommand` (0x06004643, IL_0225); `GameCore.Console.TypeCommand` (0x06004643, IL_0289) |
| `CommandExecuting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.CommandExecutingEventArgs>` | `RemoteAdmin.CommandProcessor.ProcessQuery` (0x06001139, IL_00A1); `RemoteAdmin.QueryProcessor.ProcessGameConsoleQuery` (0x06001152, IL_0045); `GameCore.Console.TypeCommand` (0x06004643, IL_019A) |
| `DeadmanSequenceActivated` = | `LabApi.Events.LabEvent` | `DeadmanSwitch.InitiateProtocol` (0x06000161, IL_003B) |
| `DeadmanSequenceActivating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.DeadmanSequenceActivatingEventArgs>` | `DeadmanSwitch.InitiateProtocol` (0x06000161, IL_0006) |
| `DoorLockChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.DoorLockChangedEventArgs>` | `Interactables.Interobjects.DoorUtils.DoorVariant.Update` (0x06003A9D, IL_0037) |
| `DoorRepaired` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.DoorRepairedEventArgs>` | `Interactables.Interobjects.BreakableDoor.ServerRepair` (0x06003888, IL_0066) |
| `DoorRepairing` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.DoorRepairingEventArgs>` | `Interactables.Interobjects.BreakableDoor.ServerRepair` (0x06003888, IL_003B) |
| `ElevatorPickupAdded` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ElevatorPickupAddedEventArgs>` | `RelativePositioning.ElevatorWaypoint.Add` (0x06001788, IL_0027) |
| `ElevatorPickupRemoved` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ElevatorPickupRemovedEventArgs>` | `RelativePositioning.ElevatorWaypoint.Remove` (0x06001789, IL_0028) |
| `ElevatorPlayerAdded` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ElevatorPlayerAddedEventArgs>` | `RelativePositioning.ElevatorWaypoint.Add` (0x06001788, IL_0047) |
| `ElevatorPlayerRemoved` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ElevatorPlayerRemovedEventArgs>` | `RelativePositioning.ElevatorWaypoint.Remove` (0x06001789, IL_0048) |
| `ElevatorSequenceChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ElevatorSequenceChangedEventArgs>` | `Interactables.Interobjects.ElevatorChamber.StartSequence` (0x0600394F, IL_00B0); `Interactables.Interobjects.ElevatorChamber.Update` (0x06003953, IL_003A) |
| `ExplosionSpawned` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ExplosionSpawnedEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.ExplosionGrenade.Explode` (0x06006E9A, IL_01BF) |
| `ExplosionSpawning` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ExplosionSpawningEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.ExplosionGrenade.Explode` (0x06006E9A, IL_0013) |
| `GeneratorActivated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.GeneratorActivatedEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerUpdate` (0x0600442E, IL_0099) |
| `GeneratorActivating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.GeneratorActivatingEventArgs>` | `MapGeneration.Distributors.GeneratorBase.ServerUpdate` (0x0600442E, IL_0068) |
| `ItemSpawned` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ItemSpawnedEventArgs>` | `MapGeneration.Distributors.ItemDistributor.ServerRegisterPickup` (0x060043B9, IL_0065) |
| `ItemSpawning` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ItemSpawningEventArgs>` | `MapGeneration.Distributors.ItemDistributor.ServerRegisterPickup` (0x060043B9, IL_0011) |
| `LczDecontaminationAnnounced` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.LczDecontaminationAnnouncedEventArgs>` | `LightContainmentZoneDecontamination.DecontaminationController.UpdateCountdown` (0x06003E0E, IL_015B) |
| `LczDecontaminationStarted` = | `LabApi.Events.LabEvent` | `LightContainmentZoneDecontamination.DecontaminationController.FinishDecontamination` (0x06003E0C, IL_004E) |
| `LczDecontaminationStarting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.LczDecontaminationStartingEventArgs>` | `LightContainmentZoneDecontamination.DecontaminationController.FinishDecontamination` (0x06003E0C, IL_000D) |
| `MapGenerated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.MapGeneratedEventArgs>` | `MapGeneration.SeedSynchronizer.GenerateLevel` (0x06004287, IL_0038) |
| `MapGenerating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.MapGeneratingEventArgs>` | `MapGeneration.SeedSynchronizer.Awake` (0x06004285, IL_00C7) |
| `ModifiedFactionInfluence` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ModifiedFactionInfluenceEventArgs>` | `Respawning.FactionInfluenceManager.Set` (0x06001592, IL_0073) |
| `ModifyingFactionInfluence` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ModifyingFactionInfluenceEventArgs>` | `Respawning.FactionInfluenceManager.Set` (0x06001592, IL_0009) |
| `PickupCreated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.PickupCreatedEventArgs>` | — |
| `PickupDestroyed` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.PickupDestroyedEventArgs>` | — |
| `PluginsEnabled` = | `LabApi.Events.LabEvent` | — |
| `ProjectileExploded` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ProjectileExplodedEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.ExplosionGrenade.ServerFuseEnd` (0x06006E99, IL_003E); `InventorySystem.Items.ThrowableProjectiles.FlashbangGrenade.ServerFuseEnd` (0x06006EA7, IL_0119); `InventorySystem.Items.ThrowableProjectiles.Scp018Projectile.ServerFuseEnd` (0x06006ED9, IL_0043); `InventorySystem.Items.ThrowableProjectiles.Scp2176Projectile.ServerFuseEnd` (0x06006EE7, IL_0033) |
| `ProjectileExploding` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ProjectileExplodingEventArgs>` | `InventorySystem.Items.ThrowableProjectiles.TimeGrenade.ServerFuseEnd` (0x06006F6A, IL_001E) |
| `RoomColorChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoomColorChangedEventArgs>` | `RoomLightController.OverrideColorHook` (0x060008B0, IL_000C) |
| `RoomLightChanged` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoomLightChangedEventArgs>` | `RoomLightController.LightsEnabledHook` (0x060008AE, IL_000C) |
| `RoundEnded` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoundEndedEventArgs>` | `RoundSummary+<_ProcessServerSideCode>d__58.MoveNext` (0x06000697, IL_04C9) |
| `RoundEnding` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoundEndingEventArgs>` | `RoundSummary+<_ProcessServerSideCode>d__58.MoveNext` (0x06000697, IL_03D0) |
| `RoundEndingConditionsCheck` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoundEndingConditionsCheckEventArgs>` | `RoundSummary+<_ProcessServerSideCode>d__58.MoveNext` (0x06000697, IL_0355) |
| `RoundRestarted` = | `LabApi.Events.LabEvent` | `RoundRestarting.RoundRestart.ServerRestartRound` (0x0600156E, IL_0012) |
| `RoundStarted` = | `LabApi.Events.LabEvent` | `CharacterClassManager+<Init>d__27.MoveNext` (0x06000513, IL_0177) |
| `RoundStarting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.RoundStartingEventArgs>` | `CharacterClassManager.ForceRoundStart` (0x060004FF, IL_000F) |
| `SendingAdminChat` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.SendingAdminChatEventArgs>` | `RemoteAdmin.CommandProcessor.ProcessAdminChat` (0x06001138, IL_00EB) |
| `SentAdminChat` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.SentAdminChatEventArgs>` | `RemoteAdmin.CommandProcessor.ProcessAdminChat` (0x06001138, IL_01EE) |
| `Shutdown` = | `LabApi.Events.LabEvent` | `Shutdown.Quit` (0x06000C49, IL_001E) |
| `ThrownKeycardInteractedDoor` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ThrownKeycardInteractedDoorEventArgs>` | `InventorySystem.Items.Keycards.KeycardPickup.ProcessCollision` (0x060062B2, IL_00B7) |
| `ThrownKeycardInteractingDoor` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.ThrownKeycardInteractingDoorEventArgs>` | `InventorySystem.Items.Keycards.KeycardPickup.ProcessCollision` (0x060062B2, IL_007A) |
| `WaitingForPlayers` = | `LabApi.Events.LabEvent` | `CharacterClassManager.Start` (0x060004F9, IL_0078) |
| `WaveRespawned` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaveRespawnedEventArgs>` | `Respawning.Waves.WaveSpawner.SpawnWave` (0x06001677, IL_02E0) |
| `WaveRespawning` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaveRespawningEventArgs>` | `Respawning.Waves.WaveSpawner.SpawnWave` (0x06001677, IL_0101) |
| `WaveTeamSelected` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaveTeamSelectedEventArgs>` | `Respawning.WaveManager.InitiateRespawn` (0x060015C3, IL_0043) |
| `WaveTeamSelecting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaveTeamSelectingEventArgs>` | `Respawning.WaveManager.InitiateRespawn` (0x060015C3, IL_0017) |
| `WaypointToyPickupAdded` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaypointToyPickupAddedEventArgs>` | `RelativePositioning.AdminToyWaypoint.Add` (0x06001776, IL_0027) |
| `WaypointToyPickupRemoved` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaypointToyPickupRemovedEventArgs>` | `RelativePositioning.AdminToyWaypoint.Remove` (0x06001777, IL_0028) |
| `WaypointToyPlayerAdded` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaypointToyPlayerAddedEventArgs>` | `RelativePositioning.AdminToyWaypoint.Add` (0x06001776, IL_0047) |
| `WaypointToyPlayerRemoved` + | `LabApi.Events.LabEvent<LabApi.Events.Arguments.ServerEvents.WaypointToyPlayerRemovedEventArgs>` | `RelativePositioning.AdminToyWaypoint.Remove` (0x06001777, IL_0048) |

### WarheadEvents (15.0)

| Имя / изменение | Тип поля (metadata) | Прямые IL вызовы On* |
|---|---|---|
| `Detonated` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadDetonatedEventArgs>` | `AlphaWarheadController.Detonate` (0x0600010C, IL_0227) |
| `Detonating` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadDetonatingEventArgs>` | `AlphaWarheadController.Detonate` (0x0600010C, IL_002E) |
| `Started` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadStartedEventArgs>` | `AlphaWarheadController.StartDetonation` (0x06000109, IL_0125) |
| `Starting` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadStartingEventArgs>` | `AlphaWarheadController.StartDetonation` (0x06000109, IL_0051) |
| `Stopped` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadStoppedEventArgs>` | `AlphaWarheadController.CancelDetonation` (0x0600010B, IL_016F) |
| `Stopping` = | `LabApi.Events.LabEvent<LabApi.Events.Arguments.WarheadEvents.WarheadStoppingEventArgs>` | `AlphaWarheadController.CancelDetonation` (0x0600010B, IL_0042) |

### Точный выброс предмета (ABI22)

C#: из снимка инвентаря выбери нужный экземпляр и вызови
`item.TryDrop()` (или `item.Drop()`, если отказ должен стать исключением).
Rust: возьми пару `(serial, item)` из `inventory.items_with_serials(&game)?`
и вызови `inventory.drop_by_serial(&mut game, serial)?` в контексте owner-thread.
Например, обработчик может отобрать нужную копию аптечки по serial, не трогая
остальные копии того же типа. Используется обычный игровой выброс: предмет
переходит в мир, а не уничтожается; отсутствие у владельца или запрет на
выброс дают отказ. Serial может переиспользоваться, поэтому повторно получай
снимок перед поздним вызовом. Для уничтожения обычного предмета этот API
не подходит.

Для зарегистрированного кастомного предмета, который нужно **убрать без
выброса**, вызови `instance.destroy(&mut game)?` в Rust (эквивалент
`instance.Destroy()` в C#). Например, обработчик может убрать именно свой
выданный пробник после истечения срока: сохрани возвращённый при выдаче
`ItemInstance` и передай его в новый owner-thread callback. Операция проверяет
поколение и убирает экземпляр из инвентаря либо из мира, не порождая новый
pickup. После израсходования или выгрузки старый handle отклоняется. Для
обычных предметов этот способ не подходит: `drop_by_serial` оставляет
игровой pickup и не является заменой уничтожению.
