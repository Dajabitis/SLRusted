# Профиль памяти (static audit)

## 1. Текущее состояние

Статическая часть документа не измеряла аллокации, committed memory, heap snapshots, GC stats
или allocator stats. После одобрения владельцем 29.11.2026 выполнены in-process-бенчмарки и
offline-прогоны `sl-bot`: появились наблюдаемые значения RSS и resident delta, помеченные
`MEASURED (this audit)`. Реальные игровые клиенты, долгий soak, managed GC/alloc и allocator
stats по-прежнему `NOT_MEASURED`. Все выводы ниже, кроме явно помеченных измерений, являются
`SOURCE_ANALYSIS` по коду и отчётам `01..12`. Raw-данные — `raw/measurements-2026-11-29.md`.

## 2. Исторический задокументированный факт

**MEASURED (documented in `STATUS.md` / `docs/sl-bot-scenarios.md`, not reproduced in this audit).**

- `STATUS.md:41`: «Память выросла примерно со 171 до 210 МиB; причины роста и длительный soak не проверены.»
- `docs/sl-bot-scenarios.md:160-162`: в одном 5-минутном 5-bot run resident memory выросла примерно с 171 MiB в начале нагрузки до 210 MiB в конце нагрузки; player gauge восстановился за 241 ms. Тот же документ прямо говорит, что один прогон не доказывает утечку памяти (`docs/sl-bot-scenarios.md:155`) и что длительный soak не проводился (`docs/sl-bot-scenarios.md:167`, `STATUS.md:557`).

Причина роста **не верифицирована**. Долгий soak **не проводился**. Этот пункт нельзя трактовать как доказательство leak/regression.

## 2.1. RSS, наблюдённый в практической фазе (`MEASURED (this audit)`)

`sl-bot load` поднимает приватный offline-сервер; боты — протокольные клиенты, не Unity-игроки.
Значения взяты из `target/sl-bot-reports/load-2.json` и `load-10.json` (локальные артефакты под
`target/`, в git не коммитятся). Все дельты — `load_end - load_start`; `baseline` приведён для
контекста и включает startup/загрузку сцены.

| Профиль | RSS baseline | RSS load_start | RSS load_end | delta start→end | messages sent delta |
|---|---:|---:|---:|---:|---:|
| `smoke`, 2 clients / 6 s | 65679360 B | 173559808 B | 173854720 B | 294912 B (0,281 MiB) | +1881 |
| `stress`, 10 clients / 45 s, churn + restart | 57208832 B | 174366720 B | 181354496 B | 6987776 B (6,664 MiB) | +94245 |

`physics_bench` (отдельная сборка с `physics-profiler`) сообщил resident delta +95,7…+95,9 MiB
и peak RSS 138,6–139,0 MiB для hybrid против +21,6…+22,0 MiB и 66,4–67,7 MiB для legacy. Это
стоимость постройки Facility в микробенчмарке, а не рост сервера под игровой нагрузкой.

Одни эти значения не доказывают утечку: отчёты содержат снимки на момент окончания сценария,
а не долгий soak; RSS — метрика процесса ОС, а не использование allocator'а. Managed GC/alloc
и долгий soak остаются `NOT_MEASURED`.

## 3. Статическая карта аллокаций (ранжирование по вероятному давлению)

Легенда статуса: `SOURCE_ANALYSIS` — место подтверждено чтением кода/отчёта; `ESTIMATED` — количественная оценка выведена только из явных определений типов/структур, без измерения; `NOT_MEASURED` — частота/объём в реальном workload не измерены.

