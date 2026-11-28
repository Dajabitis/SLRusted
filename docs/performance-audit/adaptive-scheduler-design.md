# SLRusted: адаптивный планировщик тика — PROPOSAL

**Статус:** PROPOSAL. Это проектный документ, а не описание реализованной функции. Ни один из описанных механизмов в репозитории не существует; сборки, тесты, сервер, нагрузочные прогоны и замеры при подготовке документа не выполнялись.

**Источник базовых фактов:** статический аудит отчётов `01`, `02`, `07`, `08`, `09`, `10` каталога `perf-audit/`. Репозиторий `D:\SLRusted-new-main` читался только для проверки ссылок; изменения в него не вносились.

**Ограничение достоверности:** никакие выигрыши в TPS, latency, CPU или p99 здесь не измерены и не обещаны. Все числа, которые появляются ниже, либо константы из исходного кода с меткой `SOURCE_ANALYSIS`, либо настраиваемые величины без числового значения.

## Обозначения

- `SOURCE_ANALYSIS` — факт, прямо следующий из прочитанного кода/манифеста/отчёта аудита.
- `PROPOSAL` — предлагаемое решение; не реализовано.
- `ESTIMATED` — качественное следствие из структуры кода; не измерение.
- `NOT_MEASURED` — данных нет; число намеренно не приводится.
- `PLACEHOLDER` — имя/тип метрики или конфигурационного ключа, предлагаемое к согласованию, а не существующий идентификатор.

---

## 1. Текущая база (SOURCE_ANALYSIS)

### 1.1 Один игровой поток, никакой системы задач

- `SOURCE_ANALYSIS` Вся жизнь сервера проходит в `fn run()` (`crates/slrusted/src/main.rs:1963`), цикл — `main.rs:2379-3859`. `Session`, `World`, `MirrorServer`, `UdpHost`, `Players`, `Doors` принадлежат потоку `main` и передаются только по `&mut` внутри этого цикла (01 §2; 09 §1; 10 §1).
- `SOURCE_ANALYSIS` Система задач отсутствует: в воркспейсе нет `rayon`, `crossbeam`, `parking_lot`, `tokio`, `async-std`, `Condvar`, `RwLock`, `thread_local!`; единственный рантайм — `std::thread` + `std::sync` (09 §1-§2). Вызовов `thread::spawn`/`scope`/`par_iter` в игровом пути нет (01 §3; 10 §1).
- `SOURCE_ANALYSIS` Цикл не крутится на тикрейте: в конце итерации `std::thread::sleep` с `POLL_INTERVAL = 1ms` и `IDLE_POLL_INTERVAL = 20ms` (`main.rs:78-79`, `3503-3507`, `3854-3858`; 01 §2).
- `SOURCE_ANALYSIS` Сеть синхронна: `UdpHost::poll` вызывается из игрового цикла, сокет неблокирующий (`crates/litenet/src/udp.rs:27`, `42-54`; `crates/sl-net/src/driver.rs:87-124`; 09 §1).
- `SOURCE_ANALYSIS` Глобального `Mutex<Session>` / `RwLock<Session>` / эквивалента нет (09 §1, §4). Синхронизация есть только на периферии: `Mutex<Vec<ConsoleOutput>>` логгера, `CONSOLE_FEED`, `Mutex<FeedSubscriptions>` Query, `HOST_INIT`, каналы `mpsc` (09 §4-§5).
- `SOURCE_ANALYSIS` `Session` — ≈200 полей с API почти исключительно `&mut Session`; между игроками есть инварианты `viewers`, `fire`, `distribute_positions`, friendly-fire, waves, ragdolls (02 §1, §6). Простое разделение по игрокам невозможно без фазы snapshot → compute → commit (02 §6, п. 4).
- `SOURCE_ANALYSIS` `GameApiContext` содержит raw-указатели на `Session`/`World`/`MirrorServer`/`Players` и объявлен `unsafe impl Send + Sync`; корректность держится на `enter_game_api`/`exit_game_api` и аффинности потока-владельца (02 §6; 09 §6; 07 §8.1). Это **не** мьютекс, но и не потокобезопасный доступ.

### 1.2 Физика и фоновые потоки

- `SOURCE_ANALYSIS` `rapier3d = "0.36.1"` подключён с дефолтными фичами; parallel-фичи нет, `rayon`/`crossbeam` в lockfile отсутствуют; опция `physics-profiler = ["rapier3d/profiler"]` не включает параллелизм (09 §1-§2; `crates/sl-physics/Cargo.toml:14-17`).
- `SOURCE_ANALYSIS` Фоновая генерация карты отсутствует; в фоне строится только `PhysicsWorld` в потоке `Collision world`, результат приходит через `mpsc` и забирается один раз `try_recv()` (`main.rs:169-251`, `3545-3577`; 01 §1, §5; 08 «Фоны и жизненный цикл»).
- `SOURCE_ANALYSIS` Периферийные потоки: `Central Server key refresh`, `Collision world`, `Server console input`, `Dedicated server console input/output`, `Query server`, `metrics endpoint` (01 §3; 09 §3). Все они живут либо постоянно, либо строго ограниченное время, но не являются вычислительным пулом.
- `SOURCE_ANALYSIS` При `slforge.enabled = true` поднимается один `Host`, запоминающий `owner: ThreadId` и отклоняющий вызовы не с него (`crates/slforge-inprocess/src/production.rs:117-129`, `227-235`; 07 §8.1).
- `ESTIMATED` CoreCLR создаёт собственные потоки GC, finalizer, thread pool, JIT; их количество и поведение из Rust-кода не видны — `NOT_MEASURED` (01 §3; 09 §1, §3; 07 §8.3).

