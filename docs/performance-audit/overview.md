# SLRusted: глобальный аудит производительности и адаптивной многопоточной архитектуры

**Режим:** статический аудит + практическая фаза после одобрения владельцем. Статические выводы
получены чтением исходников; 29.11.2026 запускались in-process-бенчмарки и offline-прогоны
`sl-bot`. Реальные игровые клиенты, ETW/WPR, dotnet-trace/GC, production auth и SLForge-нагрузка
по-прежнему не измерялись.

Все выводы помечены `SOURCE_ANALYSIS` (факт из исходника), `ESTIMATED` (логический вывод без
измерения), `MEASURED (this audit)` (новое число с raw-файлами), `NOT_MEASURED` (числа нет),
`PROPOSAL` (проект, не реализация). Полные результаты — `raw/measurements-2026-11-29.md`.

**Снимок кода:** ветка `integration/qa-round2-slforge`, HEAD `7b7b7ac75acab46cc18ecc2f01748e95fd204ebd`
(28.11.2026), перепривязан к окончательному HEAD `5681b75e9f65bc92a278a72acc3c91cbc0de633b`.
Между снимком и окончательным HEAD изменились только документальные файлы (`PLAN.md`, `README.md`,
`STATUS.md`, `docs/qa-round2-slforge-integrated.md`, `docs/slforge-sanitized-commit-map.txt`);
Rust-код не менялся, поэтому все статические выводы остаются действительными. Практическая фаза
выполнялась на research-ветке `research/performance-multicore-audit` (HEAD `ed2a287`) и меняла
только документацию и raw-отчёты, не production-код.
MCP Codebase Memory не предоставил ресурсов; все выводы проверены прямым чтением исходников.

---

## 1. Текущая архитектура сервера

### 1.1 Фактическая структура

**SOURCE_ANALYSIS.** Сервер — один процесс, один процессорный поток для всей игровой логики:

- Точка входа `main()` → `run()` (`crates/slrusted/src/main.rs:1311-1316`, `1963-3860`).
- `Session` — центральный «god object» с большим числом полей (`crates/sl-game/src/session.rs:338-656`),
  владеет почти всей мутабельной игровой логикой; `World` (`crates/sl-net/src/world.rs`) — сетевые
  объекты, `MirrorServer` — события и очереди, `UdpHost` — транспорт.
- Вся gameplay-работа идёт последовательно в одном `loop` (`main.rs:2379-3858`) через общие
  `&mut Session`, `&mut World`, `&mut MirrorServer`. `thread::spawn` в gameplay-пути нет.
- **ECS отсутствует.** `Session` — это структурированный, но монолитный набор полей и методов;
  Bevy не используется. Компонентная модель есть только в сетевом слое (`Component`, `SyncVar`,
  `SyncList` в `mirror-proto`/`sl-net`), а не как игровая ECS.
- **Глобального `Mutex<Session>` нет** и не нужно: состояние принадлежит одному потоку.
  Единственные блокировки — периферия: `LoggerInner.outputs`, `CONSOLE_FEED`,
  `QueryServer.subscriptions`, `TcpConsole` receiver, `HOST_INIT` (см. `threading-audit.md`).

**SOURCE_ANALYSIS.** Потоки работающего сервера (подробности в `threading-audit.md`):

| Поток | Роль | Ссылка |
|---|---|---|
| `main` | симуляция, UDP,Mirror, admin, метрики, рестарты | `main.rs:1963`, `2379` |
| `Collision world` | однократная фоновая сборка `PhysicsWorld` на старте/рестарте | `main.rs:181-252`, `1912-1921` |
| `Central Server key refresh` | HTTPS-ключ каждые 360 с | `main.rs:1255-1309` |
| `Server console input` / LocalAdmin reader+writer | commands и логи | `sl-console/src/console.rs:271-287`, `tcp_console.rs:238-246` |
| `Query server` | TCP Query, фиды, AES | `sl-console/src/query.rs:618-620`, `921-963` |
| `metrics endpoint` | loopback Prometheus | `sl-metrics/src/http.rs:21-45` |
| CoreCLR (ESTIMATED) | GC/JIT/thread pool при `slforge.enabled` | `production.rs:138-225` |

