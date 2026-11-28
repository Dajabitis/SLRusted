# SLRusted: финальный статический CPU-аудит

> **Обновление 2026-11-29.** ETW/WPR-сэмплинг, dotnet-trace/GC и профиль с реальными игровыми
> клиентами не снимались: проценты CPU, стековые частоты и throughput по-прежнему
> `NOT_MEASURED`. После одобрения владельцем выполнены in-process-бенчмарки и offline-прогоны
> `sl-bot`, поэтому часть кандидатов получила `MEASURED (this audit)` значения с указанием
> сценария. Raw-данные: `raw/measurements-2026-11-29.md` и `raw/*.txt`.
>
> Исходная статическая часть документа основана на чтении исходников и отчётов `01..12`; разделы
> с ETW/WPR, PerfView и dotnet-trace остаются `PLAN`, а не результатами.

## 1. Статус, масштаб и обозначения

Этот документ сводит статические отчёты:

- `01-entry-mainloop.md` — точка входа, главный цикл, фазы, потоки;
- `02-session.md` — `Session`, критический путь gameplay-тика, аллокации;
- `03-gameplay-systems.md` — игровые подсистемы и повторяющаяся работа;
- `04-network-mirror.md` — `sl-net` / `mirror-proto`, receive/send, репликация;
- `05-litenet-transport.md` — транспорт, очереди, копии, auth/crypto;
- `06-physics.md` — `sl-physics`, Rapier, query-path, profiling hooks;
- `07-slforge.md` — CLR, FFI, plugin dispatch, отсутствие таймаута;
- `08-infrastructure.md` — метрики, логи, конфиг, задокументированные данные;
- `09-threading-locks.md` — потоки, блокировки, каналы;
- `10-dependencies.md` — порядок систем, read/write set, барьеры;
- `11-exiled-labapi-semantics.md` — семантика реальных EXILED/LabAPI-плагинов;
- `12-allocations-copies.md` — аллокации и копии в hot path.

Обозначения:

| Метка | Значение |
|---|---|
| `SOURCE_ANALYSIS` | Факт прочитан напрямую в коде, указан `file:line`. |
| `ESTIMATED` | Частота, сложность или приоритет выведены из структуры кода; это не измерение. |
| `NOT_MEASURED` | Реальная стоимость в live-профиле неизвестна. Для изолированных кандидатов без прямого замера остаётся основным статусом. |
| `MEASURED (this audit)` | In-process/bot измерение 29.11.2026; всегда указан сценарий и ограничение, raw-данные в `raw/`. |
| `PLAN` | Описание будущей методики или инструментария. ETW/WPR, PerfView и dotnet-trace не запускались. |
| `MEASURED` | В отчётах `01..12` встречаются ссылки на уже задокументированные в репозитории числа. Они не смешиваются с новыми `MEASURED (this audit)` результатами. |

Ключевая оговорка: все `file:line` ниже относятся к `D:\SLRusted-new-main` на момент чтения. Номера строк нужно перепроверять при изменении HEAD.

---

## 2. Ранжированные кандидаты горячего пути

Ранг ниже — **рабочая гипотеза только по исходному коду**, не измеренный порядок. Перестановка любых строк возможна после первого же настоящего CPU-профиля.