### 1.3 Жёсткие порядки, которые должен уважать любой планировщик

`SOURCE_ANALYSIS` по отчёту 10 §5; это не предложения, а текущая семантика:

1. `poll_send` выполняется **до** gameplay-мутаций этой итерации; dirty-биты снимаются, изменения уходят в следующую итерацию (`main.rs:3377-3379`; `crates/sl-net/src/world.rs:312-347`).
2. Collision world приходит через `try_recv()` и целиком заменяется в `set_physics`; все cast’ы должны видеть новый экземпляр (`main.rs:3545-3549`; `session.rs:976-990`).
3. `pose_chambers` → movement sweeps; `sync_door_physics`/locker/chopper → sweeps (`session.rs:1040-1071`, `4837-4853`).
4. `effects.advance` → effect ticks/holsters (`session.rs:4765-4782`).
5. `update_movement` → `update_hitbox_motion` → tick-gated abilities/Tesla (`session.rs:4853-4886`).
6. `process_firearms` может поставить `DoorOp` в очередь, но flush идёт только после `update_with_doors` (`session.rs:4833`; `main.rs:3637-3643`).
7. Decontamination/warhead считают зоны по позициям **до** movement (`session.rs:4781-4783` против `4853`).
8. Door changed обрабатывается в два прохода; `update_with_doors` и flush — только в pass 0 (`main.rs:3578-3645`).
9. `deal_damage` работает с копией `health`, вызывает синхронный `BeforeDamage` и только в конце пишет `health`; `kill_with_drops` кэширует роль до ragdoll/drops (`session.rs:6509`, `6643-6649`, `6737/6743`, `6021-6184`; 10 §6.1-§6.2).
10. Query feed уже имеет границу `sync_channel(1024)` с drop-on-full — потеря опциональных логов допустима текущей архитектурой (09 §5).

`SOURCE_ANALYSIS` Классификация систем по пригодности к параллелизму из отчёта 10 §6.7: P0 — строго последовательные (receive/event drain, config/console, `deal_damage`/`kill`, door flush, chamber/locker sync, movement sweeps, `poll_send`); P1 — `ESTIMATED` кандидаты (auth timers per connection, read-only zone cache, cosmetic/stats sends, radio SyncVars, SCP timers без damage); P2 — требует oracle-сравнения (hitreg, effect ticks, firearm outbox, role switch, round/waves, replication cache).

### 1.4 Наблюдаемость сегодня

- `SOURCE_ANALYSIS` Метрики по умолчанию выключены (`Metrics::default().enabled == false`); семь точек `record` на кадр: `frame`, `net_poll`, `events`, `game_tick`, `net_send`, `preauth`, `round_build` (08 «Приоритетные находки», п. 1-2; `main.rs:2573`, `3376`, `3379`, `3448-3455`, `3647-3648`, `3838-3842`).
- `SOURCE_ANALYSIS` `refresh_gauges()` при включённых метриках вызывается каждую итерацию и читает RSS процесса (`main.rs:3843`, `3862-3887`; 08, п. 3).
- `NOT_MEASURED` Длительности отдельных фаз тика, contention, queue depth, число CLR-потоков, стоимость плагинов и GC — отсутствуют. Существующие задокументированные Stress/soak-цифры не используются здесь как обоснование какого-либо выигрыша.

---

## 2. Цели проектного решения (PROPOSAL)

1. `PROPOSAL` Автоматически использовать доступную CPU-ёмкость без привязки подсистем к ядрам: никаких «Session на core 1, Rapier на core 2, CLR на core 3». Affinity/cgroup/SMT/hybrid данные используются только для **расчёта ёмкости**, не для закрепления потоков.
2. `PROPOSAL` Постоянный пул воркеров, создаваемый один раз при старте и переживающий все тики; никакого `thread::spawn` на тик или на задачу.
3. `PROPOSAL` 100% CPU **не является целью**. Цель — укладываться в дедлайны тика/отправки и сохранять headroom для сети, CLR и ОС; простой при отсутствии работы — нормальное состояние.
4. `PROPOSAL` Никакого глобального `Mutex<Session>`. Владение остаётся у потока-владельца; воркеры получают иммутабельные snapshot’ы и возвращают outbox’ы, которые владелец коммитит в детерминированном порядке.
5. `PROPOSAL` Сохранение сетевой и игровой семантики: ни один байт протокола, порядок событий и результат damage/door/round не меняются от режима планировщика.
6. `PROPOSAL` Адаптивность с ограничением скорости: изменения конфигурации не чаще окна принятия решения, с hysteresis и cooldown, чтобы не раскачивать систему.
7. `PROPOSAL` Наличие аварийного режима `SingleThread`, полностью повторяющего текущий однопоточный порядок (01 §2; 10 §5), и ручного режима `Manual`.
8. `PROPOSAL` Измеримость до включения: любой новый механизм вводится только вместе с метриками из раздела 7 и A/B-сравнением с `SingleThread`.

