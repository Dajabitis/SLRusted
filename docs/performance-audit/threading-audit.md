# SLRusted: итоговый аудит потоков, блокировок и синхронизации

**Режим:** только чтение репозитория `D:\SLRusted-new-main` и отчётов каталога `perf-audit`. Сборки, тесты, запуск сервера, нагрузочные прогоны, замеры, остановка процессов и запись в репозиторий не выполнялись. Ключевые цитаты из отчёта 09 перепроверены чтением исходников; тематический контекст взят из отчётов 01, 10, 07 и 11.

**Обозначения статуса:**

- `SOURCE_ANALYSIS` — факт прямо следует из кода или манифеста; указан `file:line`.
- `ESTIMATED` — качественный вывод из кода с допущением о поведении внешней системы (CLR, плагины, ОС, медленный pipe); точного факта в исходнике нет.
- `NOT_MEASURED` — значение не измерялось. Числа по contention, глубине очередей, задержкам и числу CLR-потоков намеренно отсутствуют.

Все ссылки на строки относятся к рабочему дереву на момент аудита (`2026-11-29`).

---

## 1. Главный вывод

`SOURCE_ANALYSIS`:

- Вся игровая логика принадлежит **одному потоку `main`**: `fn main()` — `crates/slrusted/src/main.rs:1311-1316`, `fn run()` — `main.rs:1963`, основной `loop` — `main.rs:2379-3859`. Владение мутабельным состоянием создаётся в `run()`: `NetDriver::bind` — `main.rs:2142`, `RoundScene` с `players`, `session`, `doors`, `distribution`, `collisions` — `main.rs:2171-2187`; `World` и `driver.mirror` находятся там же. Все чтения/записи `Session`, `World`, `MirrorServer`, `Players`, `Doors` и административных данных идут последовательно в этом цикле (`main.rs:3518-3645`, `main.rs:2577-3374`).
- **Глобального `Mutex<Session>` (или эквивалента) НЕТ.** Поиск по `crates/**` не нашёл `Mutex<Session>`, `RwLock<Session>`, `Mutex<World>`, `RwLock<World>`, `thread_local!`, `RwLock`, `Condvar`, `Barrier`, `parking_lot`, `rayon`, `crossbeam`. `Session` изменяется через `&mut Session`, а не через общий замок. В `GameApiContext` передаются raw pointers, но это не mutex и не синхронизированный доступ (§6).
- **Сетевой поток отсутствует.** `UdpHost::poll` (`crates/litenet/src/udp.rs:42-54`) вызывается из игрового цикла через `NetDriver::poll_receive`/`poll_send`; сокет неблокирующий (`udp.rs:23-28`). UDP-датаграммы вычитываются до `WouldBlock` в том же потоке, где затем выполняется gameplay.
- **Фоновые потоки — только периферия:** построение collision world на старте/рестарте, получение ключа Central Server, консоль/LocalAdmin, Query-сервер, metrics endpoint и (опционально) потоки CoreCLR.
- **Пула воркеров нет.** В воркспейсе нет `rayon`, `crossbeam`, `parking_lot`, `tokio`, `async-std`, `Condvar`, `thread_local!`, `Rc`. Единственный примитив — `std::thread` + `std::sync`; единственный «чужой» рантайм — CoreCLR при `slforge.enabled = true`.
- **Rapier не распараллелен:** `crates/sl-physics/Cargo.toml:14` подключает `rapier3d = "0.36.1"` с дефолтными фичами, дополнительно только `physics-profiler = ["rapier3d/profiler"]` (`Cargo.toml:17`); в `Cargo.lock:1553-1574` нет `rayon`/`crossbeam`, значит parallel-фича Rapier не включена.

`ESTIMATED`: при включённом SLForge CoreCLR создаёт собственные потоки (GC, finalizer, thread pool, JIT); Rust-код их не перечисляет. Точный состав и количество — `NOT_MEASURED`.

`NOT_MEASURED`: в этом документе нет чисел по contention, времени удержания замков, глубине очередей, задержкам и загрузке CPU.

---

## 2. Все потоки working server: точка создания и ответственность