| Ранг | Кандидат | `file:line` | Почему дорого по коду | Частота вызова | Стоимость |
|---:|---|---|---|---|---|
| 1 | `Session::update_with_doors` | `crates/sl-game/src/session.rs:4708-4900`; вызов `crates/slrusted/src/main.rs:3578-3645` | Один последовательный конвейер, в котором собраны facility, effects, decontamination, warhead, medicines, SCP-подсистемы, `firearm_contexts`, `process_firearms`, `sync_door_physics`, `update_movement`, `update_hitbox_motion`, `distribute_positions`, waves и CASSIE. Часть работы имеет вложенные проходы по всем игрокам и временные `Vec`/`HashMap`. | `SOURCE_ANALYSIS`: один раз на gameplay-тик внутри `pass == 0`; `ESTIMATED`: внутренняя работа растёт с числом игроков и объектов. | `PARTIAL`: `MEASURED (this audit)` probe `game_tick` (`session_bench`, in-process), mean µs: 10p 87.2/86.1/90.1; doors 20p 478.5/448.3/480.5; 40p/500pk 1731.9/1755.4/1832.6. Значение включает весь gameplay+doors probe, а не только `update_with_doors`; live-профиль — `NOT_MEASURED` |
| 2 | `World::entity_states` / replication | `crates/sl-net/src/world.rs:312-347`; вызов из `crates/sl-net/src/server.rs:552-571` | Сериализация кэшируется один раз на новое `now`, но затем делается полный обход всех net-объектов для каждого готового соединения и `payload.clone()` для непустого payload. Рост — `objects × connections`. | `SOURCE_ANALYSIS`: на каждом send tick для каждого ready-соединения; `ESTIMATED`: потенциально доминирующая стоимость репликации при большом числе объектов/наблюдателей. | `PARTIAL`: `MEASURED (this audit)` `replication_bench`, µs/tick, runs 1–3: 450 obj/1 observer clean 1.2/1.2/1.3; 450/40 clean 23.2/22.0/25.0; 950/40 clean 47.2/47.8/49.9. in-process, без UDP и gameplay; live — `NOT_MEASURED` |
| 3 | Главный цикл `run()` | `crates/slrusted/src/main.rs:2379-3858`; константы `main.rs:78-79` | Всё в одном потоке: config/console/query, receive, полный drain событий, send, fixed auth, gameplay, логи, метрики, sleep. Нет отдельного network thread; задержка клиентского пакета включает предшествующую работу цикла. `POLL_INTERVAL = 1ms`, `IDLE_POLL_INTERVAL = 20ms` — нижняя граница периода, не гарантия тикрейта. | `SOURCE_ANALYSIS`: каждая итерация цикла; `ESTIMATED`: фактическая частота зависит от длительности фазы и sleep. | `PARTIAL`: `MEASURED (this audit)` `sl-bot` offline, probe `frame` bucket upper bounds, ms: smoke p50/p95/p99 0.256/2.048/2.8960000000000004 (3284 samples); stress 0.18100000000000002/2.048/2.8960000000000004 (19046 samples). Боты не Unity-клиенты; mean — `NOT_MEASURED` |
| 4 | RTTI/message decode | `crates/mirror-proto/src/messages.rs:187-271`; `crates/mirror-proto/src/hash.rs:4-19`; `crates/sl-net/src/server.rs:399-470` | В Rust это не C# RTTI, а линейная цепочка `is(name)`, повторный пересчёт `message_id` через `stable_hash`, затем второй `unpack` для игровых id и `.to_vec()` для payload `RemoteCall`/`Spawn`/`EntityState`. Дополнительная копия создаётся в `ServerEvent::Message`. | `SOURCE_ANALYSIS`: на каждое входящее Mirror-сообщение; `ESTIMATED`: линейный scan повторяется для каждого сообщения. | `NOT_MEASURED` |
| 5 | LiteNetLib receive | `crates/litenet/src/udp.rs:41-54`; `crates/sl-net/src/driver.rs:87-115` | `recv_from()` draining до `WouldBlock` без receive budget; `Instant::now()` на каждую датаграмму; `Host::receive` делает `Packet(data.to_vec())`, дальше возможны дополнительные копии в merged/reliable/unreliable путях. Все события попадают в `Vec<Event>` и разбираются в том же цикле. | `SOURCE_ANALYSIS`: один `poll_receive` на итерацию; датаграмм за итерацию — до опустошения сокета; `ESTIMATED`: flood способен удержать поток внутри приёма. | `NOT_MEASURED` |
| 6 | Auth fixed catch-up | `crates/slrusted/src/main.rs:3511-3514`; `crates/sl-game/src/auth.rs:42-43`, `230-271` | `FIXED_DELTA_TIME = 0.02`; цикл `while fixed_time + FIXED_DELTA_TIME <= now` не ограничивает число догоняющих шагов, и каждый шаг обходит игроков. Затяжной тик создаёт очередь fixed-substeps. | `SOURCE_ANALYSIS`: на каждой итерации цикла, независимо от idle и `server_tickrate`; `ESTIMATED`: число substeps растёт после просадок. | `NOT_MEASURED` |
| 7 | Сериализаторы и writer-копии | `crates/mirror-proto/src/component.rs:289-348`; `crates/mirror-proto/src/messages.rs:128-184`; `crates/mirror-proto/src/batch.rs:31-46` | `serialize_server` создаёт writer'ы owner/observers и writer на грязный компонент; `serialize_component` создаёт ещё один body writer; `Message::encode` создаёт writer и новый `Vec`; `Batcher::add_message` создаёт writer под length-prefix. Для одного грязного SyncVar видится несколько копий буфера. | `SOURCE_ANALYSIS`: per dirty component / per outgoing message / per batched message; `ESTIMATED`: суммарные байты зависят от dirty-set и размера batch. | `NOT_MEASURED` |
| 8 | Config mtimes и hot reload | `crates/slrusted/src/main.rs:624-637`, `2480-2485`; `crates/sl-config/src/reload.rs:224-245` | `config_file_mtimes` делает `fs::metadata` для watched-файлов каждую итерацию; `Watcher::due` после debounce снова проверяет размеры. Есть клоны `PathBuf` и временные `Vec<(PathBuf, Option<SystemTime>)>`. | `SOURCE_ANALYSIS`: каждая итерация цикла; `ESTIMATED`: стоимость зависит от файловой системы и числа watched-файлов. | `NOT_MEASURED` |
| 9 | Plugin dispatch / SLForge | `crates/sl-plugin-api/src/lib.rs:150-158`; `crates/sl-game/src/session.rs:6643-6649`; `crates/slforge-inprocess/src/production.rs:295-334`; `slforge/SLForge.InProcess/PluginManager.cs:146-165` | `EventBus::dispatch` синхронно вызывает все подписчики на вызывающем потоке. `BeforeDamage` дополнительно проходит через Rust FFI + managed C# dispatch, atomics, сортировку ID, event-объекты и virtual calls. Таймаута нет; медленный in-process handler блокирует цикл. | `SOURCE_ANALYSIS`: per game event / per damage attempt; `ESTIMATED`: стоимость растёт с числом плагинов. | `NOT_MEASURED` |
| 10 | Rapier step / `Dynamics::advance` | `crates/sl-physics/src/dynamics.rs:1068-1096`, `1209-1218`; `crates/sl-game/src/session.rs:1150-1168`; `crates/sl-physics/Cargo.toml:14`, `16-17` | `Dynamics::advance` имеет early-out и `MAX_STEPS_PER_UPDATE`, но работает в том же gameplay-пути. `rapier3d = "0.36.1"` подключён без `parallel`; `physics-profiler` есть как опция, в серверном бинарнике не включён. Дополнительноquery-мир линейно сканирует `dynamic` colliders в `walk_ray`/`walk_sphere`/`overlap_sphere`. | `SOURCE_ANALYSIS`: через `update_pickup_dynamics` на gameplay-тик; `ESTIMATED`: шаг дороже при активных телах и частых physics query. | `PARTIAL`: `MEASURED (this audit)` `physics_bench` hybrid (отдельная сборка), `physics:` mean µs: 500 settled 6.52/6.57/6.96; 100 moving 562.51/534.94/575.58; 500 moving 2603.29/2362.58/2557.16; 100 impulse 239.57/209.80/227.87. Legacy has max active 0; live — `NOT_MEASURED` |