UDP-потока нет: `UdpHost::poll` вызывается игровым циклом (`litenet/src/udp.rs:42-54`).
Rapier подключён без `parallel` (`crates/sl-physics/Cargo.toml:14`, `Cargo.lock`); `rayon`,
`crossbeam`, `tokio`, `parking_lot` в workspace отсутствуют.

### 1.2 Реальный игровой цикл и частоты

**SOURCE_ANALYSIS.** Упрощённый порядок одной итерации (`main.rs:2379-3858`):

1. key updates, console/query команды, проверка mtime конфигов, hot reload;
2. `driver.poll_receive` —UDP до `WouldBlock`, Mirror `on_data`, очередь `ServerEvent`;
3. полный разбор `mirror.poll_event()` (30+ хендлеров) — мутации `Session/World/Doors`;
4. `driver.poll_send` → `MirrorServer::broadcast` → `World::entity_states`;
5. idle/симуляционное время, `auth.fixed_update` с фиксированным `0.02` с;
6. `players.update`, `doors.update`, SCP-914, map-таймеры;
7. приём `CollisionWorld` из канала, синхронизация дверей/локеров/физики;
8. два прохода `doors.take_changed`, `Session::update_with_doors`, `flush_door_ops_with`;
9. post-tick admin/logs/metrics, `sleep(1 ms)` или `sleep(20 ms)` в idle.

**SOURCE_ANALYSIS.** Частоты заданы независимо: сон цикла 1 мс (20 мс в idle), gameplay gate
`1 / tickrate` (`idle.rs:166-181`), send rate из `network.tickrate` (`server.rs:547-551`),
auth fixed 50 Гц (`auth.rs:42-43`), idle-масштаб времени ×0.01 (`idle.rs:27-33`).
**ESTIMATED/NOT_MEASURED.** Эффективные частоты при нагрузке не измерялись; `send_rate > 50`
в idle ограничен 20 мс сном; догоняющие auth-шаги не имеют лимита.

### 1.3 Критический путь тика

**SOURCE_ANALYSIS.** Жёсткие барьеры (подробнее `system-dependencies.md`):

- приход `PhysicsWorld` → синхронизация панелей → movement sweeps → hitbox motion;
- `effects.advance` → effect ticks/holsters;
- firearms/hitreg → `pending_door_ops` → flush **после** `update_with_doors`;
- `poll_send` выполняется **до** gameplay-мутаций, поэтому изменения уходят в следующей итерации;
- `deal_damage` dispatch’ит `BeforeDamage` на копии `Health` до записи (`session.rs:6509`, `6644-6649`, `6737/6743`).

Порядок напрямую связан с совместимостью с C# 14.2.9; менять его нельзя без oracle-сравнения.

---

## 2. Полная таблица вычислительных затрат

Файлы: `system-cost-table.md` и `system-cost-table.csv` — 30 обязательных колонок, 89 строк,
охватывают main loop, транспорт, Mirror, игровые системы, физику, SLForge, инфраструктуру.

**Важно.** После практической фазы несколько строк таблицы получили прямые in-process/bot
измерения (`World::entity_states`, `Session::update_with_doors` через probe `game_tick`,
`NetDriver::poll_send`, `Dynamics::advance`, главный цикл через `sl-bot`). Остальные числовые
колонки остаются `—`; per-thread CPU, alloc/sec, bytes/sec, копирования, real clients и SLForge
не измерялись. p50/p95/p99 из `sl-metrics`/`sl-bot` — верхние границы корзин; p95/p99
`physics_bench` — percentile по сэмплам. Inclusive-времена не суммируются. Подробности —
`system-cost-table.md` и `raw/measurements-2026-11-29.md` §8.

---

## 3. TOP-20 наиболее дорогих операций

**честный ответ:** измеренного `TOP-20` по единому live-профилю по-прежнему **не существует**:
ETW/WPR, real clients и SLForge не профилировались. Ниже — **TOP-20 статических кандидатов**
(`SOURCE_ANALYSIS`/`ESTIMATED`), ранжированных по логическому влиянию и частоте вызова из кода.
Порядок не является измеренным рейтингом. После практической фазы строки 1, 2 и 11 получили
частичные in-process значения; остальные строки остаются `NOT_MEASURED` как изолированные
кандидаты. Эти числа не переставляют рейтинг и не заменяют live-профиль.