| Поток (имя из `Builder::name`) | Точка создания | Ответственность | Время жизни и синхронизация | Статус |
|---|---|---|---|---|
| `main` / game loop | Не спавнится: `main.rs:1311-1316`, `run()` — `main.rs:1963`, цикл — `main.rs:2379` | Вся симуляция, приём/отправка UDP через `driver.poll_*`, разбор Mirror-событий (`main.rs:2577-3374`), admin/console/query commands, метрики, рестарт раунда | Весь процесс; владеет `Session`/`World`/`MirrorServer` без замков; читает mpsc и Mutex только на периферии. Сон `1 ms` обычный и `20 ms` в idle (`IDLE_POLL_INTERVAL`/`POLL_INTERVAL` — `main.rs:78-79`, вызовы `main.rs:3503-3507`, `3854-3858`) | `SOURCE_ANALYSIS` |
| `Collision world` | `crates/slrusted/src/main.rs:181-199`; вызывается из `build_round` — `main.rs:1912-1921` | Загрузка `world/colliders.json` и `chopper.json`, построение `PhysicsWorld`, `build_collisions`, `detect_connector_walls` | Стартап/рестарт; один `tx.send` (`main.rs:246`), результат забирается `try_recv` в `main.rs:3545-3547`; `JoinHandle` не сохраняется | `SOURCE_ANALYSIS` |
| `Central Server key refresh` | `main.rs:1255-1264`; запуск при `config.network.online` — `main.rs:2107-2128` | HTTPS-запрос ключа, запись кэша, отправка `TokenKey` в игру, backoff `30 << failures` до `REFRESH_INTERVAL = 360 s` (`crates/sl-auth/src/central.rs:20`) | До `shutdown`; сон шагами `200 ms` с проверкой `Arc<AtomicBool>` (`main.rs:1298-1305`); ключ приходит в mpsc и дренируется каждый кадр (`main.rs:2381-2386`) | `SOURCE_ANALYSIS` |
| `Server console input` | `crates/sl-console/src/console.rs:271-285`; вызывается из `Console::with_stdin` — `console.rs:204-211` | Блокирующее чтение stdin, отправка строк в mpsc | Пока нет EOF; только без `-console<port>`; `poll_commands()` вызывается в game loop (`main.rs:2391`, `console.rs:235-256`) | `SOURCE_ANALYSIS` |
| `Dedicated server console input` | `crates/sl-console/src/tcp_console.rs:238-240` | Чтение кадров LocalAdmin (`read_exact` — `tcp_console.rs:315-344`) | Пока соединение живо; только при `-console<port>`; mpsc команд и `AtomicBool connected` | `SOURCE_ANALYSIS` |
| `Dedicated server console output` | `crates/sl-console/src/tcp_console.rs:244-246` | Запись очереди логов/control-кодов в LocalAdmin; `recv_timeout(SEND_POLL = 25 ms)` — `tcp_console.rs:91`, `347-363` | Пока соединение живо; `join()` в `Drop` (`tcp_console.rs:301-311`); mpsc `Vec<u8>` без ограничения, write timeout `FLUSH_TIMEOUT = 2 s` (`tcp_console.rs:94`) | `SOURCE_ANALYSIS` |
| `Query server` | `crates/sl-console/src/query.rs:618-620`; `Worker::run` — `query.rs:921-963` | Все TCP-клиенты Query, handshake/decrypt, рассылка feed, команды | Пока `enable_query`; `Control::Stop` + `join()` — `query.rs:768-781`. `LOOP_SLEEP = 15 ms`, `MAX_FEEDS_PER_PASS = 64` (`query.rs:54,63`). Команды выполняются **на game loop** (`main.rs:2450-2476`), а не здесь | `SOURCE_ANALYSIS` |
| `metrics endpoint` | `crates/sl-metrics/src/http.rs:21-45`; вызов из `main.rs:2154-2162` | Loopback-HTTP `GET /metrics`, один запрос на соединение; `IO_TIMEOUT = 2 s` (`http.rs:16`) | До выхода процесса; `JoinHandle` сохраняется как `_handle` (`main.rs:2157`), `join` нет; общий `Arc<Metrics>` с атомарными счётчиками | `SOURCE_ANALYSIS` |
| Потоки CoreCLR (GC, finalizer, thread pool, JIT и др.) | Неявно: `slforge::Runtime::start` (`crates/slrusted/src/slforge.rs:407-504`) → `Host::start` (`crates/slforge-inprocess/src/production.rs:138-225`) → `initialize_for_runtime_config` (`crates/slforge-inprocess/src/lib.rs:280-285`) | Исполнение managed-плагинов SLForge | Пока `slforge.enabled`; явного `AttachCurrentThread` в Rust нет. `Host` запоминает `owner: ThreadId` и отклоняет чужие вызовы (`production.rs:116-129`, `227-235`); C# делает то же через `PluginManager.CheckThread()` (`slforge/SLForge.InProcess/PluginManager.cs:15,23-26`) | `ESTIMATED`, точный состав потоков `NOT_MEASURED` |

`SOURCE_ANALYSIS`: потоков на клиента нет. `litenet` и `sl-net` работают внутри game loop. Тестовые потоки (`crates/slforge-inprocess/src/lib.rs:369-379`, `production.rs:494-500`, `crates/litenet/tests/interop.rs:56`, harness в `tools/litenet-harness/Program.cs`) в working server не создаются.

---

## 3. Все замки и область их удержания