### 2.1. Дополнительные кластеры, которые нельзя игнорировать при профилировании

Эти кандидаты не заменили строки таблицы выше, но должны быть в поле зрения при сборе стеков:

- `Session::distribute_positions` — `crates/sl-game/src/session.rs:4904-4943`: вложенный проход `receivers × targets`, рост `sent`. Scratch-буферы уже переиспользуются. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- `update_movement` и swept-запросы — `crates/sl-game/src/session/movement.rs:305-318`, `685-742`; `crates/sl-game/src/motor.rs:429-444`, `632-679`: несколько `sphere_cast` на игрока. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- `viewers()` и ability target lists — `crates/sl-game/src/session.rs:5728-5768`: временные `Vec` на каждого SCP-владельца. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- `ready_clients` — `crates/slrusted/src/main.rs:3609-3624`: `String`-копирование и temporary HashMap на gameplay-тик. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- `refresh_gauges` — `crates/slrusted/src/main.rs:3863-3887`, `3890-3951`: при включённых метриках читает RSS и счётчики каждую итерацию. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- `build_round` — `crates/slrusted/src/main.rs:1379-1929`, `3444-3455`: синхронная пересборка сцены на потоке цикла; это startup/restart, не steady-state hot path. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.
- Логи и console feeds — `crates/sl-console/src/console.rs:63-72`, `113-147`; `crates/slrusted/src/main.rs:3755-3768`: `Mutex`, форматирование, flush. `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED`.

---