---

## 3. Предлагаемая архитектура (PROPOSAL)

### 3.1 Пул постоянного размера

- `PROPOSAL` Базовый размер: `std::thread::available_parallelism()` минус зарезервированный headroom для уже существующих потоков (UDP/Mirror, console, Query, metrics, key refresh, `Collision world`) и для CLR (GC/finalizer/thread pool/JIT). Формула и нижняя/верхняя граница — конфигурируемые значения; конкретные числа здесь не фиксируются — `NOT_MEASURED`.
- `PROPOSAL` Пул создаётся в `run()` до входа в цикл и не пересоздаётся. Воркеры ждут работы на park/unpark или blocking-очереди; простаивающие потоки не потребляют CPU в busy-loop.
- `PROPOSAL` Изменение размера пула означает не `spawn/kill` на тик, а разблокировку/парковку уже существующих воркеров и изменение «активной квоты». Физический поток остаётся тем же.
- **Требования к детектору ёмкости (не факты о среде):** `PROPOSAL` учитывать cgroup v1/v2 CPU quota и `cpuset`, маску affinity процесса, SMT-сиблингов, гибридные P/E-ядра и возможность изменения квоты во время работы. На целевом хосте эти условия — `NOT_MEASURED`; они перечислены как требования, а не как утверждение, что квоты или гибридные ядра присутствуют. Ошибка детекта не должна приводить к панике: fallback — минимальный активный пул или `SingleThread`.

### 3.2 Work-stealing deque и очереди приоритетов

- `PROPOSAL` У каждого воркера — локальная deque; есть общая injection-очередь для задач, порождённых потоком-владельцем. При опустошении локальной deque воркер крадёт работу из чужих deque и только потом идёт в injection.
- `PROPOSAL` Несколько lanes: `Mandatory` (критический путь тика), `Optional` (фоновые/косметические задачи), `Deferred` (отложенный commit плагинов/сервисов). Приоритет lane комбинируется с приоритетом критического пути задачи и aging’ом; голодание нижних lanes недопустимо.
- `PROPOSAL` Очереди ограничены по глубине; при переполнении optional-очереди задания сливаются или отбрасываются по политике overload (раздел 6); mandatory-очередь не должна блокироваться optional-задачами.
- `PROPOSAL` Задачи не удерживают `&mut Session`, `&mut World`, `&mut MirrorServer` и raw-указатели CLR. Они работают с `Arc<Snapshot>` и возвращают `TaskOutput`.

### 3.3 Dependency-aware DAG с объявленными read/write set

`PROPOSAL` Каждая задача объявляет символические ключи доступа; планировщик строит DAG на тик и добавляет рёбра по RAW/WAR/WAW-конфликтам. Рёбра из раздела 1.3 кодируются явно и не выводятся автоматически из заимствований Rust.

**PLACEHOLDER-таблица типов задач (имена не реализованы):**

| Task id (PLACEHOLDER) | ReadSet | WriteSet | Комментарий |
|---|---|---|---|
| `auth_timers_chunk` | `AuthTimers[chunk]`, `Players[chunk]` | `AuthTimers[chunk]` | P1; per-connection, fixed `0.02` (`auth.rs:42-43`) |
| `zone_cache_refresh` | `PhysicsSnapshot(e)`, `Positions(e)` | `ZoneCache(e)` | P1; позиции до movement (10 §6.4) |
| `cosmetic_send_batch` | `WorldSnapshot(e)`, `ConnList(e)` | `MirrorOutbox` | P1; commit до `poll_send` |
| `radio_syncvars` | `Searches(e)`, `Players[chunk]` | `MirrorOutbox` | P1; детерминированный порядок по connection id |
| `weapon_outbox_decode` | `InventoryOutbox` | `ShotIntents` | P2; только подготовка, не `deal_damage` |
| `hitreg_chunk` | `PhysicsSnapshot(e)`, `HitboxSnapshot(e)`, `Roles(e)` | `DamageProposals` | P2; только после oracle-сравнения |
| `entity_states_batch` | `WorldSnapshot(e)`, `ConnList(e)` | `SerializedPayloads` | P2; dirty bits снимает владелец |
| `damage_commit` | `Health`, `DamageProposals` | `Health`, `Roles` | P0; только поток-владелец, после plugin dispatch |

- `PROPOSAL` Планировщик не знает внутреннего устройства `Session`; он знает только ключи и epoch snapshot’а. Неверно объявленный read/write set — это ошибка корректности, а не просто «optimization», поэтому каждый set покрывается тестами/oracle-дампами.
- `PROPOSAL` Разрешённые параллельные задачи — сначала P1; P2 включаются только после подтверждения, что порядок модификаторов урона/роли и wire-формат совпадают с эталоном.
- `ESTIMATED` Стоимость построения DAG и проверки конфликтов может съесть выигрыш на мелких тиках; поэтому гранулярность адаптируется (3.4), а сам DAG строится инкрементально и пересобирается только при смене набора задач/режима.

### 3.4 Адаптация гранулярности задач