| # | Кандидат | Файл:строка | Почему под подозрением | Статус стоимости |
|---:|---|---|---|---|
| 1 | `World::entity_states` — сериализация всех объектов и клон payload на соединение | `sl-net/src/world.rs:310-347` | `objects × connections` каждый send tick | PARTIAL: `MEASURED (this audit)` in-process `replication_bench`: 450/1 clean 1,2–1,3 µs/tick; 950/40 clean 47,2–49,9 µs/tick |
| 2 | `Session::update_with_doors` | `sl-game/src/session.rs:4708-4900` | ~40 подсистем за gameplay-тик | PARTIAL: `MEASURED (this audit)` probe `game_tick` in-process: 10p 86,1–90,1 µs; doors 20p 448,3–480,5 µs; 40p/500pk 1731,9–1832,6 µs |
| 3 | `Session::distribute_positions` | `session.rs:4904-4943` | обход observers на игрока, ESTIMATED O(N²) | NOT_MEASURED |
| 4 | `Host::receive` — `Packet(data.to_vec())` | `litenet/src/host.rs:627-637` | копия каждой датаграммы | NOT_MEASURED |
| 5 | `Message::decode` — 16 проверок id + payload копии | `mirror-proto/src/messages.rs:186-271` | на каждое входящее сообщение | NOT_MEASURED |
| 6 | `firearm_contexts` — полная пересборка | `session.rs:4800-4806` | все игроки каждый тик | NOT_MEASURED |
| 7 | `update_movement` — collect+sort и 4 `serde_json::json!` на игрока | `session/movement.rs:313-317`, `371-394` | сразу sort и аллокации строк | NOT_MEASURED |
| 8 | `auth.fixed_update` — догоняющий `while` без лимита | `main.rs:3511-3514` | 50 Гц независимо от тикрейта | NOT_MEASURED |
| 9 | `build_round` синхронно на game loop | `main.rs:1379-1929` | UDP socket уже привязан, клиенты могут таймаутиться | NOT_MEASURED |
| 10 | `config_file_mtimes` — `fs::metadata` каждую итерацию | `main.rs:624-637`, `2480-2485` | системные вызовы в hot path | NOT_MEASURED |
| 11 | `Dynamics::advance` + дублирование query-BVH и Rapier | `sl-physics/src/dynamics.rs:1068-1164`, `session.rs:1191-1257` | две синхронизации геометрии | PARTIAL: `MEASURED (this audit)` `physics_bench` hybrid: 500 moving mean 2362,6–2603,3 µs; 100 legacy sweeps mean 536,3–552,4 µs |
| 12 | movement/grounding sphere casts | `session/movement.rs` | несколько cast’ов на игрока за тик | NOT_MEASURED |
| 13 | `viewers()`/`*_targets()` — `Vec` на каждого SCP | `session.rs:5728-5768` | аллокации каждый тик | NOT_MEASURED |
| 14 | `sync_door_physics` — sort/dedup id | `session.rs:1225-1227` | каждый кадр | NOT_MEASURED |
| 15 | decontamination — обход зон с raycast fallback | `session/decontamination.rs:166-181` | до movement, по всем живым | NOT_MEASURED |
| 16 | `BeforeDamage`: FFI + sort `Ids` + event-объекты | `production.rs:295-329`, `PluginManager.cs:146-165` | на каждую попытку урона | NOT_MEASURED |
| 17 | `SlForgeNative.Invoke` — 4096-байтный буфер и всегда `DrainEvents` | `Services.cs:47-115` |managed-аллокации на серверном потоке | NOT_MEASURED |
| 18 | `ready_clients`/SSS — `String`/`HashMap` каждый тик | `main.rs:3609-3624` | копирование строк | NOT_MEASURED |
| 19 | логирование: форматирование + mpsc под mutex | `sl-console/src/console.rs:68-71` | общий замок всех потоков | NOT_MEASURED |
| 20 | `Instant::now()` на датаграмму, нет receive budget | `litenet/src/udp.rs:43-51` | syscalls и неограниченный Drain | NOT_MEASURED |

**Как получить настоящий TOP-20:** выполнить недостающие шаги — ETW/WPR + dotnet-trace,
real-client нагрузку, SLForge on/off и отдельный overhead-прогон метрик. Встроенные
`Probe::{NetPoll, NetSend, Events, GameTick, RoundBuild}` (`main.rs:2573`, `3376`, `3379`,
`3455`, `3648`) и `physics-profiler` уже дали частичные in-process/bot данные; план — в
`cpu-profile.md`, результаты — в `raw/measurements-2026-11-29.md`.