## 3. Что уже проверено в коде и что осталось открытым

### 3.1. Архитектурныйiadfact

`SOURCE_ANALYSIS`: весь UDP, Mirror, gameplay, admin и большая часть метрик живут в одном игровом потоке. Фоновые потоки есть только на периферии: `Collision world`, `Central Server key refresh`, `metrics endpoint`, console input/output, `Query server`, а также CLR-потоки при включённом SLForge (`crates/slrusted/src/main.rs:169-252`, `1255-1309`, `2148-2165`; `crates/sl-metrics/src/http.rs:21-45`; `crates/sl-console/src/query.rs:618-620`; `crates/slforge-inprocess/src/production.rs:138-225`).

`SOURCE_ANALYSIS`: глобального `Mutex<Session>` или `Mutex<World>` нет. `Session`, `World`, `MirrorServer` и `UdpHost` принадлежат одному потоку. unsafe-мост SLForge держит raw pointers и защищён ручными `enter_game_api` / `exit_game_api` плюс `AtomicU8`, а не блокировкой (`crates/slrusted/src/slforge.rs:24-38`, `526-539`).

`SOURCE_ANALYSIS`: send выполняется до gameplay-мутаций текущей итерации (`crates/slrusted/src/main.rs:3377-3379` против `3518-3645`), поэтому dirty-состояние, созданное в gameplay, уходит в следующей итерации. Это важно для интерпретации любого будущего профиля: фаза `NetSend` и фаза `GameTick` не обязаны совпадать по wire-эффекту.

### 3.2. Открытые вопросы, на которые должен ответить настоящий профиль

1. Сколько времени занимает `build_round` и как долго UDP-сокет не опрашивается во время рестарта? `crates/slrusted/src/main.rs:2142`, `3444-3455`.
2. Сколько датаграмм и Mirror-сообщений разбирается за одну итерацию? `crates/litenet/src/udp.rs:41-54`; `crates/sl-net/src/driver.rs:87-115`; `crates/slrusted/src/main.rs:2577-3374`.
3. Какова реальная доля `World::entity_states`, `serialize_server` и `Batcher::add_message` в send tick? `crates/sl-net/src/world.rs:312-347`; `crates/mirror-proto/src/component.rs:289-348`; `crates/mirror-proto/src/batch.rs:31-46`.
4. Сколько fixed-substeps вызывается после длинных gameplay-тиков? `crates/slrusted/src/main.rs:3511-3514`.
5. Как дорого обходятся `fs::metadata` на каждую итерацию и log flush? `crates/slrusted/src/main.rs:624-637`, `2480-2485`, `3755-3768`.
6. Какую долю занимают swept queries, hitbox overlap и zone raycast fallback? `crates/sl-game/src/motor.rs:429-444`; `crates/sl-game/src/hitboxes.rs:248-297`; `crates/sl-game/src/zones.rs:162-230`.
7. Сколько времени занимает plugin dispatch и можно ли отделить Rust FFI от managed C#? `crates/sl-plugin-api/src/lib.rs:150-158`; `crates/slforge-inprocess/src/production.rs:295-334`.
8. Что именно делает Rapier внутри `Dynamics::advance`: broad phase, solver, query или wake-up? Сейчас продовый вызов `last_step_costs` не используется (`crates/sl-physics/src/dynamics.rs:1209-1218`).
9. Какова стоимость voice fan-out и reliable-канала для Opus? `crates/sl-game/src/session.rs:2972-3104`; `crates/sl-net/src/server.rs:473-505`.
10. Какова реальная частота send tick в idle, если `send_rate > 50`, учитывая 20ms sleep? `crates/slrusted/src/main.rs:78-79`, `3854-3858`; `crates/sl-net/src/server.rs:542-551`.

---

## 4. Windows CPU toolchains — только PLANS

Ниже описаны инструменты профилирования. ETW/WPR, PerfView и dotnet-trace не запускались;
встроенные probes и `physics-profiler` были использованы в практической фазе, их результаты
приведены в разделе 8 и в `raw/measurements-2026-11-29.md`.

### 4.1. ETW + WPR + WPA

`PLAN`: записать системный CPU sampling trace через Windows Performance Recorder и разобрать его в Windows Performance Analyzer.