| Замок (`file:line`) | Что защищает | Область удержания | Дорогая работа под замком | Риск / статус |
|---|---|---|---|---|
| `LoggerInner.outputs: Mutex<Vec<ConsoleOutput>>` — `crates/sl-console/src/console.rs:31,53`; захват `console.rs:68-71`, `93-99` | Список дополнительных output-колбэков `ServerConsole.ConsoleOutputs` | `log()` держит замок, пока вызывает **все** колбэки; `add_output` — только `push` | Встроенные колбэки дешёвые: `push` в `CONSOLE_FEED` (`main.rs:1970-1976`) или `try_send` в query feed (`query.rs:727-733`). Стоимость стороннего колбэка — `ESTIMATED` | `SOURCE_ANALYSIS` по коду; общий замок для всех потоков, которые логируют (game loop, key refresh, query worker). Медленный колбэк заблокировал бы всех логгеров; реальное время — `NOT_MEASURED` |
| `CONSOLE_FEED: OnceLock<Mutex<Vec<String>>>` — `main.rs:1073,1968`; захват `main.rs:1972-1974`, `3663-3666` | Глобальный буфер строк консоли перед рассылкой в фиды | Только `push` из колбэка логгера (любой поток) и `mem::take` один раз за кадр game loop | Нет; копирование строки минимально | `SOURCE_ANALYSIS`; конкуренция качественно низкая, `NOT_MEASURED` |
| `TcpConsole.commands: Mutex<mpsc::Receiver<String>>` — `tcp_console.rs:201,255,264-265` | `Receiver`, чтобы `try_recv()` был доступен через `&self` | Только `try_recv()` из game loop | Нет | `SOURCE_ANALYSIS`; один читатель, риск низкий |
| `QueryServer.clients: Arc<Mutex<Vec<String>>>` — `query.rs:491,598,614,633,737,914,947,965-968` | Список отображаемых имён клиентов для команды `query` | Worker копирует/перезаписывает небольшой `Vec<String>` за проход (`LOOP_SLEEP = 15 ms`); game loop читает копию | Нет | `SOURCE_ANALYSIS`; риск низкий, `NOT_MEASURED` |
| `QueryServer.subscriptions: Arc<Mutex<FeedSubscriptions>>` — `query.rs:493,599,615,634,703-704,914-915`; чтение `query.rs:1044-1056`; запись `query.rs:1413-1416`, `1432-1435`, `1549-1552`; запись со стороны игры `crates/sl-game/src/admin/commands/shared.rs:361-364,375-378,400-402,425-427` (поле — `crates/sl-game/src/admin/mod.rs:85`) | Карта «клиент → подписки console/log со времени» | Worker выбирает получателей по `since`; game loop добавляет/снимает подписки и обрабатывает disconnect. Сетевая отправка `send_text` выполняется **после** снятия замка (`query.rs:1046-1059`) | Нет: `write_all` и AES-шифрование вне замка | `SOURCE_ANALYSIS`; качественно самый заметный узел между game loop и Query-потоком, до `MAX_FEEDS_PER_PASS` feed-сообщений за проход. Реальная конкуренция `NOT_MEASURED` |
| `HOST_INIT: Mutex<()>` — `crates/slforge-inprocess/src/lib.rs:17,264-277` | Сериализация загрузки `Hostfxr` | Двойная проверка `HOST.get()` до и после захвата; под замком `libloading::Library::new`, `Hostfxr::load_from_path`, `HOST.set` | Да, но только один раз при старте CLR | `SOURCE_ANALYSIS`; steady-state contention отсутствует |
| `io::stdout().lock()` — `console.rs:128-135` | Глобальный stdout процесса на время вывода одной строки | Одна строка с таймстемпом | Потенциально блокирующий вывод в медленный pipe/терминал | `ESTIMATED`: логировать могут несколько потоков; `NOT_MEASURED` |
| `SERVER_TEST: Mutex<()>` — `crates/slrusted/tests/smoke.rs:13`; `Arc<Mutex<Vec<_>>>` в тестах `crates/sl-plugin-api/src/lib.rs:293-361`, `crates/sl-net/src/server.rs:607-623`, `console.rs:330-333` | Тесты | Локально в тестах | — | `SOURCE_ANALYSIS`, test-only; на working server не влияет |

**Порядок замков (lock-order notes).** `SOURCE_ANALYSIS`: единственная устойчивая цепочка — `LoggerInner.outputs` → `CONSOLE_FEED` (и параллельно `outputs` → `query feed` через `try_send`, `outputs` → `stdout`). Обратного порядка `CONSOLE_FEED` → `outputs` в коде нет. `handle_feed` ограничивает `subscriptions` область выбором получателей и снимает замок перед `send_text`; `send_bytes` может вызвать `logger.log` уже без `subscriptions` (`query.rs:1464-1504`). `HOST_INIT` не пересекается с runtime-замками. `ESTIMATED`: глобальной декларативной иерархии замков в проекте нет; при добавлении новых путей логирования нельзя допустить обратный порядок, иначе появится классический deadlock с общим `outputs`.

---

## 4. Все каналы: ёмкость, поведение при переполнении и блокировке