- `PROPOSAL` Старт — крупные phase-level задачи, соответствующие существующим фазам цикла (10 §2). Дробление на chunk’и по connection id или по net id включается только если наблюдаемая длина задачи превышает порог, сопоставимый с накладными расходами планировщика.
- `PROPOSAL` Контроллер гранулярности использует EMA длительности задачи и EMA стоимости её постановки/сбора; при приближении к порогу дробление отключается с hysteresis, чтобы не переключаться каждый тик.
- `PROPOSAL` Мелкие задачи с алиасингом общих коллекций (`roles`, `order`, `health`, `fpc`, `effects`, `sent`; 02 §6) не дробятся: они идут в snapshot-phase и commit-phase владельца. Примеры O(N²)/O(SCP×N) обходов из 02 §5 (`distribute_positions`, `viewers`) остаются кандидатами на внутреннюю оптимизацию в владельце, а не на naive parallel split.

### 3.5 Приоритет по критическому пути

- `PROPOSAL` У каждой задачи есть вес — EMA её длительности; планировщик считает longest path до ближайшей обязательной точки (`poll_send`, fixed auth step, gameplay tick) и повышает приоритет задач на этом пути.
- `PROPOSAL` Optional-задачи получают приоритет только при наличии свободной ёмкости и не должны отодвигать mandatory-задачи; aging предотвращает вечное голодание optional при длительной нагрузке.
- `PROPOSAL` Дедлайны задаются существующими часами: `send_rate` (`server.rs:547-551`), gameplay interval (`idle.rs:166-181`), `FIXED_DELTA_TIME = 0.02` (`auth.rs:42-43`, `main.rs:3511-3514`). Пропуск дедлайна — вход контроллера и триггер overload-политики, а не основание «догонять» произвольным числом задач.

### 3.6 Per-task outbox вместо совместной мутации

- `PROPOSAL` Воркер получает `&Snapshot` и возвращает `TaskOutput { commands, sends, mutations, metrics }`. Владелец коммитит outbox’ы в стабильном порядке (по task id / connection id), поэтому результат не зависит от порядка завершения потоков.
- `PROPOSAL` Коммит инициируется владельцем; существующие паттерны `std::mem::take` и scratch-буферов в `Session` (02 §5, `session.rs:4724`, `4728`, `4834`, `4864`) — их логика расширяется до уровня tasks, а не заменяется мьютексами.
- `PROPOSAL` Для плагинов: proposal-based модель из отчёта 07 §10 (снимок события, список `EventProposal`, финальный `commit` в Rust, детерминированный merge по priority/ID) — единственный безопасный путь к параллельному dispatch. Пока она не реализована, plugin dispatch остаётся на потоке-владельце.
- `PROPOSAL` Никакой задачи не разрешается писать в `MirrorServer`, `World.objects` (dirty bits), `Doors` или `GameApiContext` напрямую.

### 3.7 Snapshot/epoch barriers для физики и мира

- `PROPOSAL` `PhysicsWorld` публикуется как иммутабельный `PhysicsSnapshot` с epoch/generation. Задача фиксирует epoch `e` на старте и видит только `e`; writer строит `e+1` из `e` и публикует на барьере. Эпоха меняется строго после того, как все задачи старой эпохи завершились.
- `PROPOSAL` Это прямо отвечает `SOURCE_ANALYSIS` фактам: `PhysicsWorld` заменяется целиком (`main.rs:3545-3549`; `session.rs:976-990`); `raycast` объявлен `&self`, но читает мутабельный мир (`crates/sl-physics/src/lib.rs:1264-1280`); hitreg видит physics до flush door ops (10 §6.3, §6.5).
- `PROPOSAL` `World`/entity states: сериализация по `now` кэшируется (`world.rs:312-325`), поэтому batch-задачи могут читать один и тот же `WorldSnapshot(e)`; очистка dirty bits и финальная отправка остаются у владельца на барьере перед/в `poll_send`.
- `PROPOSAL` Барьеры не ждут воркеров, удерживая CLR game-api window или `&mut Session`: ожидание происходит вне секций `enter_game_api`/`exit_game_api` и вне plugin dispatch.
- `ESTIMATED` Двойное хранение snapshot’ов увеличит память; требуется проверка через instrumentation. Точных чисел нет — `NOT_MEASURED`.

### 3.8 Выбор механизма исполнения: сравнение, а не вердикт

`PROPOSAL` Финальный выбор **не сделан и не доказан**. Ниже — критерии, по которым требуется прототипное сравнение; все оценки в таблице — `ESTIMATED`.

