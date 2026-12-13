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
- **Worker-pool контеншн**: один `Mutex<State>` + steal-попытки crossbeam **под ним** (`runtime.rs:821-942`) аннулируют lock-free выгоду деки; `notify_all` ×18 — thundering herd. Перестройка пула — отдельный проект с A/B-замерами (§11), в этой ветке не трогалась.
- **SCP-953** не исправляется (отдельная gameplay-задача Phase 2 по прямому указанию владельца).
- **Collision arrival** частично смягчён generation-guard и явным Disconnected в этой ветке; окно без физики в начале раунда осталось архитектурным свойством background-загрузки.

## 8. Статус исправлений (эта ветка, `feature/alpha5-concurrency-runtime`)

Коммиты: `96754f6` query revalidation · `cfe5713` server_only · `6b544a5` TCP bounds + lifecycle · `b04fc0a` collision once+generation · `6ef4c7b` thread transport + CI · `c331335` инструментация · `5d82d89` + `d1c1163` review fixes · `412241d` clippy.

| Дефект | Статус | Как закрыт |
|---|---|---|
| D2 query stale rights | ✅ закрыт (два режима) | Strict Vanilla (дефолт): права фиксируются на handshake как в оригинале (`QueryUser` AND на handshake + `ReloadConfig` только статики, сверено с `Northwood.SCPSL.dll` 15.0). Extended (`query_permissions_extended=true`): reload пересчитывает маски живых клиентов. В обоих: owner ревалидирует перед исполнением только на предмет живости (disconnect — tombstone синхронно), deferred-команды не исполняются от отключившихся |
| `server_only` в `prepare_tick` | ✅ закрыт | Пропуск `server_only` до слота; differential legacy-модель исправлена синхронно; регрессия `server_only_object_never_sends_entity_state` |
| D3 detached spawn | ✅ закрыт | Spawn-ошибки логируются (collision/key/stdin); `Disconnected` ≠ `Empty` на приёме (одноразовый лог); metrics endpoint останавливаемый (RAII + join) |
| D4 TCP console | ✅ закрыт | Bounded text (shed+counter→gauge `tcp_console_dropped`), приоритетная control-очередь для heartbeat/exit, bounded cmd-канал с backpressure на reader, write-timeout с connect; shutdown-flush ограничен count+wall-time |
| D1 thread transport | ✅ закрыт | `Disconnect{key,data}`, bytes-учёт payload, пустой disconnect-data при ошибке reliable send (= sequential); фича компилируется, тесты живы; CI-gate экспериментальных фич. **По умолчанию выключена** |
| Двойной парсинг colliders | ✅ закрыт | Pocket-телепорты разрешаются из `Arc<ColliderFile>` фонового билда в точке применения; owner больше не парсит файл в `build_round` |
| Collision stale builds | ✅ смягчено | Monotonic generation: поток проверяет перед дорогой работой и перед send; payload несёт generation, приём сверяет |
| SCP-953 terminal | ❌ не трогался | Отдельная задача Phase 2 (указание владельца) |
| Worker-pool Mutex<State> | ❌ не трогался | Измерения не показали упора именно в пул на целевых сценариях; перестройка — после A/B-прототипа |

Остаточные (подтверждены ревью, приняты как известные): pending pocket-телепортов чистится во всех терминальных ветках; окончательный отказ физики — фатальная ошибка запуска/рестарта (`180a0f1`), gameplay без мира не открывается никогда.

### Query permissions: Strict Vanilla (дефолт) и Extended (opt-in)

Сверено с `Northwood.SCPSL.dll` 15.0: `QueryUser` фиксирует права на handshake (`QueryServer.QueryPermissions & requested`), `ReloadConfig` обновляет только статики. Реализован сплит (`a9a1137`): **Strict Vanilla** (дефолт, `query_permissions_extended=false`) воспроизводит это точно — reload не меняет маски живых клиентов и их подписки. **Extended** (`query_permissions_extended=true`, ключа в ванильном конфиге нет): reload пересчитывает маски живых клиентов симметрично (сужение и расширение в пределах `requested`) и прунит feed-подписки. Отключение клиента отсекается синхронно в обоих режимах (tombstone + ревалидация + generation-gate публикации OldReload). Открытый вопрос интеграции — только нужен ли Extended в Alpha 5 вообще; дефолт — строгий паритет.