---

## 4. Основные источники бесполезных вычислений

**SOURCE_ANALYSIS/ESTIMATED.** Список проверен по коду, стоимость не измерена:

1. Сериализация всех сетевых объектов и клон payload для каждого соединения, включая неизменившиеся
   (`world.rs:310-347`). Dirty bit есть, но проход по объектам остаётся.
2. Пересборка производных структур каждый тик: `firearm_contexts`, `players`+sort в movement,
   `Vec<&mut dyn Component>` в `components_mut()`, `Vec` observerviewers.
3. Повторные `fs::metadata` конфигов каждую итерацию при уже существующем debounce 400 мс.
4. Пустой `EventBus::dispatch` при выключенном SLForge — HashMap-lookup на каждое нанесение урона.
5. Сортировка ID плагинов и аллокация event-объектов на каждое C#-событие.
6. Повторные room/zone raycast-фолбэки для деконтаминации и warhead до movement.
7. Обновление физики дверей/локеров/вертолёта даже без изменения анимации.
8. Таймеры, опрашиваемые каждый тик вместо deadline-планировщика.
9. `ready_clients` и SSS-права пересчитываются для всех подключённых каждый gameplay-тик.
10. Частые логи/фиды Query, которые дропаются при переполнении (`sync_channel(1024)`).

Подробный инвентарь и Proposal — в `event-driven-runtime-design.md`.

---

## 5. Реальные ограничения многопоточности

1. **Один владелец состояния.** `Session`, `World`, `MirrorServer` требуют `&mut` и не имеют
   snapshot/epoch-инфраструктуры. Никакого «просто par_iter» без разделения состояния.
2. **Жёсткие барьеры 14.2.9.** collision→door→movement→hitbox, effects→ticks, firearms→flush,
   replication barrier — см. `system-dependencies.md`.
3. **Нет готового task runtime.** Нет rayon/crossbeam; Rapier однопоточен; CLR имеет потоковую
   аффинность `owner: ThreadId`.
4. **Unsafe FFI.** `GameApiContext` хранит raw pointers и имеет `unsafe impl Send + Sync`
   (`slrusted/src/slforge.rs:24-38`); проверки потока нет на путях CLR→Rust (`service_call`,
   `GameApi`). Распараллеливание без исправления = гонка/UB.
5. **Реентерабельность.** `REENTRANT_EVENT_ONLY` — плоский флаг без depth counter; вложенный
   event может оставить stale `health`/`role`.
6. **Конфликтующие операции.** Одна цель урона, один pickup, закрывающаяся дверь, смена роли,
   удаление сущности во время запроса — требуют детерминированного порядка.
7. **Production-плагины.** EXILED/LabAPI и AnacondaFullRP предполагают последовательный dispatch
   и прямое изменение игрового состояния; потокобезопасность не предполагается.

---

## 6. Граф зависимостей систем

Полный Mermaid-граф и таблица read/write set — в `system-dependencies.md`. Кратко:

```
console/query/config → UDP receive → Mirror events (+ plugin events) → send barrier
      → auth fixed → players/doors/SCP914 → [collision arrival barrier]
      → door changed pass0/1 → Session::update_with_doors
          → effects → dynamics → firearms/hitreg → door/locker physics
          → movement → hitbox motion → abilities/round → flush door ops
      → post-tick/logs/metrics
```

Ключевой барьер: `poll_send` выполняется до gameplay, поэтому сетевое состояние опаздывает
на одну итерацию — это текущая семантика, её нужно сохранить при любом multi-rate redesign.

---

## 7. Предлагаемая архитектура Adaptive Multicore Runtime

**PROPOSAL, не реализация.** Подробности — `adaptive-scheduler-design.md`.

- Постоянный worker pool, размер от `available_parallelism` с учётом quotas/SMT/hybrid;
  **никакого закрепления подсистем за ядрами** и создания потоков каждый тик.
- Work-stealing + dependency-aware DAG: системы объявляют read/write set; готовые задачи
  планируются на свободные workers; критический путь имеет приоритет.
- Общий мутабельный доступ заменяется snapshot/epoch и per-task outbox; финальный commit —
  на выделенном game-thread/фазы.
- Адаптивный контроллер: EMA длительности задач, idle workers, queue depth/latency, lock
  contention, tick deadline misses, GC pauses, plugin time; hysteresis + rate limit + cooldown.
  Режимы `Auto`, `Manual`, `SingleThread`.