| Критерий | Rayon | crossbeam (deque/channel) | Минимальный custom executor |
|---|---|---|---|
| Постоянный пул, work stealing | `ESTIMATED`: есть из коробки | `ESTIMATED`: queue-примитивы, пул надо собрать | `PROPOSAL`: собирается вручную |
| Объявление DAG и read/write set | `ESTIMATED`: `par_iter` не выражает зависимости, нужен слой поверх | `ESTIMATED`: слой планировщика всё равно нужен | `PROPOSAL`: слой планировщика — часть дизайна |
| Приоритеты lanes + aging | `ESTIMATED`: слабо поддерживаются | `ESTIMATED`: несколько deque реализуемы | `PROPOSAL`: реализуемо напрямую |
| Детерминированный commit outbox’ов | `ESTIMATED`: порядок завершения нестабилен, нужен внешний commit | `ESTIMATED`: то же | `PROPOSAL`: можно встроить в цикл сбора |
| Epoch/барьеры physics/world | `ESTIMATED`: нейтрально | `ESTIMATED`: нейтрально | `PROPOSAL`: полный контроль |
| Зависимости в Cargo.lock | `SOURCE_ANALYSIS`: сегодня rayon/crossbeam отсутствуют (09 §2) — любая опция добавляет зависимость | то же | `PROPOSAL`: без новых зависимостей |
| Совместимость с Rapier parallel | `ESTIMATED`: риск двух пулов и двойного бюджета потоков | `ESTIMATED`: тот же риск при включении Rapier parallel | `ESTIMATED`: тот же риск, но проще unify |
| ALC/CLR owner-thread affinity | `SOURCE_ANALYSIS`: вызовы managed только с owner (`production.rs:227-235`) — пул не должен их делать | то же | то же |
| Наблюдаемость per-task | `ESTIMATED`: встроенных точек мало | `ESTIMATED`: надо добавлять | `PROPOSAL`: точки встраиваются в executor |

`PROPOSAL` Рекомендуемый процесс: скрыть бэкенд за трейтом `SchedulerBackend`, реализовать два-три прототипа, измерить не «максимальный TPS», а корректность порядка, стоимость task dispatch, queue latency и стабильность при overload; выбрать по результатам. До измерений выбор остаётся открытым.

### 3.9 Схема интеграции в цикл (PROPOSAL, не текущий код)

```
owner thread (существующий run loop):
  1. P0: console/query/config/key updates -> InputSnapshot
  2. P0: driver.poll_receive -> event FIFO (без разбора)
  3. P0: разбор событий и plugin dispatch (owner-only)
  4. build DAG(tick) из объявленных ReadSet/WriteSet + epoch snapshots
  5. schedule P1/P2 на пул; owner продолжает P0-работу
  6. BARRIER: ждать mandatory tasks, забрать outbox'ы в стабильном порядке
  7. P0: collision arrival / physics epoch publish / door & chamber sync
  8. P0: gameplay critical path, damage/kill, flush_door_ops
  9. BARRIER: commit optional outbox'ов, degrade по результатам контроллера
 10. P0: driver.poll_send с WorldSnapshot(e)
 11. controller: обновить EMA/гистерезис, выбрать режим на следующий тик
```

`PROPOSAL` Порядок шагов 1-3, 7-8 и 10 сохраняет `SOURCE_ANALYSIS` pipeline из 10 §2/§5. Шаги 4-6 и 9 — новые.

---

## 4. Адаптивный контроллер (PROPOSAL)

### 4.1 Входы

| Вход (PLACEHOLDER) | Источник / смысл | Статус источника |
|---|---|---|
| `scheduler.idle_time` | доля времени простоя воркеров; сигнал «ёмкости больше, чем работы» | `PROPOSAL` метрика; базовое состояние сейчас `NOT_MEASURED` |
| `scheduler.task_duration_ema{task_id}` | EMA длительности задачи; используется и для приоритета, и для гранулярности | `PROPOSAL` |
| `scheduler.queue_depth{lane}`, `scheduler.queue_wait{lane}` | глубина и время ожидания в deque/injection; индикатор перегрузки | `PROPOSAL` |
| `scheduler.lock_wait{lock_id}` | contention на существующих peripheral mutex’ах (`LoggerInner.outputs`, `FeedSubscriptions`, `CONSOLE_FEED`) | `SOURCE_ANALYSIS` locks: 09 §4; замеры `NOT_MEASURED` |
| `scheduler.tick_duration`, `scheduler.deadline_misses` | длительность кадра и пропуски `send_rate`/gameplay/fixed auth дедлайнов | `SOURCE_ANALYSIS` часов: 01 §4; `PROPOSAL` метрики |
| `scheduler.sync_cost` | время барьеров, построения DAG, commit outbox’ов | `PROPOSAL` |
| `scheduler.gc_pause` | паузы CLR GC / managed allocations | `ESTIMATED`; точный источник данных требует проверки, `NOT_MEASURED` |
| `plugin.time_ms{plugin_id,phase}` | время prepare/dispatch/commit плагинов | `SOURCE_ANALYSIS` необходимость: 07 §10.11; метрики нет |
| `scheduler.degrade_level`, `scheduler.mode` | текущее состояние самой системы обратной связи | `PROPOSAL` |

`PROPOSAL` Все входы снимаются в atomics/histograms через уже существующий `Metrics` (08 §«Метрики и экспорт»); детальные гистограммы — opt-in, минимальные счётчики — всегда доступны внутри процесса. Стоимость самих датчиков — `ESTIMATED`, не измерена.

### 4.2 Выходы и защита от осцилляций

`PROPOSAL` Контроллер управляет: активным числом воркеров в пределах уже созданного пула, порогом дробления задач, весами lanes, лимитом optional-задач на тик, уровнем деградации.

`PROPOSAL` Правила устойчивости:

- Решение принимается не каждый тик, а по окну/периоду; между решениями — cooldown.
- Вход в состояние «уменьшить/увеличить» и выход из него имеют разные пороги (hysteresis).
- За одно решение изменяется не более одного actuator и не более чем на один шаг.
- Любое изменение имеет минимальное время жизни; повторное изменение до истечения cooldown запрещено.
- При росте `deadline_misses` приоритет имеет уменьшение optional-нагрузки, а не увеличение числа воркеров до 100% CPU.
- При росте `sync_cost` контроллер укрупняет задачи, а не дробит их.
- При росте `lock_wait` контроллер не поднимает число воркеров: это сигнал периферийного contention, а не нехватки вычислительных потоков.
- `ESTIMATED` Без hysteresis и cooldown система будет переключаться на границе порога и ухудшать p99; численные пороги и шаги настраиваются владельцем после снятия baseline — `NOT_MEASURED`.

### 4.3 Режимы

- `PROPOSAL` `Auto` — контроллер активен, все actuator’ы доступны.
- `PROPOSAL` `Manual` — оператор задаёт активный пул, гранулярность и уровень деградации; контроллер только публикует метрики и рекомендации.
- `PROPOSAL` `SingleThread` — пул не используется, все задачи исполняются в потоке-владельце в текущем порядке (01 §2; 10 §5). Режим служит аварийным fallback’ом и эталоном A/B.
- `PROPOSAL` Переключение режимов не меняет wire-формат и не вызывает пересоздание потоков; переход в `SingleThread` паркует воркеров, но не завершает их.

---

## 5. Предотвращение oversubscription и голодания (PROPOSAL)

### 5.1 Бюджет потоков

- `PROPOSAL` Единый бюджет: активные Rust-воркеры + уже существующие peripheral threads + оценочные CLR-потоки + зарезервированный headroom ОС. Сумма не должна превышать детективную ёмкость, полученную в 3.1.
- `PROPOSAL` Никакой привязки подсистем к ядрам: affinity используется только как вход для подсчёта, но `Session`, `Rapier`, `CLR`, `network` не закрепляются за конкретными core id.
- `PROPOSAL` Сеть остаётся в потоке-владельце; `poll_receive`/`poll_send` не переносятся в воркеры без отдельного изменения модели владения и отдельного oracle-теста.

### 5.2 Rapier

- `SOURCE_ANALYSIS` Rapier сегодня однопоточный (09 §1-§2). `PROPOSAL` Сначала распараллеливать вокруг него через snapshot/epoch (3.7), не включая `parallel`.
- `PROPOSAL` Если в будущем включается Rapier parallel, он использует собственный пул; тогда требуется либо unify с `SchedulerBackend`, либо явный вычет его потоков из бюджета 5.1. Запуск двух независимых пулов без общего бюджета — `ESTIMATED` риск oversubscription.
- `PROPOSAL` Запросы physics из tasks работают только с зафиксированной эпохой; writer не может обновлять bodies, пока читатели этой эпохи не завершились.

### 5.3 CLR / SLForge

- `SOURCE_ANALYSIS` `Host.owner: ThreadId` и `PluginManager.CheckThread()` ограничивают вызовы Rust→C# потоком-владельцем (`production.rs:227-235`; 07 §8.1). `GameApiContext` не имеет проверки потока на пути CLR→Rust (`slforge.rs:91-107`; 09 §6).
- `PROPOSAL` Ни один Rust-воркер не вызывает managed code, Game API, `ServiceCallFn` или `ServiceDrainFn`. Результаты задач, требующие плагина, возвращаются владельцу как `PluginRequest` и dispatchятся им на его потоке.
- `PROPOSAL` Время плагина и GC-паузы учитываются как входы контроллера; барьеры не удерживаются во время синхронного `BeforeDamage`.
- `SOURCE_ANALYSIS` In-process C# нельзя принудительно прервать; таймаута в коде нет (`07 §9.3`, §10.10). `PROPOSAL` Cooperative deadline в proposal-based EventContext — отдельное решение, не часть планировщика.

### 5.4 Starvation и дедлоки

- `PROPOSAL` Mandatory lane имеет зарезервированную ёмкость воркеров; optional не может её занять.
- `PROPOSAL` Aging повышает приоритет долго ожидающих optional-задач, но не выше mandatory при дедлайн-пропусках.
- `PROPOSAL` Per-connection задачи auth/cosmetic упорядочиваются стабильным id, чтобы одно соединение не могло монополизировать lane.
- `PROPOSAL` Запрещены вложенные ожидания: задача не ждёт barrier, barrier не ждёт задачу, удерживающую CLR window или peripheral mutex.
- `PROPOSAL` Bounded outbox’ы: при переполнении optional outbox задание coalesce/drop; mandatory outbox блокирует только свою задачу, но не весь пул.

---

## 6. Политика перегрузки (PROPOSAL)

- `PROPOSAL` Уровни: `Normal` → `Degraded` → `Emergency`. Переход вниз по деградации быстрый, восстановление — медленнее и с cooldown, чтобы не было oscillations.
- `PROPOSAL` Триггеры: рост `tick_duration`/`deadline_misses`, рост `queue_wait`, рост `sync_cost`, рост `plugin.time_ms`/GC, истощение headroom.

**Деградировать в первую очередь (optional):**