## 9. Измерения (фактические прогоны этой ветки)

Окружение: release `--jobs 2`, машина владельца (Windows, 6C/12T по детекту capacity), данные 15.0 из локального `data/`, seed бенчей фиксированы харнессами (`StdRng(7)`). Сессия — **unpaced synthetic dt** (харнесс печатает это в выводе): tickrate — синтетическое время, scheduler pressure не симулируется, `frame` в харнессе не включает send_tick. p50/p95 в таблицах ниже — **границы лог-бакетов** sl-metrics, а не точные квантили сырых сэмплов: проценты по ним — оценка порядка эффекта, не измеренная разница. Ниже — медианы по 5 прогонам (60 TPS) / 3 прогонам (120 TPS), чередование seq/par.

### 9.1. Полная сессия (`runtime_session`, scenario=session, physics)

| Конфиг | frame mean (медиана) | frame p95 (медиана) | Примечание |
|---|---|---|---|
| 100 игроков, 60 TPS, seq (×5) | 3235 µs | 5792 µs | первый прогон 6717 µs — прогрев, outlier |
| 100 игроков, 60 TPS, workers=4, motor≥2 (×5) | 2550 µs (−21%) | 4096 µs (−29% по границам) | motor_sweeps 60000/60000 accepted во всех прогонах |
| 100 игроков, 120 TPS, seq (×3) | 2722 µs | 5197 µs | бюджет 8.33 мс не нарушен в синтетике |
| 100 игроков, 120 TPS, workers=4 (×3) | 2146 µs (−21%) | 2896 µs | motor не запускался, работал position_pack |
| 40 игроков, 60 TPS, без физики (×1) | ~355→~310 µs mean | 724→362 µs | ни одна препарация не достигнута по порогам |

**Batched bytes (differential replay вывод):** seq×3 дал 74710856 / 75070523 / 75054584; workers=4×3 дал 74852921 / 75063593 / 74794709 — диапазоны полностью перекрываются, разброс внутри одного режима (~0.5%) больше исходных 0.3%. Точная причина: между процессами фазы харнесса неидентичны из-за порядка итерации HashMap в симуляции (per-process RandomState; RNG засиден), а не из-за параллелизма — motor speculative бит-идентичен owner-пути по построению (`speculative_motor_solves_match_original_collision_path`), PACK seq/par байт-в-байт равен (`real_pool_prepares_packed_states_without_changing_wire_order`), PACK checksum/wire_bytes идентичны во всех прогонах §9.2. Для строгого parity-вывода нужен детерминированный hasher в харнессе — вне скоупа.

### 9.2. PACK (`runtime_packing`, 950 объектов × 40 observers, payload 32 Б, dirty 100%, ×3 на конфиг)

| Workers | p50 (медиана) | p95 (медиана) | p99 (медиана) |
|---|---|---|---|
| 0 | 10.2 мс | 15.8 мс | 17.1 мс |
| 4 | 10.3 мс | 12.5 мс | 14.8 мс |

Checksum и wire_bytes идентичны во всех прогонах (`1c11594c77374420`, 231898000) — порядок сообщений checksum не доказывает (коммутативен), но мультисет и объём совпадают; порядковое равенство даёт differential тест. Payload 32 Б: memcpy-bound, p50 не выигрывает. **Пороги PACK по умолчанию не включать.**

### 9.3. Rapier (`physics_bench round4`, grid 200 тел, 111 active)

| Режим | step mean | step p95 | fingerprint |
|---|---|---|---|
| seq | 518 µs | 1373 µs | `eaff0610d853cff1` |
| par:4 | 624 µs | 1196 µs | тот же |
| par:2 | 1235 µs | 4197 µs | тот же |

Fingerprint seq/par бит-идентичен на этой сцене. Mean при 200 телах параллелью не улучшается (overhead пула). **Вывод: `rapier-parallel` по умолчанию не включать; адаптивный порог 48 awake на этой сцене выбрал бы parallel без выигрыша — перед включением адаптивности нужен замер на больших сценах.**

### 9.4. Рекомендуемая конфигурация (до отдельных замеров)