| Канал (`file:line`) | Направление | Ёмкость | Поведение при full/empty | Статус |
|---|---|---|---|---|
| `mpsc::channel()` — `main.rs:196,246,3546` | `Collision world` → game loop, `CollisionWorld` | Неограниченный | Одно сообщение; результат забирается `try_recv` без блокировки. При ошибке загрузки отправитель просто завершается | `SOURCE_ANALYSIS` |
| `mpsc::channel()` — `main.rs:1261,1283,2382` | key refresh → game loop, `TokenKey` | Неограниченный | Одно сообщение на успешный fetch (`REFRESH_INTERVAL = 360 s`, backoff при ошибках); дренируется `try_recv` каждый кадр | `SOURCE_ANALYSIS` |
| `mpsc::channel()` — `console.rs:272,280`, приём `console.rs:248-251` и `main.rs:2391` | stdin reader → game loop, `String` | Неограниченный | `send` не блокируется; при очень быстром вводе очередь растёт — глубина `NOT_MEASURED` | `SOURCE_ANALYSIS` |
| `mpsc::channel::<Vec<u8>>()` — `tcp_console.rs:233,183,189`, чтение `347-363` | game loop/logging → writer LocalAdmin | **Неограниченный** | `send` не блокируется; writer ждёт `recv_timeout(25 ms)` и делает блокирующий `write_all`. При зависшем LocalAdmin очередь может расти; смягчение — write timeout `2 s` в `Drop` (`tcp_console.rs:94,301-311`). Размер очереди `NOT_MEASURED` | `SOURCE_ANALYSIS` |
| `mpsc::channel::<String>()` — `tcp_console.rs:234,317`, чтение `264-265` | reader LocalAdmin → game loop | Неограниченный | Reader блокируется на `read_exact`, `send` не блокируется; game loop читает `try_recv` | `SOURCE_ANALYSIS` |
| `mpsc::channel()` — `query.rs:594`, приём `921-927`, `653-659` | game loop → Query worker, `Control` | Неограниченный | Worker забирает все сообщения за проход; если worker блокируется на сокете, очередь растёт — `NOT_MEASURED` | `SOURCE_ANALYSIS` |
| `mpsc::sync_channel(MAX_PENDING_FEEDS = 1024)` — `query.rs:61,595`, отправка `475-483,708-733`, приём `930-933` | game loop/logger → Query worker, `FeedMessage` | **1024, drop-on-full** | `try_send`; при `TrySendError::Full` строка **отбрасывается** и инкрементируется `dropped_feeds` (`AtomicUsize, Relaxed`). Game loop никогда не блокируется. Worker снимает счётчик `swap(0)` и пишет `log_hidden`; за проход обрабатывается не больше `MAX_FEEDS_PER_PASS = 64`. Потеря логов при всплеске — `ESTIMATED`, частота `NOT_MEASURED` | `SOURCE_ANALYSIS` |
| `mpsc::channel()` — `query.rs:597,911`, приём `653-659`, лимит `query.rs:59` | Query worker → game loop, `QueryEvent` | Неограниченный канал, но worker сам ограничивает `pending_events` до `MAX_PENDING_EVENTS = 1024` | События команд и server log разбираются game loop каждую итерацию; при лимите клиенту сообщают и отключают | `SOURCE_ANALYSIS` |
| `Condvar`, `Barrier`, `Semaphore`, `sync_channel` вне Query feed | — | — | Не найдены | `SOURCE_ANALYSIS` |

`Arc` используется только для разделения immutable данных или общего хендла (`Arc<Schema>`, `Arc<ColliderFile>`, `Arc<Metrics>`, `Arc<AtomicBool>`, `Arc<Host>`, `Arc<LoggerInner>`, `Arc<Shared>`, `Arc<Mutex<...>>`); `Rc` не встречается (`SOURCE_ANALYSIS`, перекрёстная проверка с отчётом 09).

---

## 5. Атомарные значения и OnceLock

### Атомарные значения (`SOURCE_ANALYSIS`)

| Место | Тип / порядок | Назначение |
|---|---|---|
| `crates/sl-metrics/src/lib.rs:13,53-56,62-75,143,150,159,163,218,259,309`; чтение `crates/sl-metrics/src/http.rs:68` | `AtomicU64`, `AtomicBool`, `Relaxed` | `Metrics`: гистограммы, `Counter`, `Gauge`, флаг `enabled`. Snapshot читается HTTP-потоком без блокировок |
| `main.rs:1258,1301,2104,2437,3745,3815` | `Arc<AtomicBool>`, `Relaxed` | Глобальный `shutdown` для key-refresh потока; сигнал выхода, не публикация данных |
| `console.rs:29-30,51-52,104-110,114,131` | `AtomicBool`, `Relaxed` | `LoggerInner.echo_stdout`, `ansi` |
| `tcp_console.rs:161-165,193,229-231,306,321,352,360` | `AtomicBool`, `Acquire`/`Release` | `Shared.connected`, `Shared.closing` LocalAdmin; корректная публикация факта закрытия между reader/writer и game loop |
| `query.rs:477,481,489,596,933` | `AtomicUsize`, `Relaxed` | `dropped_feeds`: счётчик переполненной очереди фидов; worker делает `swap(0)` за проход |
| `crates/sl-plugin-api/src/lib.rs:43-54` | `AtomicU64`, `Relaxed`, `try_update` | `NEXT_SUBSCRIPTION`, `NEXT_GROUP`; только регистрация плагинов, не event path |
| `crates/slrusted/src/slforge.rs:26,68,73,99-107` | `AtomicU8`, `Release`/`Acquire` | `GameApiContext.state`: `Ready`/`Unavailable`. **Это phase gate, не проверка потока** (§6) |
| `crates/slforge-inprocess/src/production.rs:113-120,213-215,227-235,295-334` | `AtomicBool`, `AtomicU8`, `Acquire`/`Release` | `Host.active`, `Host.reentrancy`; shutdown gate и защита от реентерации managed event; дополнительно проверяется `ThreadId` (`production.rs:118,213,227-235`) |
| `slforge/SLForge.InProcess/PluginManager.cs:20,23-31` | Обычный `int dispatchDepth`, **не atomic** | Запрет lifecycle-операций внутри callback; корректность держится на потоковой аффинности |