| Ранг | Hot spot | Ключевые `file:line` | Частота / статус | Почему это давление памяти |
|---:|---|---|---|---|
| 1 | `litenet` datagram copy в receive path | `crates/litenet/src/host.rs:627-636` (`Host::receive` делает `Packet(data.to_vec())`), отправка merged/queued datagrams: `271,273,338-360` | `per datagram`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Каждый входящий datagram копируется в owned `Vec<u8>` до дешифрования/разбора. На transmit path merged datagram тоже материализуется как `Vec<u8>`. Давление растёт линейно с PPS и размером пакетов. |
| 2 | `World::entity_states` payload clone per observed entity | `crates/sl-net/src/world.rs:56-61` (`components_mut` выделяет `Vec<&mut dyn Component>`), `226`, `312-347` (`entity_states`, `tick_cache`, `payload.clone()` на `342`) | `per send tick × ready connection × observed dirty/non-empty entity`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | На send tick объект сериализуется один раз, но при доставке каждому наблюдателю payload клонируется из `tick_cache`. Дополнительно `components_mut()` создаёт временный `Vec` на сериализацию. |
| 3 | Mirror writers / Batcher / message packing / SyncVar encode | `crates/mirror-proto/src/component.rs` (`NetworkWriter::new/into_bytes` в serialize path, см. отчёт `12` #3), `crates/mirror-proto/src/messages.rs:128-184,187-258` (`Message::encode/decode`, payload `.to_vec()`/`read_string()`), `crates/mirror-proto/src/batch.rs:12-56,58-80` (`Batcher::add_message/take_batch`, `unbatch`, `pack`), `crates/sl-game/src/objects.rs:39-60,106-143` (`set_sync_var`/SyncVar writes через `NetworkWriter::new()` + `into_bytes()`) | `per outgoing message`, `per batch`, `per incoming message`, `per SyncVar change`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Сериализация регулярно создаёт `NetworkWriter`/`Vec<u8>`, batcher собирает и отдаёт owned batches, decode создаёт owned payload/String для `RemoteCall`/`Spawn`/`EntityState`. `set_sync_var` добавляет мелкие аллокации на каждое изменение SyncVar. Это общий путь почти всего сетевого трафика. |
| 4 | `config_file_mtimes` + watched files allocs в главном цикле | `crates/slrusted/src/main.rs:624-637` (`config_file_mtimes` строит `Vec<(PathBuf, Option<SystemTime>)>` и вызывает `metadata/modified`), `2320`, `2480-2485`; цикл: `78-79`, `2320+` | `per frame` проверка mtime (`1 ms` active / `20 ms` idle по константам в `main.rs:78-79`, `SOURCE_ANALYSIS`), reload candidate только при изменении; объём `NOT_MEASURED` | Даже без reload код каждый тик цикла собирает новый `Vec`, клонирует `PathBuf` и делает FS metadata calls. Давление по памяти небольшое, но частота максимальная. |
| 5 | `ready_clients` / SSS / role/nickname strings и временные коллекции | `crates/sl-game/src/session.rs:578,580,582,3111,3555,4091,4308,4401,4675,4918,4951` (ready client/user lists, nicknames/display/custom info), `crates/sl-game/src/session/sss.rs:1423-1436,1440+` (`nicknames.get(...).cloned()`, `format!` строк SSS) | `per gameplay tick` для ready-client проходов; `per SSS action/query` для строк; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Есть постоянные per-player `HashMap<ConnectionId, String>` и временные `Vec<(ConnectionId, String)>`/строки в SSS/round paths. Обычно это не главный RSS-драйвер, но создаёт churn и удерживает строки на игрока. |
| 6 | Per-player `serde_json` в movement/inventory sync | `crates/sl-game/src/session/movement.rs:350-395` (`serde_json::json!` для `_syncStaminaModifier/_syncMovementMultiplier/_syncMovementLimiter/_syncSprintMultiplier`) | `per gameplay tick × eligible human/SCP-3114 player` при выполнении блока; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | На каждый тик для подходящих игроков создаются JSON values и вызывается `set_sync_var` путь. Это мелкие, но регулярные аллокации в hot gameplay path. |
| 7 | `firearm_contexts` rebuild в сессии | `crates/sl-game/src/session.rs:4800-4812` (строит `HashMap<ConnectionId, OwnerContext>`, затем передаёт lookup в `inv.update_with_contexts`) | `per gameplay tick`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Каждый тик собирается новая HashMap по игрокам, даже если контекст можно переиспользовать/избежать карты. Давление пропорционально числу игроков. |
| 8 | Server log formatting / console output / mpsc | `crates/slrusted/src/main.rs` использует `log(format!(...))` во многих путях; SLForge runtime также логирует через `crate::log(format!(...))` (`crates/slrusted/src/slforge.rs:414,442,459,464,466,487-491,495,521,551`) | `per event/log line`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Форматирование создаёт временные `String`, строки передаются через logging/output каналы. Обычно умеренное давление, но при шумных событиях/ошибках становится заметным churn. |
| 9 | SLForge C# event objects / Ids sort / 4096 buffers / ABI Vec copies | Rust side: `crates/slrusted/src/slforge.rs:351-375` (`service_drain` собирает ABI events в `abi::Writer`/`Vec<u8>`), `477` (`paths.sort()` при загрузке плагинов). C# side: `slforge/SLForge.InProcess/PluginManager.cs:21,94,112,133,152,170,171,210` (`Ids.Order(...).ToArray()`, `ToArray()` при remove), `slforge/SLForge.InProcess/EntryPoint.cs:116,210,213`; `slforge/SLForge.SDK/Services.cs:53,62,72,77,103,110,129-131,217` (`new byte[4096]`, `ToArray()`, `List/handlers.ToArray()`), `slforge/examples/Weather.Module/WeatherModule.cs:22-24` (`args.ToArray()`) | Plugin load/unload/list: `startup/admin command` (`SOURCE_ANALYSIS`); ABI calls/drain/events: `per plugin call/drain/event`, частота `NOT_MEASURED` | На границе Rust↔C#/ABI есть копирование payload в `Vec<u8>/byte[]`, временные буферы 4096 байт с ростом при необходимости, сортировки/ToArray для Ids и event handler snapshots. В steady state без активных плагинов давление низкое; при активном SLForge — растёт с числом вызовов/событий. |
| 10 | Physics transform/scratch buffers и overlap/query allocations | `crates/sl-physics/src/lib.rs:1465-1508,1760-1783` (`overlap_sphere`/`sphere_cast_all` возвращают `Vec`), `984-1052` (`set_group_progress` строит `moved: Vec<...>`), `800,829-...` transform updates; `crates/sl-game/src/hitboxes.rs:248-297` (`overlap_sphere/overlap_capsule` выделяют `Vec<u8>`, sort+dedup) | `per physics query / per target scan / per changed door group`; `SOURCE_ANALYSIS`, объём `NOT_MEASURED` | Запросы физики и hitbox часто аллоцируют результатные векторы/scratch. Это умеренное давление, но на combat/door/trigger сценариях может стать заметным churn. |

## 4. Таблица владения памятью

| Категория | Что хранится | Владение / lifetime | Примечание |
|---|---|---|---|
| Долгоживущие / shared | `Schema`, `Templates`, `RoundAssets`, collider/physics data, конфиги, метрики/registry, логгер outputs | В основном `Arc`, owned structs, кеши на процесс/раунд; `Metrics` обычно `Arc` | `Schema::load`/`RoundAssets::load` в `crates/slrusted/src/main.rs:2094,2169` — startup/round rebuild, не hot path. Точный размер `NOT_MEASURED`. |
| Per-connection / per-player | `nicknames`, `display_names`, `custom_infos`, role/state maps, inventory state, SSS/session state, observer sets | `HashMap<ConnectionId, ...>`, `HashSet<ConnectionId>`, строки/векторы внутри `Session`/`World` | Живёт пока игрок/соединение активно; очищение на disconnect критично для отсутствия роста. |
| Per-world/object | `World.objects`, `tick_cache`, observers, component state, physics bodies/colliders | Owned в `World`/`PhysicsWorld`; временные `Vec` при сериализации | `tick_cache` очищается при смене `now` (`world.rs:313-325`), но сам контейнер может удерживать capacity. |
| Per-tick scratch | `config_file_mtimes` Vec, `ready_clients` Vec, `join_order` HashMap, `firearm_contexts` HashMap, `logs: Vec<Log>`, временные writers/batches/payload copies | Создаётся и освобождается в рамках тика/вызова | Основной источник churn. Реальный alloc rate `NOT_MEASURED`. |
| SLForge runtime | Host/app contexts, plugin paths, ABI writers/buffers, C# arrays/lists/handler snapshots | Rust: `Box`/`Arc` в `Runtime`; C#: managed objects/arrays/`List` | На границе ABI есть копии байтов. Managed heap/GC поведение в этом аудите `NOT_MEASURED`. |

## 5. Что измерить дальше

Ниже — план измерений allocator'а, committed memory и managed heap. Эти конкретные метрики
не снимались; наблюдаемый RSS приведён в §2.1, но не подменяет allocator/GC-профиль.

| Метрика / инструмент | Что даст | Как интерпретировать | Результат |
|---|---|---|---|
| Rust allocator stats (`dhat`, `jemalloc` stats, `mimalloc` stats, Windows heap tooling) | Точки аллокаций, bytes/count, peak, call stacks | Сопоставить с hot spots #1-#8,#10; искать churn vs retained | `NOT_MEASURED` |
| RSS vs committed / private bytes (Windows Process Explorer / Performance Counters / ETW) | Внешняя память процесса и рост committed | Отличать allocator fragmentation/retention от реальной утечки | `NOT_MEASURED` |
| Long soak (30/60/120 min, idle + active + reconnect + round restart) | Тренд RSS/committed/alloc rate во времени | Если растёт без возврата после GC/idle/restart — подозрение на leak/retention | `NOT_MEASURED` |
| `GC.GetAllocatedBytesForCurrentThread()` вокруг SLForge call/drain | Managed allocation bytes на поток для C# ABI path | Подтвердит/опровергнет давление от `Services.cs` 4096 buffers, `ToArray()`, handler snapshots | `NOT_MEASURED` |
| .NET `EventPipe` / GC stats / allocation sampling | GC pauses, Gen0/1/2, allocated bytes, LOH, hot managed stacks | Нужен при активном SLForge; иначе C# выводы останутся предположениями | `NOT_MEASURED` |
| Heap snapshots / dumps (Rust+process, .NET dumps) | Retained objects/strings/buffers | Определить, что удерживается: кэши, карты игроков, буферы, plugin objects | `NOT_MEASURED` |
| Счётчики размеров hot buffers (`payload.len`, batch size, entity_states count, transmit queue bytes) | Реальный workload shape | Без этого нельзя переводить `SOURCE_ANALYSIS` в bytes/sec | `NOT_MEASURED` |

Плейсхолдеры для будущего заполнения:

- Workload: `NOT_MEASURED`
- Duration: `NOT_MEASURED`
- Players/bots: `NOT_MEASURED`
- RSS start/end/peak: `NOT_MEASURED`
- Committed/private bytes: `NOT_MEASURED`
- Rust alloc bytes/count: `NOT_MEASURED`
- .NET allocated bytes / GC stats: `NOT_MEASURED`
- Top retained stacks/types: `NOT_MEASURED`

## 6. Риски неверных выводов

- **Путать churn с leak.** Временные `Vec<String>/Vec<u8>/HashMap` на тик создают allocator activity, но не обязательно дают рост RSS после возврата памяти аллокатору.
- **Экстраполировать один 5-минутный прогон.** Исторические 171→210 MiB — `MEASURED` как документированный факт, но причина не установлена, soak нет, воспроизведение не делалось.
- **Считать `per frame`/`per tick` равным большому объёму.** Частота высокая, но размер может быть малым; без счётчиков байт это `NOT_MEASURED`.
- **Игнорировать allocator/OS поведение.** RSS может расти из-за fragmentation/retention в аллокаторе; committed/private bytes и heap snapshots нужны отдельно.
- **Смешивать Rust и C# память.** SLForge добавляет managed heap/GC; Rust allocator stats его не увидят, а .NET GC stats не объяснят Rust buffers.
- **Приписывать рост памяти SLForge без нагрузки плагинов.** Многие SLForge аллокации находятся в plugin/ABI paths; при выключенном или неактивном SLForge их вклад может быть нулевым.
- **Делать выводы без workload shape.** Число игроков, наблюдателей, entity updates, gunfire, SCP events, plugin calls и длительность сессии радикально меняют профиль.

## Источники

- Отчёты аудита: `01-entry-mainloop.md`, `02-session.md`, `03-roles-scp-items.md`, `04-network-mirror.md`, `05-litenet-transport.md`, `06-physics-colliders.md`, `07-slforge.md`, `08-infrastructure.md`, `09-spawnpoints-assets.md`, `10-round-lifecycle.md`, `11-determinism.md`, `12-allocations-copies.md`.
- Историческое наблюдение: `STATUS.md:41,557`, `docs/sl-bot-scenarios.md:155,160-162,167`.
- Кодовые точки проверены выборочно через `grep`/`Get-Content` в read-only режиме; строки приведены по состоянию рабочего дерева на момент аудита.