Production defaults **не изменены** (Sequential). Кандидат для стендового профиля при ≥60 игроках с физикой — ровно измеренная конфигурация харнесса: `mode=fixed, workers=4, motor_min_players=2, physics_min_queries=16, positions_min_entries=4096, hitboxes_min_players=64` (всё как в `runtime_session`), `packing_*` оставить 0 до целевых замеров на стрельбе. Rapier — sequential. Внимание: цифры §9.1 — unpaced синтетика с бакет-квантилями; прод-профиль включать только после paced-прогонов на живом сервере.

## 10. Контракт для будущих Rust-плагинов SLForge (AnacondaFullRP) — gap-list

Не реализуется в этой ветке и не вмешивается в SLForge другого агента. Честное состояние на HEAD (исправлено по ревью R10-F6 — ранее §10 преувеличивал готовность):

**Есть как типы, но НЕ подключено к игре:** `resources.rs` сам себя называет inert («starts no workers, owns no game state»): `ResourceGate`, `PluginEpochs`, `CommandQueue`, `BackgroundResults` существуют с тестами, но `CommandQueue` из `slrusted` не инстанцируется, реализаций `BackgroundTaskSink` в workspace нет, `BackgroundTask` несёт только `PluginEpoch` (world-epoch/handle-generation в самих задачах нет — их нужно добавлять), `drain_for_commit` сливает всё без per-tick бюджета, `TickRuntime` — `pub(crate)` бинаря: внешний модуль не может подать задачу в общий пул без нового интеграционного слоя.

**Нужно построить для AnacondaFullRP (Damage/Ballistics/Armor/Medicine/Vehicle/Sandevistan/персональная репликация):**
1. Handle общего worker-pool в хост + bounded MPSC-bridge `Send`-результатов в owner-affine очередь; **не** свой ThreadPool плагинов (oversubscription с Rapier/transport).
2. Ledger outstanding задач (`plan` сейчас только валидирует+выделяет ID): постановка, завершение ровно один раз, отмена при retire (`discard_epoch`), per-tick drain budget.
3. Расширить `BackgroundTask` полями world-epoch + handle-generation; `complete`/`drain_ready` отбрасывают stale по всем трём.
4. Детерминизм: owner применяет в `Commit` строго по sequence; параллельный расчёт урона/баллистики/брони/медицины — только plan от immutable снапшота (геометрия, пре-transform), применение owner-only в legacy-порядке (death-save пробы, плагин-хуки, AHP-порядок).
5. Vehicle physics — snapshot-job с owner-apply позы (не параллельный `advance`); персональная репликация — через `World::send_target_rpc`/visual overlay.
6. Метрики задач плагинов через cost-реестр + p50/p95 гистограммы по образцу TickRuntime (§9 инструментация).

Полная спека — `docs/SLFORGE.md` §7–8; этот раздел не должен расходиться с ней.

## 11. Ревью и проверки

### Интеграция Alpha 5

`integration/alpha5-final` сохраняет Sequential, Strict Vanilla Query и последовательный Rapier. Сетевой поток требует feature `network-thread-experiment`, SLForge включается отдельно. Обе проверки `server_only` и `private_visual_recipient` выполняются до добавления наблюдателя. Очередь SLForge и команды консоли ждут готовности физики. При проверке на loopback с 120 TPS принудительный рестарт повторно построил мир, а отсутствие файла или обязательных префабов завершало процесс с кодом 1.

К окружению ниже добавить `SCP953_NATIVE_TRACE`, `SCP953_SCENE`, `SCP953_RIG` и `SCP953_STRICT_POSE=1`. Последний флаг проверяет точную позу при заморозке. Без него тест допускает конечную численную ошибку. Архивные записи research для тестов 14.2.9 не доказывают паритет 15.0. Исторические результаты отдельных веток приведены ниже.