`NOT_MEASURED`: реальная доля atomic RMW в hot path не измерялась.

### OnceLock / LazyLock (`SOURCE_ANALYSIS`)

- `LOGGER: OnceLock<Logger>` — `main.rs:1071`, инициализация `main.rs:1967`; читается через `LOGGER.get()` в `log_color`/`send_code`.
- `CONSOLE_FEED: OnceLock<Mutex<Vec<String>>>` — `main.rs:1073,1968`.
- `HOST: OnceLock<(Hostfxr, libloading::Library)>` — `crates/slforge-inprocess/src/lib.rs:16,264-279`; библиотеки живут до выхода процесса.
- Trace-флаги через `get_or_init` (чтение env один раз, дальше lock-free чтение указателя): `crates/sl-game/src/session.rs:147,155,163,171,177,183`, `session/movement.rs:35`, `session/sss.rs:33`, `crates/sl-game/src/doors.rs:91`, `crates/sl-game/src/firearms/automatic.rs:35`, `crates/sl-physics/src/dynamics.rs:150,155`.
- `LazyLock` только в тестах: `crates/sl-game/src/scp049.rs:912`, `scp173.rs:914`, `scp096.rs:1112`, `scp106.rs:820`, `scp939.rs:996`, `scp0492.rs:669`; `fuzz/tests/schema_decoders.rs:12`.

`thread_local!`, `RwLock`, `Condvar`, `Rc` в рабочем коде не найдены (`SOURCE_ANALYSIS`).

---

## 6. Unsafe-конкурентность: `GameApiContext`, `ServiceContext`, направление Rust↔CLR

Это единственное место, где потокобезопасность **не обеспечивается типом или замком**, а держится на договоре «всё с серверного потока».

### 6.1 `GameApiContext` (`SOURCE_ANALYSIS` по коду, `ESTIMATED` по риску)

`crates/slrusted/src/slforge.rs:24-38`:

```rust
pub struct GameApiContext {
    host: Arc<Host>,
    state: AtomicU8,
    session: *mut Session,
    world: *mut World,
    server: *mut MirrorServer,
    players: *const Players,
    now: f64,
    player_generations: HashMap<u32, u32>,
    object_generations: HashMap<u32, u32>,
}
// SAFETY: only accessed on the server thread; raw pointers are set/cleared around safe sections.
unsafe impl Send for GameApiContext {}
unsafe impl Sync for GameApiContext {}
```

- `Runtime::enter_game_api` (`slforge.rs:526-539`) вызывается из game loop с `&mut Session`, `&mut World`, `&mut MirrorServer`, `&Players` (точки вызова `main.rs:2398,2625,2655,2983,3319,3415`) и сохраняет их адреса; `exit_game_api` обнуляет указатели и выставляет `Unavailable` (`slforge.rs:71-79`).
- `game_ctx()` (`slforge.rs:91-97`) создаёт `&'a mut GameApiContext` из `*mut ()` с неограниченным lifetime, не проверяя ни владельца, ни поток. `check_ready()` (`slforge.rs:99-107`) проверяет только `host.game_state_allowed()` и `AtomicU8 state`.
- `catch_unwind` оборачивает FFI-колбэки (`slforge.rs:109-397`), но он ловит панику, а не data race / UB.

`ESTIMATED`: `unsafe impl Send/Sync` здесь — не техническое средство синхронизации, а обещание, что чужих потоков не будет. Если managed-плагин вызовет Game API из потока CLR (async-продолжение, `Task.Run`, таймер), произойдёт:

- concurrent `&mut GameApiContext` и обращение к raw pointers, пока game loop одновременно мутирует `Session/World/MirrorServer` по `&mut`;
- potential dangling pointer, если вызов попал в окно между `exit_game_api`/`set` и повторным `set`, либо после `clear()`;
- potential stale generation handle (`object_generations` никогда не инкрементируется — `slforge.rs:272-276`), что усиливает последствия при рестарте сцены.

Это уже не только рассинхрон клиента, но и UB в Rust. `NOT_MEASURED`: происходят ли такие вызовы на реальных плагинах.

### 6.2 `ServiceContext` (`SOURCE_ANALYSIS` по коду, `ESTIMATED` по риску)

`crates/slrusted/src/slforge.rs:282-285`: `app: *mut GameApp`, `host: *const Host`. `service_call` (`slforge.rs:287-349`) и `service_drain` (`351-377`) делают `&mut *(ctx as *mut ServiceContext)` и `&mut *ctx.app` без замка и без проверки `ThreadId`; fallback на `host.call_managed_service` (`slforge.rs:324-338`) передаёт те же raw pointers дальше.