- Что может дать: стековые частоты, распределение по потокам, wait/context switch, иерархию вызовов нативно в `slrusted.exe`, если доступны символы/PDB.
- Как использовать: отдельная сессия записи для активного режима, отдельная для idle, отдельная для рестарта/round build, отдельная для SLForge enabled/disabled.
- Ограничения: ETW sampling видит нативные стекы, но не обязательно объясняет managed C# внутри CLR без дополнительного EventPipe/dotnet-trace; короткие spikes между семплами могут быть пропущены.
- Интерпретация: только как гипотезу о реальных hot stack'ах; веса строк из раздела 2 пересматриваются по фактическим стекам.

### 4.2. PerfView / flamegraph

`PLAN`: использовать ETW-based CPU stacks и flamegraph-представление для быстрого поиска повторяющихся стеков.

- Что может дать: наглядную ширину стека `Session::update_with_doors`, `World::entity_states`, `Message::decode`, `Host::receive`, `Dynamics::advance`.
- Как использовать: сохранить trace и flamegraph вместе с HEAD, config, seed, scenario; сравнивать A/B только при одинаковом окружении.
- Ограничения: flamegraph — представление sampling trace, а не точный таймер каждой функции; для редких событий нужны counters.

### 4.3. Встроенные `sl-metrics` probes

`MEASURED (this audit), частично`: точки `Probe::Frame`, `Probe::GameTick`, `Probe::NetSend` дали upper bounds/bot- и in-process-значения; `Probe::NetPoll`, `Probe::Events`, `Probe::RoundBuild`, `Probe::Preauth` остаются `PLAN` для отдельного live-прогона.

- Источники: `crates/sl-metrics/src/lib.rs:170-212`, `295-321`; вызовы в `crates/slrusted/src/main.rs:2573`, `3376`, `3379`, `3448-3455`, `3647-3648`, `3838-3842`.
- Что может дать: correlation между фазами цикла и пиками ETW.
- Важно: при выключенных метриках disabled path — один relaxed load; при включённых — запись гистограмм и `refresh_gauges` каждую итерацию (`crates/slrusted/src/main.rs:3863-3887`, `3890-3951`). Поэтому режим метрик также нужно измерять отдельно как источник overhead.
- Ограничения: гистограммы дают upper bounds корзин, а не точные квантили; для acceptance нужно либо точные percentiles, либо честно писать "bucket upper bound".

### 4.4. `sl-physics` `physics-profiler`

`MEASURED (this audit)`: отдельный бинарник с feature `physics-profiler` был собран и запущен через `physics_bench`. Вызов `Dynamics::enable_profiling` / `last_step_costs` отдельно не инструментировался.

- Источники: `crates/sl-physics/Cargo.toml:14`, `16-17`; `crates/sl-physics/src/dynamics.rs:1209-1218`; пример `crates/sl-game/examples/physics_bench.rs`.
- Что может дать: разложение Rapier step на collision detection/solver и счёт шагов внутри `Dynamics::advance`.
- Ограничения: это **другая сборка**; feature и instrumentation меняют код и могут влиять на timing. Результат нельзя смешивать с proxy без отдельного overhead-прогона.

### 4.5. `dotnet-trace` / EventPipe для SLForge

`PLAN`: при `slforge.enabled = true` collect EventPipe trace для managed части: GC, JIT, thread pool, allocation events и managed stacks.

- Что может дать: отделить Rust `EventBus::dispatch` и FFI transition от managed `PluginManager.Damage`, sorting `Ids`, event object allocations и GC.
- Как использовать: синхронизировать метку времени с ETW trace или built-in probes.
- Ограничения: `dotnet-trace` не покажет внутренности Rust; для correlate нужны timestamps и symbols. Production plugin code может быть без source/PDB.

### 4.6. Sampling + counters вместе

`PLAN`: комбинировать ETW CPU sampling с временными счётчиками:

- datagrams per frame, Mirror messages per frame, entity states per send tick;
- payload bytes copied in `World::entity_states` / `Message::encode` / `Batcher::add_message`;
- fixed auth substeps per frame;
- `sphere_cast`, `sphere_triangle`, hitbox overlap samples;
- plugin dispatch count and per-plugin duration.

Все счётчики должны быть временными, включаемыми отдельной сборкой/фичей и не попадать в основной конфиг по умолчанию. Их собственный overhead измеряется отдельно.

---

## 5. Протокол повторяемых прогретых прогонов

Это `PLAN`, а не описание выполненных измерений.