- **Круги 1–2** (5 субагентов): percentile-граница, idle в missed_deadlines, TCP closing-drain, query stale-окно, metrics serve trickle, pocket-degradation, query resurrection race — исправлено в `5d82d89`/`d1c1163`.
- **Финальное независимое ревью** (10 субагентов, HEAD `3dfa4a2`): P0 нет; подтверждено и исправлено в этой ветке — scheduler mandatory (`78a7c25`), query generation-в-сообщении/poison/disconnect-sync/feed-prune (`2d6f0c9`), collision Option-payload+pocket+generation-between-phases+physics-gate (`331b93a`), TCP FIFO/coalesced-heartbeat/chunked-deadlines/join-reader (`f8ae922`), thread-transport shutdown-drain+per-peer-overflow (`45d20be`), server_only observers/RPC (`bdefcec`), gameplay jitter+serve chunked write (`7ac420a`), deferred cap (`cbbd661`). Уникальных подтверждённых: P1×4 (scheduler sticky Emergency, collision окно без физики, transport shutdown-loss, TCP trickle-join), P2×9, остальное P3/задокументировано.
- **Тесты:** `sl-console` 45 ✓, `sl-metrics` 8 ✓, `sl-net` с `network-thread-experiment` 58 lib + интеграционные ✓, `slrusted --bin` 42 ✓, `fmt --check` ✓, clippy затронутых компонентов `-D warnings` ✓.
- **Полный strict workspace** (`SLRUSTED_STRICT_FIXTURES=1`, данные 15.0, `--no-fail-fast`, exit 101): финальный прогон на дереве после всех функциональных правок раунда верификации: **2196 passed / 9 failed / 4 ignored** (217 бинарей). Все 9 падений предсуществующие или средовые, не регрессии ветки: smoke×4 + `config_hot_reload` (challenge не приходит за 40 с — воспроизведено на базе `d99c2e7` без наших изменений), `every_template_builds_and_serializes` 24≠25 (данные), locker oracle fixture отсутствует, `data/oracle/extended.json` отсутствует, sl-bot ждёт release-бинарь в debug-прогоне. Workspace strict Clippy после этого — чист (включая один предсуществующий `type_complexity` в door-тесте, закрыт точечным allow).
- **Обязательное окружение финального strict-прогона при интеграции** (stdout: `cargo test --locked --workspace --jobs 2 --no-fail-fast`):
  - `SLRUSTED_STRICT_FIXTURES=1` — обязательные фикстуры падают вместо skip;
  - `SLRUSTED_TEST_DATA=<workspace>/data` — release data dir (schema/world/oracle), сверяется с workspace data;
  - `SL_MANAGED=<15.0 SCPSL_Data/Managed>` — оригинальные DLL 15.0 для interop-тестов.
  - Обязательные при `SLRUSTED_STRICT_FIXTURES=1` (preflight паникует без них — `release_fixture_preflight.rs`): `SLFORGE_NETHOST`, `SLFORGE_INPROCESS_DIR` (с `SLForge.InProcess.dll`), `SLFORGE_INPROCESS_PLUGIN` (с `plugin.json`), `SLFORGE_LEGACY_DIR` (с `SLForge.InProcess.dll`), `SLFORGE_TEST_LOG`.
  - Опциональные oracle-переменные (при наличии путей): `SLRUSTED_DOOR_ORACLE`, `SLRUSTED_LOCKER_ORACLE`, `SLRUSTED_FPC_GROUND_ORACLE`, `SLRUSTED_STAGE_ITEMS`, `SLRUSTED_DOOR_IDENTITIES` (требуется вместе с door oracle).
  - Отсутствующие в чистом worktree фикстуры, которые нужно положить перед интеграцией: `data/oracle/extended.json` (+ остальные release preflight oracle), `AppData/development/oracle-alpha3/locker2/experimental-locker-v1.json`, release `slrusted.exe` рядом с debug для sl-bot сценариев.
- **Режимы Query permissions:** Strict Vanilla — дефолт (`query_permissions_extended` отсутствует/false): права живого клиента фиксируются на handshake (оригинал). Extended — opt-in: reload пересчитывает маски живых клиентов и прунит feed-подписки. Отключение клиента отсекается в обоих режимах (tombstone + ревалидация). Интеграция в Alpha 5 — с выбранным владельцем дефолтом; сейчас дефолт Strict Vanilla.
- Heads срезов на момент аудита: миграция `d99c2e7`, `codex/slforge-plugin-api` `4bfad9b` (+грязный), `feature/alpha5-scp096-scp106-parity` `ae7184f` — не затрагивались.

## 12. Приоритетный план дальнейших работ