`ESTIMATED`: вызов service dispatch с потока CLR создаёт алиасинг `&mut GameApp` (BTreeMap сервисов, `VecDeque` events) одновременно с game loop; следствие — UB, а не просто недетерминированный результат. Отдельный риск — уже известный retry при `status == 3` (`slforge/SLForge.SDK/Services.cs:69-85`, `107-112`): мутирующий сервис вызывается дважды, а drain повторяется по уже опустошённой очереди (`crates/slforge-modules/src/lib.rs:271`).

### 6.3 Направление Rust → CLR: защита есть, с оговорками

`SOURCE_ANALYSIS`:

- `Host::check()` (`production.rs:227-235`) проверяет `active` и `owner: ThreadId`; через него идут command/player/connection/damage/set_game_api/shutdown. C# дублирует проверку `PluginManager.CheckThread()` (`PluginManager.cs:23-26`).
- `Host::damage` (`production.rs:295-313`) дополнительно выставляет `REENTRANT_EVENT_ONLY` и сбрасывает его в `Guard`; `game_state_allowed()` (`production.rs:331-334`) запрещает Game API внутри damage callback.
- **Оговорка:** `Host::call_managed_service` (`production.rs:336-363`) не вызывает `check()`. На C#-стороне поток проверяет только `PluginManager.CallAbiService` (`PluginManager.cs:174-180`), но не `SlForgeNative.Invoke` (`Services.cs:47-90`).

`ESTIMATED`: направление Rust→CLR в текущем коде достаточно защищено для синхронных event dispatch; риск концентрируется на service dispatch без `check()`.

### 6.4 Направление CLR → Rust: защиты нет

`SOURCE_ANALYSIS`:

- `SlForgeNative.Invoke` (`Services.cs:47-90`) и `DrainEvents` (`99-115`) не проверяют поток.
- `SlForgeGame.Ensure()` (`slforge/SLForge.SDK/Game.cs:37-48`) проверяет только `ApiReady`; static function pointers не объявлены `volatile`.
- C# `PluginManager.dispatchDepth` — обычный `int` (`PluginManager.cs:20`); потокобезопасность обеспечивается только аффинностью потока.
- `lock (EventGate)` в `Services.cs:44-45,95,117-141` защищает только managed-список обработчиков; сами обработчики вызываются **вне** замка (`Services.cs:132-136`).

`ESTIMATED`: в shipped C# коде нет явного `Task.Run`/`ThreadPool`, но примеры используют `async Task` (`slforge/examples/Weather.Module/WeatherModule.cs:25`, `UnifiedPlugin/UnifiedPlugin.cs:18-31`, `TaskCreationOptions.RunContinuationsAsynchronously` в `UnifiedPlugin.cs:10`), а сгенерированный SDK возвращает `Task<T>` через `Task.FromResult` (`crates/slforge-modules/src/bin/slforge-export.rs:222-240`), то есть `await` не гарантирует продолжения на серверном потоке. Отсюда:

| Что ломается при вызове не с game-loop потока | Риск |
|---|---|
| Game API via `GameApiContext` | Нет `ThreadId`, нет замка, есть raw pointers на живую сессию → UB + client desync |
| Service dispatch via `ServiceContext` | `&mut GameApp` без синхронизации → UB / corrupted events |
| Reentrancy gate | `AtomicU8` — плоский флаг без depth counter; вложенный event может оставить stale health/role (`crates/sl-game/src/session.rs:6509,6644-6649,6737/6743`; отчёт 10 §6.1) |
| Lifecycle unload | Нет epoch/refcount in-flight callbacks; `Reload = Unload + Load` может выгрузить ALC во время вызова (`PluginManager.cs:78-85`; отчёт 07 §10) |

`NOT_MEASURED`: реальная частота таких вызовов и их стоимость.

### 6.5 Связь с EXILED/LabAPI (из отчёта 11, `SOURCE_ANALYSIS` по внешним исходникам)

LabAPI dispatch синхронный на вызывающем потоке, без lock/Task/SynchronizationContext (`EventManager.cs:12-56`); EXILED использует приоритеты + FIFO snapshot через `ArrayPool` и MEC coroutines (`Event{T}.cs:41-53,226-339`, `mec.md:8`). Реальные плагины (`AnacondaFullRP/Enzo.cs:36-38,68-101`, `RealisticDamageModul/Handlers/EventHandlers.cs:115-211`) меняют живое игровое состояние и mutable static state без замков; документация EXILED прямо говорит, что traditional threading «will crash the server». `ESTIMATED`: сопоставление `BeforeDamage` → `Hurting` гипотетично. Вывод: **Parallel dispatch по умолчанию несовместим** с текущим контрактом плагинов; Background-работа возможна только как off-thread IO с marshalling в game-loop tick.

---

## 7. Rapier, CPU competition и границы одного потока

`SOURCE_ANALYSIS`:

- Rapier работает в game loop: `Dynamics::advance` (`crates/sl-physics/src/dynamics.rs:1068-1164`) вызывается через `Session::update_pickup_dynamics` (`crates/sl-game/src/session.rs:1150-1168`, вызов `session.rs:4831`), raycast/cast’ы читают тот же `PhysicsWorld` (`crates/sl-physics/src/lib.rs:1264-1280`, `session/hitreg.rs:300-305,363-368`). Parallel-фича не включена (§1). Фоновая загрузка `PhysicsWorld` — только на старте/рестарте, не per-tick.
- UDP-приём и отправка находятся в том же цикле: `driver.poll_receive` (`main.rs:2571`), разбор всех событий (`main.rs:2577-3374`), `driver.poll_send` (`main.rs:3377-3379`). `UdpHost::poll` вычитывает сокет до `WouldBlock` (`udp.rs:42-54`). Долгий gameplay/plugin tick задерживает и приём, и отправку.
- `build_round` полностью синхронный на game loop (`main.rs:1379-1929`, вызовы `2177-2187` и при рестарте `3444-3455`), хотя UDP-сокет уже создан (`main.rs:2142`); `driver.poll_*` во время сборки не вызывается. Auth fixed loop `while fixed_time + 0.02 <= now` без лимита подшагов (`main.rs:3511-3514`) может удлинить тик.

`ESTIMATED`: при `slforge.enabled = true` managed-плагины исполняются синхронно внутри game loop через FFI; потоки CoreCLR (GC/finalizer/thread pool/JIT) и game loop конкурируют за CPU. Query worker, LocalAdmin reader/writer, metrics endpoint и key refresh добавляют фоновую нагрузку, но не владеют игровым состоянием. `NOT_MEASURED`: реальное распределение CPU между Rust/CLR/network, число CLR-потоков, задержки сокета под нагрузкой.

---

## 8. Реалистичные ограничения параллелизма и prerequisite перед worker pool

`SOURCE_ANALYSIS` — game loop — это цепочка `&mut Session`, `&mut World`, `&mut MirrorServer` с жёсткими барьерами (подробно в отчёте 10 §5):

1. Collision arrival → `session.set_physics` → все запросы (`main.rs:3545-3577`, `session.rs:976-990`). Worker, стартовавший раньше, увидит старый/отсутствующий `PhysicsWorld`.
2. Chamber poses → movement sweeps (`session.rs:1040-1071` против `4853`).
3. Door/locker/chopper physics → sweeps (`session.rs:4837-4853`).
4. `effects.advance` → ticks/holsters (`session.rs:4765-4782`).
5. Movement → hitbox motion → abilities/Tesla (`session.rs:4853-4886`).
6. Firearms/hitreg видят physics до flush door ops; урон двери применяется позже (`session/hitreg.rs:671-679`, `main.rs:3637-3643`, `session/facility.rs:203-209`).
7. Replication barrier: `poll_send` до gameplay-мутаций (`main.rs:3377-3379`, `sl-net/src/world.rs:312-347`); изменения текущего кадра уходят в следующий.
8. Door changed two-pass (`main.rs:3578-3645`): pass 0 вызывает `update_with_doors` и flush, pass 1 только разбирает opened.

`ESTIMATED` — что необходимо исправить **до** введения пула воркеров:

1. **Physics snapshot/epoch.** `raycast` объявлен как `&self`, но работает по мутабельному миру; нужна immutable копия для reader-воркеров и явный barrier на `set_physics`/`sync_door_physics`.
2. **Разделение состояния и outbox.** Безопасные кандидаты — таймеры per-connection, read-only zone/room cache, cosmetic/stats sends; каждому воркеру нужен собственный outbox и детерминированный merge в game loop. Сейчас всё внутри одного `&mut Session`.
3. **Prepare/dispatch/commit для EventBus.** `EventBus::dispatch(&mut self, &mut E)` (`sl-plugin-api/src/lib.rs:150-158`) надо разделить на snapshot подписчиков, сбор proposals и финальный commit в Rust; `deal_damage` работает с копией health и держит `&mut MirrorServer` (`session.rs:6495-6664`), `kill_with_drops` кэширует роль (`session.rs:6021-6030,6174-6184`). Без этого параллелизм даст stale health/role.
4. **Typed EventContext вместо raw pointers.** `GameApiContext` + `enter_game_api/exit_game_api` заменяются контекстом с явной фазой, lifetime и проверкой потока в каждой точке входа; `AtomicU8 reentrancy` становится состоянием контекста, а не одним глобальным флагом.
5. **Проверка потока на CLR→Rust.** Добавить `ThreadId`/owner check в Game API и в `SlForgeNative.Invoke/DrainEvents/Subscribe`, static function pointers сделать atomic/однократно инициализируемыми; ввести epoch/refcount in-flight колбэков для unload/reload и владение ABI-буферами (`ESTIMATED`, отчёт 07 §10).
6. **Идемпотентность ABI.** Устранить overload `not_found` (`crates/slforge-modules/src/lib.rs:235,248`) и retry мутирующего сервиса при `status == 3` (`Services.cs:69-85`).
7. **Совместимость плагинов.** Придерживаться sequential priority/FIFO семантики EXILED/LabAPI; Parallel разрешить только явно помеченным чистым handler’ам; Background — только off-thread IO с marshalling в tick. Не допускать «тихую замену» Harmony-патчей event’ами (отчёт 11 §7).
8. **Измеримость.** Сначала добавить per-phase/per-plugin тайминги и счётчики (§9); только потом сравнивать архитектуры.