1. **Фиксация окружения.** Заполнить таблицу из раздела 6. Не запускать прогон, пока поля CPU, affinity, power plan, OS, версии и HEAD не заполнены.
2. **Фиксация входа.** Записать HEAD, `slrusted.toml`, CLI args, seed, пути `world.data`, версию клиента/бота, набор сценариев и конфигурацию SLForge.
3. **Статическая сборка.** Один и тот же release-профиль для всех повторов. Отдельно пометить сборки с `physics-profiler`, с дополнительными counters и с SLForge enabled/disabled.
4. **Warm-up.** Поднять сервер, дождаться загрузки schema/templates/mapgen/collisions и первого stabil round; выполнить один полностью discarded прогон с тем же сценарием. Не смешивать startup и steady-state.
5. **Повторы.** Для каждого сценария сделать несколько прогонов в перемешанном порядке A/B, чтобы снизить influence thermal throttling и фоновых задач. Первый прогретый прогон после изменения конфигурации отбрасывать.
6. **Сценарии.** Минимум отдельно: empty/idle, active with clients, join burst, door/wave burst, combat/hitreg, voice fan-out, frequent restart, SLForge enabled. Offline bot auth не заменяет production auth; если нужен ответ про Central Server auth, scenario должен быть отдельно обозначен как не-offline.
7. **Съём.** Параллельно с ETW/sampling сохранять built-in probes и OS-level CPU. Для CLR scenario дополнительно EventPipe.
8. **Очистка.** Между прогонами проверять, что сервер, боты и tools завершены; не убивать чужие процессы без разреения владельца.
9. **Атрибуция.** Каждый пик должен быть сведён к стеку и кFileName:line. Если пик виден только в Probe, но не в ETW, или наоборот — это отдельный открытый вопрос, а не готовый вывод.
10. **Архив.** Сохранить trace, flamegraph, raw metrics, config, HEAD и заметки по аномалиям рядом; без этого число нельзя считать воспроизводимым.

### 5.1. Отделение instrumentation overhead

Нужны минимум четыре сравниваемых режима с одним и тем же сценарием:

| Режим | Что включено | Что даёт |
|---|---|---|
| A | Ни profiler, ни дополнительных counters, метрики выключены | Базовое поведение; ближе к production. |
| B | Только built-in `sl-metrics` probes | Overhead записи гистограмм, gauge и RSS. |
| C | ETW sampling / flamegraph | Overhead OS trace; смещение sampling. |
| D | `physics-profiler`, temporary counters, EventPipe | Overhead точечной instrumentation. |

Правила:

- Не сравнивать A с D напрямую и называть разницу "стоимостью функции". Разница включает саму instrumentation.
- Сначала измерить delta B−A, C−A, D−A; только затем интерпретировать фазы внутри каждого режима.
- Если включается `physics-profiler`, отдельно отметить это в environment record; результат не переносится на обычный бинарник без оговорки.
- Если метрики включены, `refresh_gauges` становится частью hot path; это не баг, а режим измерения.
- Для SLForge потому что dispatch synchronous and no timeout, long callback может изменить сам workload; такие прогоны помечать как "plugin-sensitive".

---

## 6. Environment record

Заполнено для практической фазы 29.11.2026; полный вариант — `raw/env-2026-11-29.md`.
Неизмеренные поля оставлены `NOT_MEASURED`, а не заполнены догадками.