- Перегрузка: сначала ограничивается необязательная фоновая работа (metric rendering,
  cosmetics, config watcher), обязательные игровые операции не урезаются.
- Выбор Rayon/crossbeam/минимального executor пока открыт: критерии — совместимость с Radier
  parallel, стоимость dispatch, control over starvation, измеримость.

**Ни одно ускорение не заявлено как измеренное.**

---

## 8. Предлагаемая Multi-Rate Runtime модель

**PROPOSAL.** Подробности — `multirate-runtime-design.md`.

- Единая монотонная шкала; у систем независимые частоты и свои фазы; стабильные fixed timestep
  только где нужно; команды — в разрешённых фазах; таймеры — по deadline.
- 255 TPS — **исследовательская цель ONLY**, не требование и не доказанный показатель.
  Это не «все системы 255 раз в секунду».
- Движение/стрельба — кандидаты на высокую частоту; физика пока привязана к gameplay-тику;
  генераторы/таймеры — реже; репликация — по ограничениям клиента 14.2.9.
- Запреты: менять физический timestep посередине раунда, использовать устаревшие коллайдеры/
  хитбоксы, ломать wire-протокол. Каждый переход частоты требует oracle + client verification.

---

## 9. Event-Driven Execution и Dirty Tracking

**PROPOSAL.** Подробности — `event-driven-runtime-design.md`.

- Уже есть: equality-check в `SyncVars::set`, `SyncList::reset_bytes`, `tick_cache` в `World`,
  change set `Doors::take_changed`, sleep/wake в Rapier, idle-mode gate, generation счетчики игроков.
- Предлагается: dirty flags + generation counters на сущность/компонент, active entity sets,
  инкрементальная репликация с кэшем по observer set, deadline scheduler вместо polling,
  пространственная инвалидация через комнаты/BVH, быстрый пустой тик.
- Корректность: не использовать stale colliders, явно инвалидировать physics при смене roles/
  teleport/door state, сохранять порядок flush относительно damage и replication.

---

## 10. Безопасная многопоточная модель SLForge

**PROPOSAL.** Подробности — `slforge-threading-contract.md`, `slforge-profile.md`.

- Сохраняем: in-process CLR, прямой FFI, один авторитетный мир, C# как основной язык плагинов,
  Sequential-семантику для EXILED/LabAPI-совместимых плагинов.
- Три модели: **Sequential** (по умолчанию, детерминированный порядок), **Parallel** (только
  явно потокобезопасные системы с read/write deconstruction), **Background** (I/O/БД/тяжёлые
  вычисления с применением результата в безопасной точке).
- `BeforeDamage`: `EventContext` с фазами prepare/dispatch/commit; плагин возвращает proposal
  (delta/absolute/cancel), Rust детерминированноmerge’ит по priority/ID; сохраняем cancel и
  синхронное изменение; depth counter вместо плоского флага.
- Никакого глобального `Mutex<Session>`, никаких повторных `&mut`, никаких IPC/очередей команд
  на каждый FFI-вызов, generational handles с bump для объектов и epoch для unload.
- **Сейчас найдено расхождение:** README.md:50 обещает таймаут `BeforeDamage`, но в коде его нет
  (`production.rs:295-329`, `PluginManager.cs:146-165`). Необходимо исправить документацию.

---

## 11. Поэтапный план реализации

См. `optimization-roadmap.md`. Коротко:

| Фаза | Содержание | Главный критерий приёмки |
|---|---|---|
| 0 | Instrumentation и baseline (без изменения семантики) | воспроизводимые measurements + нулевой delta в behavior-тестах |
| 1 | Устранение бесполезной работы на месте (dirty/caches/deadline) | дельта такта по profiling + oracle == baseline |
| 2 | Split & snapshot: outbox, read-only snapshot, channel-доступ | нет изменений в тестах порядка и конфигурации |
| 3 | Worker pool + DAG для P1-задач, adaptive controller | no starvation, no oversubscription, p99 не хуже baseline |
| 4 | Multi-rate фазы с сохранением barriers | differential tests на 14.2.9 oracle и клиенте |
| 5 | SLForge Parallel/Background контракт | вызовы плагинов из фона не попадают в игровой мир |
| 6 | knobs Auto/Manual/SingleThread + production soak | стабильность при 1/10/20/50 игроках |