`SOURCE_ANALYSIS`: грубый coarse-grained `Mutex<Session>` «решением» не является — он сериализует тот же самый граф зависимостей и добавит contention на hottest path, не убрав барьеры. `NOT_MEASURED`: выигрыш от любого из пунктов не оценивался.

---

## 9. План измерений (заполнители, измерения не проводились)

`NOT_MEASURED`: текущий аудит статический. Все magnitudes ниже — заполнители; ни одно значение не получено.

### 9.1 Инструментарий (на базе существующих точек)

- Уже есть `metrics.record(Probe::NetPoll | NetSend | Events | GameTick | RoundBuild)` в `main.rs:2573,3376,3379,3455,3648` и атомарные `Histogram`/`Counter`/`Gauge` (`crates/sl-metrics/src/lib.rs:53-75,143,159,218`); экспорт через `sl-metrics/src/http.rs:47-77`.
- Добавить per-phase scoped timers `<PHASE_TIMERS_TBD>`: console/query/config, receive, event drain, plugin dispatch, send, auth fixed, prepare-map, door pass 0/1, `update_with_doors`, flush, post-tick, metrics.
- Добавить счётчики на стороне сервера `<COUNTERS_TBD>`: ожидание/удержание блокировок (`outputs`, `subscriptions`, `CONSOLE_FEED`), глубину всех mpsc-каналов из §4, `dropped_feeds`, `dropped_events` (сейчас `take_dropped_events()` не вызывается — отчёт 07 §5.2), число догоняющих шагов `auth.fixed_update`, стоимость `entity_states` в разрезе `objects × connections`, длительность `build_round`, задержку плагинных колбэков по каждому плагину.
- OS/CLR profiling: `<PROFILER_TBD>` (Windows ETW/WPA или Linux `perf`/eBPF) и `<CLR_PROFILER_TBD>` (например `dotnet-counters`), один прогон на конфигурацию; точные инструменты и версии `<TBD>`.
- Attribution oracle: сравнить client-visible output с reference dumps `<ORACLE_DATASET_TBD>` до и после любого изменения параллелизма.

### 9.2 Матрица сценариев

| Ось | Значения |
|---|---|
| Сборка | `cargo build --release -p slrusted` — `<BUILD_ID_TBD>` |
| Игроки / соединения | `<PLAYER_COUNT_TBD>`, `<CONNECTION_COUNT_TBD>` |
| Seed карты | `<SEED_TBD>` (fixed set) |
| Сеть | `config.network.tickrate = <TICKRATE_TBD>`; packet loss/latency profile `<NET_PROFILE_TBD>` |
| SLForge | `enabled = false` и `enabled = true`, plugin set `<PLUGIN_SET_TBD>` |
| Query | disabled / enabled, `<QUERY_CLIENT_COUNT_TBD>` |
| Console | stdin / LocalAdmin, log burst `<LOG_BURST_TBD>` |
| Режим | active gameplay / idle / fast restart |
| Длительность прогона | `<DURATION_TBD>` |
| Железо/ОС | `<HOST_TBD>`, `<OS_TBD>`, CPU affinity `<AFFINITY_TBD>` |

### 9.3 Что снимать и как интерпретировать

- p50/p95/p99 для phase duration, frame time, UDP poll gap, send tick jitter — `<VALUES_TBD>`; **не подставлять числа из этого документа**.
- Lock wait/hold для всех замков из §3 и глубина всех каналов из §4 — `<VALUES_TBD>`; отдельно проверить гипотезу «`Mutex<FeedSubscriptions>` — основной узел» и «`LoggerInner.outputs` — общая точка для всех логгеров».
- Потери: `dropped_feeds`, `dropped_events`, качество логов при burst — `<VALUES_TBD>`.
- CPU split Rust / CLR / network / GC, число CLR-потоков, managed allocation rate — `<VALUES_TBD>`.
- Duration `build_round`, время, пока UDP-сокет не опрашивается, число догоняющих `auth.fixed_update` шагов — `<VALUES_TBD>`.
- Коррелировать с client-visible симптомами (desync/disconnect) через oracle dumps; пороги приёмки `<THRESHOLDS_TBD>`.

`ESTIMATED`: только после заполнения этой матрицы можно принимать решение о worker pool; до этого любые оптимизации остаются гипотезами.

---

## 10. Краткая сводка достоверности

| Утверждение | Статус |
|---|---|
| Один game thread владеет `Session`/`World`/`MirrorServer`; нет global `Mutex<Session>` | `SOURCE_ANALYSIS` |
| Нет rayon/crossbeam/tokio/parking_lot, нет UDP-потока, Rapier serial | `SOURCE_ANALYSIS` |
| Перечисленные потоки и точки их `spawn` | `SOURCE_ANALYSIS` |
| Перечисленные замки, каналы, atomics и OnceLock | `SOURCE_ANALYSIS` |
| lock-order notes и качественная оценка напряжений | `SOURCE_ANALYSIS` + `ESTIMATED` |
| Состав/число CLR-потоков, наличие async-продолжений плагинов на чужих потоках | `ESTIMATED` |
| Реальные contention, queue depth, latency, CPU split, выигрыш от параллелизма | `NOT_MEASURED` |