| Поле | Значение |
|---|---|
| CPU model | `11th Gen Intel(R) Core(TM) i5-11400F @ 2.60GHz` |
| Physical cores | 6 |
| Logical cores | 12 |
| SMT | `NOT_MEASURED` (логических processor'ов 12 на 6 ядер; отдельный SMT-опрос не проводился) |
| RAM | 34222522368 байт (31,875 GiB); тип/частота — `NOT_MEASURED` |
| OS version / build | Windows 11 Pro, 10.0.26200, build 26200, 64-bit |
| Hypervisor / bare metal | `NOT_MEASURED` |
| CPU affinity mask | `0x0FFF` (12 логических процессоров) |
| Power plan | High performance, GUID `8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c` |
| Rust version | `rustc 1.99.1`, `cargo 1.99.1` |
| .NET / hostfxr version | SDK `10.0.200`; hostfxr — `NOT_MEASURED` |
| HEAD / commit | `ed2a287ee47a66b58080583348c477b4a6ada71e` |
| Release profile / features | `cargo build --release`; отдельная сборка `physics_bench` с `physics-profiler` |
| `slrusted.toml` path / config hash | `slrusted.toml`, `[metrics]` закомментирован; `sl-bot` создаёт временный конфиг |
| CLI args | см. `raw/measurements-2026-11-29.md` §2 |
| `world.data` path / seed | локальные `data/`, seed `12345` в примерах; версия извлечения не фиксировалась |
| SLForge enabled / plugins / versions | `NOT_MEASURED`; SLForge-прогон не выполнялся |
| Metrics enabled | examples: встроенные `sl-metrics` probes; `sl-bot` profiles: metrics включены |
| Profiler / trace tool | built-in probes + `physics-profiler`; ETW/WPR, PerfView, dotnet-trace — не запускались |
| Client or bot version | `sl-bot` из HEAD `ed2a287`; Unity-клиент не запускался |
| Date / time of run | 29.11.2026 |
| Notes about background load | `NOT_MEASURED`; instrumentation overhead отдельно не измерялся, raw-файлы и команды сохранены в `raw/` |

---

## 7. Acceptance criteria: когда реальным числам можно верить

Результат profiling считается приемлемым только если выполнены все условия.

1. **Полная воспроизводимость.** Заполнены все поля раздела 6; зафиксированы HEAD, config, seed, data files, CLI, клиент/бот и feature set.
2. **Разделение фаз.** Startup, warm-up, steady-state, restart и shutdown не суммируются в одно число. `round_build` не смешивается с per-frame gameplay.
3. **Повторяемость.** Есть несколько прогретых прогонов с discarded warm-up; сообщаемый percentile сопровождается методом расчёта. Если используется гистограмма с фиксированными корзинами, явно указано "bucket upper bound".
4. **Instrumentation учтена.** Измерен overhead режимов B/C/D относительно A. Любая оптимизация принимается только если выигрыш больше измеренного overhead и воспроизводится.
5. **Атрибуция.** Каждый hot stack или счётчик привязан к `file:line`. "Gameplay slow" без разбиения на `update_with_doors`, physics query, plugin dispatch и т.п. не принимается.
6. **Согласование источников.** ETW stack cost, built-in probes и counters не противоречат друг другу без объяснения. Расхождения фиксируются как открытый вопрос.
7. **Один и тот же workload.** Число игроков/ботов, seed, двери, pickups, voice и restart pattern одинаковы во всех сравниваемых прогонах.
8. **Production-путь обозначен честно.** Offline bot auth, synthetic physics bench и SLForge fixture benchmark не выдаются за production CPU profile.
9. **Client-совместимость не выдумана.** Любое изменение порядка сериализации, dirty bits, door state, hitreg или SyncVar проходит отдельную проверку; этот CPU-аудит сам по себе такой проверкой не является.
10. **Статический ранг пересмотрен.** После сбора реальных данных таблица раздела 2 должна быть переранжирована или явно помечена как устаревшая гипотеза.

---

## 8. Итог

`SOURCE_ANALYSIS`: в коде есть несколько хорошо выраженных кластеров, где стоимость может концентрироваться: последовательный главный цикл, `update_with_doors`, per-connection `entity_states`, decode/encode Mirror-сообщений, unbounded UDP receive, auth catch-up, per-frame config stats, writer/copy цепочки, synchronous plugin dispatch и Rapier step.

`ESTIMATED`: наиболее подозрительны комбинации с ростом числа игроков/объектов/соединений: `entity_states`, `update_with_doors`, `distribute_positions`, physics queries и message copies. Статический порядок не является измеренным рейтингом.

`MEASURED (this audit)`: прямые in-process/bot тайминги получены для `replication_bench` (450/1 clean 1,2–1,3 µs/tick; 950/40 clean 47,2–49,9 µs/tick), `session_bench` (`game_tick` mean 86,1–90,1 / 448,3–480,5 / 1731,9–1832,6 µs), `physics_bench` (500 moving hybrid mean 2362,6–2603,3 µs; 100 legacy sweeps mean 536,3–552,4 µs) и `sl-bot` (`frame` p99 upper 2,896 ms в обоих профилях). Все значения и ограничения — в `raw/measurements-2026-11-29.md`.

`NOT_MEASURED`: проценты CPU, стековые частоты, flamegraph, counters trace, реальный CPU-профиль, SLForge/GC и production auth не измерялись. Инструменты раздела 4 остаются `PLAN` до отдельного прогона; instrumentation overhead также не измерялся.