- `PROPOSAL` read-only zone cache refresh и прочие вычисления, результат которых можно переиспользовать прошлую эпоху;
- `PROPOSAL` cosmetic/stats/radio SyncVars с coalescing по получателю;
- `PROPOSAL` фоновую подготовку entity states для соединений без срочной отправки;
- `PROPOSAL` SCP-таймеры без damage и прочие P1-задачи без wire-эффекта в этом тике;
- `PROPOSAL` частоту опроса mtime конфигов, рендер Prometheus, форматирование Query feed и некритичных логов — с сохранением `SOURCE_ANALYSIS` границы drop-on-full из 09 §5;
- `PROPOSAL` prefetch/теплые кэши и любые задачи, не влияющие на текущий gameplay tick.

**Сохранять обязательно (mandatory):**

- `PROPOSAL` net receive/send, валидацию входящих сообщений и disconnect при `false` (10 §3);
- `PROPOSAL` auth fixed substeps и их дедлайн;
- `PROPOSAL` event drain, `deal_damage`/`kill`, movement/hitbox, door state, flush door ops и публикацию physics epoch;
- `PROPOSAL` replication commit и снятие dirty bits в точке `poll_send`;
- `PROPOSAL` plugin dispatch на owner thread, если SLForge включён;
- `PROPOSAL` admin-команды, влияющие на раунд/безопасность; остальные команды могут быть отложены, но не потеряны без явной политики.

- `PROPOSAL` В `Emergency` контроллер переводит систему в `SingleThread`, сбрасывает optional-очереди и пишет диагностику. Новых причин disconnect для клиентов планировщик не вводит.
- `PROPOSAL` перегрузка не решается «догоном» пропущенных send tick: квантование времени в `server.rs:547-551` сегодня уже пропускает их, и это поведение сохраняется (01 §7, п. 10).

---

## 7. Требуемая инструментация (PLACEHOLDER)

`SOURCE_ANALYSIS` База уже есть: probes `Frame`, `NetPoll`, `Events`, `GameTick`, `NetSend`, `RoundBuild` (08, п. 2), но режим по умолчанию выключен (08, п. 1). `PROPOSAL` Расширить `crates/sl-metrics` и точки в `main.rs`; все имена ниже — Placeholder, не существующие метрики.

| PLACEHOLDER имя | Тип | Назначение |
|---|---|---|
| `scheduler.mode` | gauge | текущий режим `Auto`/`Manual`/`SingleThread` |
| `scheduler.workers.target`, `scheduler.workers.active` | gauge | активная квота и реально работающие воркеры |
| `scheduler.queue.depth{lane}`, `scheduler.queue.wait_ms{lane}` | gauge/histogram | глубина и latency очередей |
| `scheduler.task.duration_ms{task_class}` | histogram | EMA-вход и атрибуция p99 по классу задачи |
| `scheduler.task.stolen`, `scheduler.task.deferred`, `scheduler.task.dropped` | counter | work stealing, отложенные/отброшенные задачи |
| `scheduler.barrier.duration_ms`, `scheduler.commit.duration_ms` | histogram | стоимость синхронизации (вход `sync_cost`) |
| `scheduler.idle_time` | gauge/counter | вход контроллера |
| `scheduler.deadline_misses{reason}` | counter | `send_rate`, gameplay, fixed auth |
| `scheduler.lock_wait_ns{lock_id}` | histogram | contention на peripheral mutex’ах |
| `scheduler.degrade_level` | gauge | текущий уровень overload-политики |
| `scheduler.epoch_lag{scope}` | gauge | отставание reader’ов `PhysicsSnapshot` / `WorldSnapshot` |
| `plugin.time_ms{plugin_id,phase}` | histogram | время prepare/dispatch/commit |
| `clr.gc.pause_ms` | histogram | `ESTIMATED`: требуется подтвердить доступность источника |
| `physics.snapshot.build_ms`, `world.snapshot.build_ms` | histogram | стоимость preparation snapshot |

`PROPOSAL` Минимальный always-on слой — atomics без аллокаций; детальные histogram’ы включаются конфигом. Стоимость layer — `ESTIMATED`, замеряется отдельно до сравнения режимов.
`PROPOSAL` Требуется A/B-режим: прогон одного и того же сценария в `Auto` и `SingleThread`, с выводом per-phase timings и проверкой wire-эквивалентности.
`PROPOSAL` Нужны трассировочные span’ы на границах `prepare → schedule → barrier → commit → send`, но выбор бэкенда трассировки (`profiling` уже транзитивно присутствует по 09 §2, либо отдельный crate) — открыт.

---

## 8. Риски, альтернативы, критерии приемки

### 8.1 Риски (PROPOSAL / ESTIMATED)