**Масштабная переработка production-кода не начинается до утверждения этого аудита владельцем.**

---

## 12. Критерии приёмки каждого этапа

- Измерения: один и тот же seed/конфиг/HEAD, минимум 3 прогретых прогона, фиксация p50/p95/p99
  и CPU time всех потоков, отдельная оценка накладных расходов instrumentation.
- Корректность: oracle-дампы 14.2.9, существующие workspace-тесты,UDP-тесты с реальными
  сообщениями, отсутствие cliente-видимых расхождений.
- Многопоточность: детерминированный порядок при одинаковом входе, отсутствие гонок в
  `GameApiContext`, отсутствие deadlock при unload плагина.
- Производство: отсутствие роста RSS/очередей на soak-прогоне, отсутствие ACL/oversubscription.

---

## 13. Риски и альтернативы

| Риск | Альтернатива |
|---|---|
| Дirty tracking изменит порядок отправки → client desync | сначала только внутри mirror-proto, с oracle-сравнением |
| Parallel Rapier изменит контактный порядок | остаться на однопоточном Rapier доproof |
| CLR-потоки вызовут Game API | Sequential по умолчанию, проверка потока в каждой точке входа |
| 255 TPS ухудшит p99 из-за синхронизации | адаптивно снижать до стабильного тикрейта |
| Декомпозиция Session создаст много timestamp-копий | snapshot по фазам, а не на каждую задачу |
| Отсутствие реальных клиентских нагрузок | честно помечать сценарии как NOT_MEASURED |

---

## 14. Все непроверенные assumptions

1. `ESTIMATED` — реальная частота gameplay-тика при нагрузке равна `1/tickrate` (не измерялось).
2. `ESTIMATED` — `entity_states` доминирует в сетевом CPU (структура — SOURCE_ANALYSIS, стоимость — не измерена).
3. `ESTIMATED` — догоняющие auth-шаги создают значимую prolongation тика.
4. `ESTIMATED` — CLR создаёт собственные потоки; их число и стоимость не измерены.
5. `NOT_MEASURED` — стоимость FFI `BeforeDamage` и managed GC pressure.
6. `NOT_MEASURED` — частота dropped feed в Query и рост очереди LocalAdmin.
7. `NOT_MEASURED` — причина роста RSS ~171→210 MiB в документированном 5-минутном прогоне.
8. `UNVERIFIED` — совместимость voice с RELIABLE-каналом (comment в транспорте говорит об unreliable).
9. `UNVERIFIED` — поведение Unity-сервера 14.2.9 при сравнимой нагрузке.
10. `UNVERIFIED` — соответствие proposed multi-rate частот реальным сетевым ограничениям клиента.
11. `UNVERIFIED` — потокобезопасность будущих плагинов AnacondaFullRP и др. (предположение из EXILED-семантики).
12. `NOT_MEASURED` — длительность и пики `build_round` на эталонном seed.
13. `NOT_MEASURED` — эффект включения `physics-profiler` на production тик.
14. `UNVERIFIED` — поведение Linux-пути SLForge.
15. `ESTIMATED` — что логический TOP-20 совпадает с профилировочным; этого нет без измерений.

---

## 15. Git HEAD и результаты измерений

- HEAD снимка статического анализа: `7b7b7ac75acab46cc18ecc2f01748e95fd204ebd`.
- Окончательный HEAD аудита: `5681b75e9f65bc92a278a72acc3c91cbc0de633b`
  (ветка `integration/qa-round2-slforge`, совпадает с `origin/integration/qa-round2-slforge`).
- Разница между HEAD — только документация; Rust-код идентичен.
- Практическая фаза выполнялась на research-ветке `research/performance-multicore-audit` (HEAD
  `ed2a287`) после одобрения владельцем; production-код не менялся.
- **Частичные новые измерения получены.** in-process-бенчмарки и offline-прогоны `sl-bot` дали
  тайминги репликации, gameplay-тика, физики и upper bounds метрик; полные результаты и ограничения —
  `raw/measurements-2026-11-29.md`. Задокументированные ранее наблюдения (`STATUS.md:36-41`) не
  воспроизведены и не смешаны с новыми числами.
- Live-профиль с реальными клиентами, SLForge, ETW/WPR и GC по-прежнему отсутствует; численное
  превосходство над Unity-сервером не заявляется.
