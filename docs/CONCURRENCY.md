# SLRusted Alpha 5 — аудит асинхронности, многопоточности и производительности

**Срез:** `feature/scpsl-15.0-migration` @ `d99c2e763db6bc3880656c25bcc6204095354a8c`, целевая версия 15.0 Public Beta. **Дата аудита:** 12 декабря 2026. **Метод:** 20 независимых READ-ONLY субагентов (архитектура потоков, owner-loop, транспорт, сериализация, репликация, физика, движение, объекты, оружие, урон, SCP, голос, карта, Central, конфиги, память, SLForge C#, SLForge Rust, измерения, корректность) + независимая перепроверка ключевых утверждений координатором по исходникам. Сборки, тесты и бенчмарки в рамках аудита **не запускались**; все численные исторические цифры помечены как исторические и не являются текущими замерами на этом SHA (см. §11, `docs/ARCHITECTURE.md:9`, `STATUS.md:56`).

Параллельные рабочие срезы других агентов не затрагивались и изучались только чтением: `codex/slforge-plugin-api` @ `4bfad9b` (в `D:\SLRusted-alpha3`, с незакоммиченными правками SLForge — не трогались), `feature/alpha5-scp096-scp106-parity` @ `ae7184f`. Этот документ создан в отдельном worktree `concurrency-audit` на базе миграционной ветки; код ядра не изменялся.

**Метки доказательств:** **[ФАКТ]** — прямо по коду на указанном SHA · **[ГИПОТЕЗА]** — вывод/предложение, требующее измерения · **[ИСТОРИЯ]** — замер на другом SHA/железе/данных, не экстраполируется.

---

## 1. Резюме

1. **Настоящего async I/O в проекте нет вообще.** Ни `async/await`, ни tokio/mio в production-путях (`slrusted`, `sl-net`, `litenet`, `sl-game`, `sl-physics`, `sl-auth` — grep пуст). Вся «асинхронность» — это OS-потоки + каналы + polling на owner-потоке. Путать эти вещи при планировании нельзя.
2. **Архитектура — один owner-поток + scoped fork-join подготовка.** Вся авторитетная мутация (`Session`, `World`, `MirrorServer`, `PhysicsWorld` mut, эффекты, урон, двери) выполняется только на owner-потоке главного цикла (`crates/slrusted/src/main.rs:2600-4331`). Воркеры получают только read-only снапшоты (`&PhysicsWorld`, disjoint `&mut`-слоты результатов) и **обязательно** возвращают результаты до коммита; owner перепроверяет штампы/поколения и применяет в исходном порядке. Это сильный и корректный контракт, подтверждённый типами (`OwnerToken !Send`, `QueryView`, `PackedStateJob !Sync`).
3. **Параллелизм уже реализован, но по умолчанию полностью выключен.** 9 worker-подготовок (`PACK`, `LOS`, `EXPLOSION`, `CLEARANCE`, `MOTOR_SWEEPS`, `HITBOXES`, `POSITION_PACK`, `VISION_ZONE`, `VISION_LINE`) в `TickRuntime::run_batch` + параллельный Rapier за фичей — всё opt-in: дефолт `RuntimeMode::Sequential`, все пороги 0, `rapier_workers=0` (`crates/sl-config/src/lib.rs:514-525`). Главный резерв — не новые потоки, а измерение порогов и (возможно) снятие ложной серийности между независимыми подготовками при сохранении owner-apply порядка.
4. **Последовательный owner-путь в большинстве мест оправдан** (порядок событий, damage/kill каскады, репликация, физика контактов, плагинные хуки). Параллелить можно только чистые вычисления от снапшотов с детерминированным коммитом.
5. **Подтверждены реальные дефекты периферии** (не ядра): экспериментальный сетевой поток не компилируется (`thread_transport.rs:467-469` — перепроверено координатором), query-команды исполняются по stale snapshot прав без ревалидации, TCP-консоль с безлимитными очередями, detached spawn-ошибки молча теряют подсистемы, двойной синхронный парсинг `colliders.json` при рестарте раунда, terminal-lifecycle SCP-953 не переживает владельца (известный блокер Phase 2).
6. **Измерений для решений о параллелизме не хватает**: нет оконных p50/p95/p99 по препарациям, per-worker CPU (только wall occupancy), queue/barrier перцентилей, start-to-start jitter тика; внутренний `BatchCost` не экспортируется. Без P0-инструментации любые включения параллелизма — вслепую.

---

## 2. Текущая архитектура потоков

### 2.1. Схема потоков (факт)

```
Клиент UDP ──► [Owner main loop] ──► Session/World/Mirror ──► UDP
                  │  poll_receive → события → gameplay(update) → poll_send
                  │
                  ├─► worker-pool (opt-in, scoped fork-join, барьер в тике)
                  │     PACK/LOS/EXPLOSION/CLEARANCE/MOTOR_SWEEPS/HITBOXES/
                  │     POSITION_PACK/VISION_*  ──результаты──► owner commit
                  ├─► Rapier rayon pools (opt-in фича rapier-parallel)
                  ├─► Collision world thread ──mpsc──► owner try_recv (применяет)
                  ├─► Central key thread ──────mpsc──► owner try_recv
                  ├─► Central listing thread ──sync_channel(1)──► owner poll
                  ├─► stdin/console/query threads ──канал──► owner poll/исполнение
                  └─► telemetry/metrics HTTP threads (только чтение снапшотов)
```

Owner loop (`main.rs:2600-4331`) за одну итерацию, всегда в одном порядке: key updates (`try_recv`) → listing effects → console/query команды (SLForge под `OwnerScope`) → config reload (синхронно!) → `poll_receive` → Mirror-события (voice/inventory/SCP/FPC…) → `poll_send` (PACK-подготовка здесь же, **до** gameplay) → auth fixed catch-up → gameplay при `gameplay_due` (`players/doors/map` → `session.update_with_doors_and_los` ~80 подсистем последовательно) → post (preauth tick, gauges, telemetry ≤1/с) → `sleep(1ms / 20ms idle)`.

### 2.2. Таблица потоков

| Поток | Создаётся | Что делает | Применение/ожидание |
|---|---|---|---|
| Owner/main | `main.rs:1361` | Весь авторитетный мир | — |
| Worker pool (≤4 по умолчанию) | `tick_runtime.rs:482-487`, только non-Sequential и ≥2 ядра | Чанки 9 подготовок, disjoint-срезы | Owner ждёт barrier в том же тике (`scope_wait`), недостающее досчитывает сам |
| Rapier pools (`slr-physics-seq/par`) | `sl-physics/.../parallel.rs:181-192`, только фича `rapier-parallel` | Broad/narrow/solver Rapier | Owner синхронно внутри session update |
| Network thread (эксперимент) | `thread_transport.rs:220`, фича `network-thread-experiment` | UDP poll/send, LiteNetLib таймеры | Owner забирает события, применяет preauth-решения. **Сейчас не компилируется (D1)** |
| Collision world | `main.rs:214` на каждый раунд (detached, `JoinHandle` выброшен) | Загрузка коллайдеров, BVH, детект стен | Owner `try_recv` в gameplay-фазе |
| Central key refresh | `main.rs:1289` (detached) | HTTP fetch ключа + кэш tmp+rename | Owner `try_recv` в начале кадра |
| Central listing | `central_listing.rs:75` (detached) | Heartbeat/contact/verify POST | Owner `poll()` эффекты |
| Console stdin / TCP / Query | `sl-console` | Чтение команд, TCP I/O | Owner исполняет; query-команды — по снимку прав (**D2**) |
| Metrics/telemetry HTTP | `sl-metrics`, `sl-telemetry` | Только выдача снапшотов | Игра не трогают |

Жизненный цикл: `TickRuntime` создаётся once до первого раунда и живёт до выхода процесса (на рестарте — только `reset_round()` timeline); явного `shutdown()` нет, работает `Drop` пула. Collision/key/listing потоки — detached без join (см. D3).

---

## 3. Карта исполнения подсистем

Категории: **A** — уже эффективно распараллелено · **B** — async/фоновый I/O уже есть · **C** — последовательно оправдано · **D** — кандидат в параллельные вычисления · **E** — кандидат в фоновый/async I/O · **F** — потенциальная проблема существующей многопоточности · **G** — нужны измерения.

| # | Подсистема | Поток сейчас | Источник запуска | Нагрузка | Очереди | Владелец состояния | Блокировки | Категория | Измерения |
|---|---|---|---|---|---|---|---|---|---|
| 01 | Архитектура потоков / TickRuntime | Owner + opt-in pool | Главный цикл | CPU (подготовки) | Bounded pool queue 16 MiB | Owner | Barrier в `run_batch`, scheduler на каждый батч | A/G | `report()` есть; per-preparation p95 нет |
| 02 | Owner-loop / тик | Owner only | `main.rs:2600` | Latency-sensitive | Событийная очередь без кадра-бюджета | Owner | Длинная фаза сдвигает всё; sleep 1мс | C/F/G | Фазы NetPoll/Events/NetSend/GameTick есть; start-to-start нет |
| 03 | Транспорт LiteNetLib | Owner (прод) | `poll_receive/poll_send` | I/O + latency | Kernel 1MiB, caps в `host.rs` | Owner (`&mut Host`) | Нет (nonblocking poll) | C; эксперимент F (D1) | `ReceivePollStats` не читается в проде |
| 04 | Сериализация/протокол | Owner | Send-tick | CPU (memcpy) | Batcher per-conn | Owner | Нет | C/D (стадия `serialize_server_*`) | `replication_compare_packed`, `runtime_packing` |
| 05 | Репликация мира | Owner + opt-in PACK | Send-tick | CPU | Batcher reliable FIFO | Owner (`World`) | Нет | A(PACK)/C/D | Есть харнессы; нет per-stage p95 в проде |
| 06 | Физ. движок (query BVH + Rapier) | Owner + opt-in QueryBatch/Rapier pools | Тик, Rapier step | CPU | — | Owner (`PhysicsWorld`/`Dynamics`) | `ComputePhase` gate; contacts Mutex | A/G, паритет — риск | Историч. round4; live — только last-step |
| 07 | Движение игроков (FPC) | Owner + opt-in sweeps | События + тик | CPU | Speculative batch | Owner | Барьер; stamp-ревалидация | A(speculative)/D | Счётчики есть; accepted/prepared разбирать по полям |
| 08 | Физика объектов (pickups/ragdolls/grenades/018/двери) | Owner | Тик | CPU | — | Owner | Нет (кроме общего) | C/D (точечно) | `physics_bench`, round4 история |
| 09 | Оружие/баллистика | Owner, HITBOXES classify opt-in | Очередь выстрелов | CPU latency | `VecDeque` выстрелов без лимита | Owner (`&mut` стволы, `AmmoBank`) | Нет | C/D (prescan) | Нет таймера внутри `fire()` |
| 10 | Урон/эффекты | Owner | Весь кадр размазан | CPU (скалярная) | — | Owner (`Health` клон на входе) | Нет | C; D только геометрия/пре-transform | Нет скоупов на `deal_damage` |
| 11 | Способности SCP | Owner + opt-in VISION (1853) | События + tick-gated тик | CPU | Pending-очереди действий | Owner (HashMap состояний) | Нет | A(1853)/C/D(173/hunt) | Спаны только у 1853 |
| 12 | Голос | Owner | События | I/O + latency, fanout O(N) | Нет очереди перед `on_voice` | Owner (`Voice`) | Нет | C; D сомнителен до замеров | `voice_route_bench` есть |
| 13 | Карта/генерация/раунд | Owner + collision thread | Рестарт таймер | CPU + I/O | mpsc коллизий (1 msg) | Owner применяет | Весь `build_round` синхронно; окно 3.2с простаивает | B(коллизии)/C/E/F(двойной парсинг) | `RoundBuild` гистограмма есть; фаз внутри нет |
| 14 | Central/auth | 2 фоновых потока + owner apply | Старт + heartbeat 5с/360с | I/O (HTTPS) + крипто CPU | `sync_channel(1)` | Owner применяет эффекты | Owner не блокируется; крипто — на owner | B; E точечно (PBKDF2) | Нет проб на `process()`/ECDSA по отдельности |
| 15 | Конфиги/файлы/логи | Owner (всё синхронно) | Poll 100мс + reload-команды | I/O | Log queue 10k (флаш на owner) | Owner | До ~12 чтений файлов за тик при reload; stdout под локом | C/E/F | `config_poll_bench` устарел |
| 16 | Память/структуры | Owner + пул | Везде | CPU/аллокации | — | Owner | Пул `State: Mutex` + steal под ним; `notify_all` ×18 | F(контеншн пула)/G | Аллокатор только с фичей `profiling` |
| 17 | SLForge C# | Owner (все 7 событий синхронно) | События игры | Смешанная, плагинная | Service-events 256 (дроп) | Owner; CLR in-process | Нет preemption; аллокации на событие | C; D только фон. снапшоты (DESIGN) | `ffi-bench` есть; p95 тика плагинами нет |
| 18 | SLForge Rust | Owner; `resources.rs` inert | События/консоль | Смешанная | Pending service 1 слот; `CommandQueue` не подключён | Owner | Head-of-line на pending; нет конкурентности | C; D/E — по дизайну P6 | Нет |
| 19 | Измерения | Owner + HTTP потоки | Тик/скрейп | — | — | Owner строит снапшот | Профайлер: глобальный mutex на спан | C/G (пробелы §11) | Сильная основа, дыры по препарациям |
| 20 | Корректность | Все потоки выше | — | — | Разные лимиты | Owner-контракты сильны | Риски на периферии (D1–D4) | F точечно | Тесты есть; CI не собирает экспериментальные фичи |

---

## 4. Уже реализованная «асинхронность» (честно)

**Async/await нет нигде.** Реализованы три разных механизма, которые нельзя смешивать:

- **(B1) Фоновый блокирующий I/O с применением на owner:** collision world (`main.rs:214` → `try_recv` `3950`), Central key (`main.rs:1289` → `2605`), Central listing (`central_listing.rs:75` → `poll` `163-171`), console/query вход. Owner никогда не ждёт эти потоки внутри тика (только `try_*`).
- **(B2) Fork-join CPU-подготовка:** worker-pool `scope.spawn_with` + барьер в том же тике (`tick_runtime.rs:1052-1112`). Это **не** detached async: результат нужен до коммита в этом же кадре.
- **(B3) Polling sans-IO транспорт:** `Host` — чистая state machine, сокет nonblocking, бюджет приёма 4096/poll. Детерминированно тестируется виртуально.

Экспериментальный сетевой поток (B1-вариант для транспорта) существует, но **не компилируется** (D1, §7) и в production не подключён.

---

## 5. Уже реализованный параллелизм (всё opt-in, по умолчанию выключено)

Все 9 подготовок идут через единый шлюз `TickRuntime::run_batch` (`tick_runtime.rs:873-1207`): срез режется на непересекающиеся `chunks_mut`, результаты остаются в исходных слотах, при отказе admission недостающие чанки досчитывает owner тем же кодом (fallback бит-тождественен); speculative `MOTOR_SWEEPS` при отказе наоборот отбрасывается. Гейты: ≥2 воркера, пороги из конфига (все 0 по умолчанию), scheduler admission, Timeline-gate, `ComputePhase` lease против Rapier.

| Подготовка | Что считает | Приём результата |
|---|---|---|
| PACK | Упаковка entity-state payload'ов | `encoded==1` валидация + fallback полного re-encode (`world.rs:1110-1128`) |
| LOS / EXPLOSION / CLEARANCE | Read-only physics-запросы | Stamp + перепроверка входа |
| MOTOR_SWEEPS | Speculative solve моторов | Полное равенство `MotorSolveInput` + stamp + incarnation |
| HITBOXES | Классификация поз локомоции | Коммит строго в порядке `order` |
| POSITION_PACK | Кодирование position-пакетов | Ordinal-sort после параллели |
| VISION_ZONE / VISION_LINE (SCP-1853) | Зоны и линии видимости | Owner-generation в теге, повторная проверка |

Rapier parallel (фича `rapier-parallel`): persistent rayon-пулы, адаптивный выбор backend между шагами, принудительный sequential при CCD/движущейся кинематике/камерах лифтов, порог ~48 awake тел. **[ИСТОРИЯ]** На i5-11400F (round4, другая геометрия): 500 тел 2990→1157 µs, break-even ~32 awake, плотная куча не масштабируется. На HEAD не перемерено.

Зависимости между подготовками сегодня почти линейны (`PACK→EMIT→LOS→APPLY→EXPLOSION→…`): две разные worker-системы одновременно по плану не запускаются. Граф в production почти не исполняется как планировщик (реальную сериализацию задаёт порядок вызовов из owner) — это главный структурный резерв (§9), а не микрооптимизации.

---

## 6. Последовательные участки и причины (C — оправдано)

- **Применение результатов и вся мутация состояния** — порядок событий наблюдаем клиентом; параллельный apply ломает damage/kill каскады, репликацию, RNG-порядок.
- **Обработка клиентских событий** (`main.rs:2949` цикл без лимита) — порядок Ready→AddPlayer→Command значим, disconnect при malformed, rate-limiter по порядку.
- **Damage pipeline**: хуки до `health.insert` читают старое состояние (наблюдаемая семантика); первые летальные хиты выигрывают death-save пробы; AHP-процессы упорядочены по efficacy; плагин `BeforeDamage` стоит между пробами и может изменить вход; сумма урона — неассоциативна по `f32`.
- **Физика контактов**: порядок wake/sort контактов, двойная поза камер (query мгновенно vs Rapier интерполяция), импульсы взрывов вступают в силу со следующего `advance`.
- **Генерация карты и дистрибуция**: один `DotNetRandom` поток на всю карту, порядок потребления RNG определяет layout при том же seed; порядок `world.spawn` = порядок net_id.
- **Голос**: серийность дренажа событий защищает от доставки замьюченному/отключённому после асинхронной классификации; rate-limit инкрементит даже отсечённые пакеты (наблюдаемо через intercom).
- **Плагины**: staged-последовательность BeforeDamage (поздний видит результат раннего), owner-контракт Game API, живой `Get<T>` провайдер.

---

## 7. Подтверждённые проблемы (F)

Проверка координатором лично выполнена для D1 и ключевых дефолтов; остальные — подтверждены двумя независимыми агентами по коду с `файл:строка`.

### D1. Экспериментальный сетевой поток не компилируется (подтверждено лично)
`crates/sl-net/src/thread_transport.rs:57-60` объявляет `Disconnect { key, data }`, но обработчик `:467` пишет `Disconnect { key }` и использует несвязанную `&data` (`:469`) — неопределённая переменная. Плюс `bytes()` не тарифицирует `Disconnect.data` (`:73-84`). Фича выключена по умолчанию, CI не собирает `--all-features` — все тесты файла мертвы. Бонусом (агент 03): в thread-пути при ошибке надёжного send `disconnect(key.peer, &data)` передаёт payload сообщения как disconnect-data, тогда как sequential путь передаёт пустой срез (`driver.rs:240-245`) — клиентски наблюдаемое отличие.

### D2. Query-команды: stale snapshot прав, reload не обновляет живых клиентов
Worker копирует `permissions/kick_power/flags` в команду при приёме (`query.rs:1312-1326`); reload меняет только поля воркера, не `User` существующих подключений. Owner исполняет по снимку без ревалидации; команды могут отлёживаться через facility reload (`main.rs:2807-2831`). Расходится с собственным контрактом «live settings» (`query.rs:740-751`); совпадение с ванильным sender-объектом — отдельный parity-вопрос, требующий сверки с DLL 15.0, а не механической правки.

### D3. Detached spawn-ошибки молча теряют подсистемы
`let _ = Builder::spawn(...)` в collision (`main.rs:214`), key-refresh (`main.rs:1289`), stdin (`console.rs:273`): при ошибке spawn канал навсегда disconnected, owner видит пустое `try_recv` — физика/консоль мертвы без лога. Metrics HTTP: handle возвращается (`sl-metrics/http.rs:24`), но main бросает (`main.rs:2286`) — поток не остановить по reload. Контраст: listing пробрасывает ошибку в `run()` — fail-fast.

### D4. TCP-консоль: безлимитные очереди, writer без write-timeout
Оба канала unbounded (`tcp_console.rs:233-234`); `send_loop` блокируется в `write_all` (`:359`); write-timeout 2с ставится только в `Drop`. Зависший LocalAdmin ⇒ очередь логов растёт без лимита, heartbeat (watchdog) не доходит именно когда нужен.

### Прочие подтверждённые находки агентов

- **SCP-953 terminal lifecycle** (известный блокер, не concurrency-регрессия): grapple живёт внутри состояния владельца; после `FateChanged`/`take_if` следов симулятора не остаётся, `send_scp953_late_join` итерирует только живых владельцев — новый наблюдатель после ухода атакующего получает 0 сообщений; ветви `DISGUISED|ABANDONED` фактически недостижимы (fate никогда не выставляется в терминальные значения, поза/serial берутся не те); плюс дубль `scp953_pending_gone` при смерти владельца (две точки постановки без пометки взятия). Доказательства — `session/scp953.rs:526-538,877-967,1023-1085`, `STATUS.md:26,35`.
- **Двойной синхронный парсинг `colliders.json` при рестарте**: `pocket_teleport_triggers` на owner-потоке (`main.rs:2037`) + повторно в collision-потоке (`:236`). Окно `FAST_RESTART_DELAY=3.2с` перед рестартом при этом простаивает (тик не заблокирован, owner почти idle) — неиспользованный ресурс.
- **Collision arrival недетерминирован**: применяется в середине gameplay после частичного первого тика; до готовности `physics=None` и movement берёт клиентскую позицию; старый поток не отменяется (на быстром рестарте два билда конкурируют за CPU), ошибки потока не различают `Empty`/`Disconnected`.
- **`server_only` не фильтруется в `prepare_tick`** (`world.rs:973-978`): объект с observers и dirty может получить EntityState без Spawn; legacy-модель differential-теста повторяет тот же пропуск — паритет тестами не доказан.
- **Worker-pool контеншн**: один `Mutex<State>` + steal-попытки crossbeam **под ним** (`runtime.rs:821-942`) аннулируют lock-free выгод
...[truncated 11005 chars]