| Риск | Почему реален | Митигация |
|---|---|---|
| Рассинхрон клиента из-за переупорядочивания | `SOURCE_ANALYSIS` жёсткие порядки 10 §5 и replication barrier | DAG с объявленными set’ами, стабильный commit order, oracle-тесты, `SingleThread` fallback |
| Stale health/role после plugin/damage | `SOURCE_ANALYSIS` flat `REENTRANT_EVENT_ONLY` без depth counter (10 §6.1-§6.2; 07 §10) | plugin dispatch только на owner; proposal/commit; actor-владелец `Health` |
| Выстрел через несинхронную дверь / stale physics | `SOURCE_ANALYSIS` hitreg до flush door ops (10 §6.3, §6.5) | epoch barrier physics/world, запрет reader’ов после epoch retire |
| Урон по зоне прошлого кадра | `SOURCE_ANALYSIS` zone cache до movement (10 §6.4) | zone refresh привязан к `Positions(e)` в DAG |
| Двойной pickup / гонка за `world.destroy` | `SOURCE_ANALYSIS` `start_search` отклоняет второй поиск target (10 §6.6) | централизованный target-владелец, chunk’и только по conn при неизменном target lock |
| Oversubscription Rapier + Rust pool + CLR | `SOURCE_ANALYSIS` Rapier serial сегодня; `ESTIMATED` CLR threads | общий бюджет 5.1, unify или вычет, manual override |
| Провис плагина | `SOURCE_ANALYSIS` таймаута нет, in-process код нельзя прервать (07 §9.3) | time accounting в контроллере, owner-only dispatch, отдельное решение cooperative deadline |
| Накладные расходы мелких задач | `ESTIMATED` queue/commit/dag cost | адаптивная гранулярность, укрупнение при росте `sync_cost` |
| Осцилляции контроллера | `ESTIMATED` обратная связь по тем же метрикам | hysteresis, cooldown, один actuator на решение |
| Ложный sizing из-за cgroup/hybrid/affinity | `NOT_MEASURED` среда неизвестна | требования 3.1 + `Manual`/`SingleThread` fallback |
| Raw-pointer `GameApiContext` | `SOURCE_ANALYSIS` `unsafe impl Send/Sync` (09 §6) | воркеры не получают указатели; переход к typed `EventContext` |

### 8.2 Альтернативы (PROPOSAL)

1. **Не вводить планировщик**, а оптимизировать hot spots на месте: `distribute_positions`, `viewers`, `firearm_contexts`, `collect + sort` в movement, 4 × `serde_json::json!` на игрока, `params.clone()`, `Health` clone (02 §7). Меньше риска для wire-совместимости, не требует новых зависимостей.
2. **Вынести только peripheral работу**: mtime-опрос, рендер метрик, форматирование логов, Query feed — без изменения gameplay DAG. Часть уже вынесена (`Collision world`, key refresh, 01 §3).
3. **Отдельный сетевой поток** с lock-free кольцом вместо выноса gameplay. Требует пересмотра владения `MirrorServer` и порядка `poll_send` (10 §3/§5).
4. **Включить Rapier parallel отдельно** — узкий эксперимент, не заменяющий планировщик; риск второго пула (5.2).
5. **Изоляция плагинов в процесс** с возможностью kill — решение про таймауты (07 §10.10), тяжелее in-process DAG.
6. **Async runtime (tokio/async-std)** — сегодня отсутствует (09 §2); `ESTIMATED` не подходит для детерминированного тика без дополнительного barrier-слоя.

### 8.3 Критерии приемки (PROPOSAL)

`PROPOSAL` Реализация считается готовой только при выполнении всех пунктов; ни один из них не является измеренным выигрышем.

1. **Корректность.** При `Auto` и `SingleThread` oracle-сравнение сценариев из 08 (`join-and-role`, `multi-client-join`, `late-join-reconnect`, `repeated-restart`, `door-damage-restart`, `pickup-drop`, `target-rpc-recipient`) даёт совпадающие wire-дампы и тот же порядок событий.
2. **Детерминизм.** Повторный прогон с теми же seed и input даёт стабильный commit order; зависимость от времени завершения потока отсутствует.
3. **Владение.** Нет `Mutex<Session>`, task’ы не держат `&mut Session`/`&mut World`/`&mut MirrorServer` и не вызывают managed code; CLR-вызовы только с owner thread.
4. **Стабильный пул.** Число OS-потоков воркеров не меняется внутри тика; `spawn` происходит только при старте; `SingleThread` не создаёт task-потоков.
5. **Порядки.** Все барьеры из 1.3 закодированы в DAG и покрыты тестами; P2-задачи включаются только после oracle-подтверждения.
6. **Аварийный путь.** `SingleThread` воспроизводит сегодняшний порядок; `Manual` позволяет зафиксировать конфигурацию без авто-контроллера; деградация optional не ломает mandatory.
7. **Измеримость.** Метрики раздела 7 присутствуют, A/B-режим публикует per-phase timings; контроллер не принимает решения без записанной причины (reason/degrade level).
8. **Регрессии.** Ни p99 кадра, ни дедлайн-пропуски, ни RSS не ухудшаются при равной нагрузке; числовые пороги задаёт владелец после снятия baseline — `NOT_MEASURED`. Требование «стало быстрее» не является критерием до появления измерений.
9. **Инженерные правила репозитория.** `cargo fmt --all`, чистый `cargo clippy --workspace --all-targets`, `cargo test --workspace`, обновление `README.md` и `PLAN.md` в том же изменении. В рамках этого документа эти команды не запускались.

---

## Итог

`PROPOSAL` Предлагается не «распараллелить `Session`», а ввести постоянный пул, snapshot/epoch-барьеры, DAG с объявленными read/write set, per-task outbox’ы и адаптивный контроллер с режимом `SingleThread` в качестве эталона.
`ESTIMATED` Выбор между Rayon, crossbeam и минимальным executor’ом остаётся открытым до прототипов и измерений; никакой выигрыш не утверждается.
`NOT_MEASURED` Все пороги, размер headroom, стоимость barrier/тасок, число CLR-потоков и эффект на p99 требуют отдельных замеров на эталонном стенде.