1. Полный strict workspace + clippy на целевой машине; soak seq-vs-parallel wire equality (§9.1 наблюдение 0.3%).
2. Включение cost-gate (`BatchCost`) в production-путь после валидации на стрельбе/визоне сценариях; один scope на независимые препарации только после доказательства независимости снапшотов.
3. Config candidate load вне owner (паттерн collision/key) — после замеров длительности reload на owner.
4. Worker-pool: A/B прототип выноса steal из-под `Mutex<State>` отдельной веткой с бенчами пула.
5. Classication ветки: experimental network thread — только после дифференциального loopback-теста seq/threaded (сейчас гейт в CI есть; production default не менять).

## 13. Финальная углублённая диагностика (runtime)

Метод: 10 независимых диагностических субагентов по живому коду + практические fault-injection и дифференциальные прогоны координатора. Инструменты Miri/Loom/ASan/TSan **NOT RUN** (не установлены в окружении; unsafe-поверхность континуума мала, сеть — safe Rust поверх сокетов).

**Подтверждено и исправлено в этом раунде:** отказ физики — фатальная ошибка вместо gameplay без мира, включая отсутствие файла, spawn/load/build отказы, stale и 30с таймаут ожидания (`180a0f1`, fault-injection: без `colliders.json` exit=1 с подсказкой регенерировать); TCP учёт heartbeat (wrap в debug-панику/release-потерю control — P1, `ba0e5ce`); общий flush-дедлайн на весь shutdown-drain; partial-frame retry вместо смерти линка; query `disconnect_all` bump generation (окно resurrection после reload) и кап deferred-консоли (`4107849`); collision build panic = build Err с доставкой файла; mandatory redo catch_unwind; telemetry/query абсолютные дедлайны записи (`d887be0`); preauthenticated sweep по expiration; deferred query cap уже был.

**Differential replay (строгий):** после фикса харнесса (роли до стартующего update, `thread_rng` фаза пуста) два seq и два workers=4 прогона **бит-идентичны целиком**: batched bytes 75091313 и movement replay hash `0xad9ad1ddba428441` во всех четырёх. Прежние 0.3% — недетерминизм стартовой фазы харнесса, не параллелизм. Session-level эквивалентность на этом сценарии (100 игроков, физика, движение) доказана; стрельба/SCP-способности differential-прогоном не покрыты (unit wire-order/motor equivalence остаются оракулами там).

**Не исправлено / принято:** worker-pool `Mutex<State>` steal-под-локом (нужен A/B прототип отдельной веткой — переписывание по заданию запрещено), aging scheduler при wait=0 (только speculative motor sweeps деградируют под давлением — задокументировано), key-refresh/listing detached без join (флаг на `?`-путях не ставится — tailaton процессного exit), stdin reader detached по дизайну процесса, thread-transport глобальные очереди handoff (per-peer изоляция частичная: shed по глобальному лимиту может задеть невиновного при stale owner — фича выключена), preauth pending в thread-режиме (эвристика overload, не auth-bypass), fragment-assembly тихий дроп в litenet core (pre-existing вне scope ветки).

**Вердикт: CONDITIONAL GO** для интеграции в Alpha 5. Условия: strict workspace на интеграционном SHA с полным окружением §11 (финальный прогон этой ветки: 2196/9/4, 9 падений — предсуществующие/средовые, smoke×4 воспроизведены на базе); интеграция с gameplay-веткой (smoke preauth фикс `4a457f7` — не дублировался здесь). Production defaults: Sequential, Strict Vanilla query, Rapier sequential, network-thread выключен — подтверждено диффом.

**Инструкция по слиянию `world.rs` (подтверждено merge-tree):** единственный текстовый конфликт этой ветки с SLForge — одна вставка guard'а перед `observers.insert(conn)` в `add_observer_to_object`: эта ветка ставит `if object.server_only { return false }`, SLForge — `private_visual_recipient` гейт. Разрешать **сохранением обоих guard'ов подряд** (как уже вышло в `send_target_rpc` при автослиянии): взятие одной стороны молча теряет либо server_only-защиту (EntityState/RPC для неспавненного net_id), либо private-visual изоляцию SLForge. После разрешения: прогнать `sl-net` replication differential + SL `private_visual` тесты. Конфликт SLForge×gameplay в `hitreg.rs` — вне этой ветки, разрешать до тройного мержа отдельно.
