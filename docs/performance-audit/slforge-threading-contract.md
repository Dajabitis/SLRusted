# SLRusted: контракт потоков и владения для SLForge

**Проект решения (draft).** Документ подготовлен только статическим чтением репозитория
`D:\SLRusted-new-main` и отчётов `perf-audit/07`, `09`, `10`, `11` (09/10 — для границ тика и
синхронизации). Сборки, тесты, запуск сервера, замеры, завершение процессов и запись в репозиторий
не выполнялись.

**Обозначения:** `SOURCE_ANALYSIS` — факт прочитан в исходнике/документе с указанием `file:line`
(пути без префикса — от корня репозитория); `PROPOSAL` — предлагаемый контракт, в коде его ещё нет;
`ESTIMATED` — качественный вывод без измерений; `NOT_MEASURED` — число/задержка не получена и
намеренно не выдумывается; `UNVERIFIED` — утверждение не перепроверено. Внешние ссылки на
EXILED/LabAPI/AnacondaFullRP взяты из отчёта 11 (`SOURCE_ANALYSIS` внутри того отчёта); в этом
проходе они не перечитывались и являются вторичными.

---

## 1. Фиксированные ограничения (не обсуждаются и не меняются proposals)

1. **In-process CoreCLR, один хост на процесс.** `SOURCE_ANALYSIS`: hostfxr/`nethost` живёт в
   `HOST: OnceLock` с `HOST_INIT: Mutex<()>` (`crates/slforge-inprocess/src/lib.rs:14-17`,
   `257-286`); `Host::start` разрешает entry points и вызывает `StartHost` в том же процессе
   (`crates/slforge-inprocess/src/production.rs:138-224`); ABI строго `== 1`
   (`production.rs:147-153`). Нет child process, IPC-транспорта и JSON/stdin-stdout моста:
   `README.md:45-52`, `docs/slforge-architecture.md:3-6`.
2. **Один авторитетный мир.** `SOURCE_ANALYSIS`: Rust владеет состоянием; `sl-net::World` — сетевые
   объекты, `sl-game::Session` — игровые системы; SLForge не создаёт второй мир/ECS
   (`docs/slforge-architecture.md:10-12`). Вся симуляция — в `run()` на потоке `main`
   (`crates/slrusted/src/main.rs:1963`, цикл `2379-3859`), gameplay-обновления держат
   `&mut session/world/driver.mirror` (`main.rs:3518-3645`; отчёт 09 §1, отчёт 10 §1).
3. **Прямой Rust↔C# FFI, без очереди команд на каждый FFI-вызов.** `SOURCE_ANALYSIS`: function
   pointers `UnmanagedCallersOnly` (`production.rs:30-99`, `146-192`), `GameApi` как C-структура
   из 6 указателей (`production.rs:94-111`, `slforge/SLForge.SDK/Game.cs:25-35`), бинарный service
   ABI (`slforge/SLForge.SDK/Services.cs:39-90`, `docs/slforge-architecture.md:31-37`). Команда
   `Host::command` — Immediate synchronous FFI call, не очередь (`production.rs:237-250`).
4. **C# — основной язык плагинов; объявлены и Rust-, и C#-модули.** `SOURCE_ANALYSIS`: C# SDK-плагины
   и `SLForgeModule` (`README.md:47-59`, `docs/slforge-plugin-lifecycle.md:49-51`), collectible ALC
   на плагин (`slforge/SLForge.InProcess/PluginManager.cs:255-276`); статически линкованные Rust
   сервисы/модули — `crates/slforge-modules/src/lib.rs:95-130`, генератор C# SDK —
   `docs/slforge-architecture.md:54-59`.
5. **Глобального `Mutex<Session>` и per-FFI command queue нет и не планируется.** `SOURCE_ANALYSIS`:
   поиск `Mutex<Session`/`RwLock<Session`/`Mutex<World`/`thread_local!`/`par_iter`/`rayon` в
   `crates/` не дал совпадений; доступ к стейту идёт через raw pointers, а не через мьютекс
   (`crates/slrusted/src/slforge.rs:24-38`). Отчёт 09 §1/§6 и отчёт 10 §6.7 фиксируют это как
   текущую модель.
6. **Один владелец потока.** `SOURCE_ANALYSIS`: Rust `Host.owner: ThreadId` фиксируется при старте
   (`production.rs:117-129`, `212-215`) и проверяется в `Host::check` (`227-235`); C# фиксирует
   `Environment.CurrentManagedThreadId` (`PluginManager.cs:15`, `23-26`).

`ESTIMATED`: CoreCLR создаёт собственные GC/finalizer/thread pool потоки; их точный состав и
количество из Rust-кода не видны — `NOT_MEASURED` (отчёт 09 §3, §6).

---

## 2. Действующий контракт (как есть, `SOURCE_ANALYSIS`)

| Механизм | Факт и citation | Граница/пробел |
|---|---|---|
| Owner ThreadId на Rust `Host` | `production.rs:117-129`, `227-235`; применяется в `command` `237-250`, `player` `252-266`, `connection` `268-276`, `damage` `295-296`, `set_game_api` `366-369`, `shutdown` `376-385` | `Host::call_managed_service` (`336-363`) не вызывает `check()` — проверки потока, `active` и `game_state_allowed` там нет |
| Managed thread check | `PluginManager.cs:15`, `23-26`; `CheckLifecycle` тоже зовёт `CheckThread` (`27-31`); `CallAbiService` проверяет поток (`174-180`) | `SlForgeNative.Invoke/DrainEvents/Subscribe` (`Services.cs:47-115`) и `SlForgeGame` static API (`Game.cs:37-48`) потока не проверяют |
| Последовательный `EventBus` | `HashMap<TypeId, Vec<Subscription>>`, `FnMut(&mut dyn Any) + Send + Sync` (`sl-plugin-api/src/lib.rs:43-67`); приоритет по убыванию, стабильный порядок равных (`95-120`); `dispatch(&mut self, &mut E)` вызывает всех подряд (`149-158`) | dispatch не останавливается после `cancel` (комментарий `149`, тест `290-310`); возвращает `handlers.len()` |
| Последовательный `PluginManager` | `Ids` = `plugins.Keys.Order(...).ToArray()` на каждое событие (`PluginManager.cs:21`, используется `94/112/133/152`); `Connection/ConnectionOpening/Player/Damage` — `foreach` с per-plugin `try/catch` (`87-165`) | Нет `Task`/`Parallel`/очереди; managed-хост подписан с приоритетом `0` (`production.rs:389-430`, а именно `394`, `428`) |
| Reentrancy flag | `REENTRANT_ALLOWED/EVENT_ONLY: u8` (`production.rs:113-114`); `Host::damage` ставит `EVENT_ONLY` на синхронный вызов и сбрасывает `Guard` (`295-329`); `game_state_allowed()` пускает только `ALLOWED` (`331-334`) | Плоский флаг, без depth counter: вложенный dispatch не различается (отчёт 09 §6.1, отчёт 10 §6.1). C#-уровень — `dispatchDepth: int` (`PluginManager.cs:20`, `27-31`), запрет lifecycle (`205-214`) |
| Game API window | `GameApiContext` с `set/clear` (`slforge.rs:24-38`, `55-79`), `check_ready()` = `host.game_state_allowed()` + `state == Ready` (`91-107`); `enter_game_api/exit_game_api` (`526-539`) | `check_ready()` не проверяет ThreadId; окно выставляется вручную в избранных точках main loop (отчёт 07 §8.1) |
| Raw pointers + `unsafe Send/Sync` | `*mut Session/*mut World/*mut MirrorServer/*const Players`, `unsafe impl Send + Sync` с оговоркой «only accessed on the server thread» (`slforge.rs:24-38`); `ServiceContext` с `*mut GameApp` (`282-285`) | Корректность держится на аффинности; при вызове с потока CLR возможен unsynchronized доступ — `ESTIMATED`, `NOT_MEASURED` (отчёт 09 §6) |
| `BeforeDamage` restriction | Событие конструируется и dispatch’ится внутри `Session::deal_damage` при `&mut self`, `&mut MirrorServer` (`session.rs:6495-6504`, `6643-6649`); результат применяется до `AntiScp207` и `apply_damage` (`6649-6664`) | Game API в колбэке закрыт и флагом, и отсутствием окна: `docs/slforge-events.md:26-30`, `docs/slforge-architecture.md:39-45`. Экспоненция: события `ConnectionOpened/Closed` идут вне окна (отчёт 07 §3) |
| Таймаута нет | `Host::damage` — синхронный `extern` вызов без дедлайна (`production.rs:295-315`); `PluginManager.Damage` — `foreach` без `Task`/`CancellationToken` (`PluginManager.cs:146-165`); конфиг отвергает `event_timeout_ms` (`crates/sl-config/src/lib.rs:441-449`, тест `952`); docs прямо говорят, что in-process код остановить нельзя (`docs/slforge-events.md:26-27`, `docs/slforge-plugin-lifecycle.md:76-77`) | `README.md:49-51` утверждает timeout — расхождение с кодом и документами; тестовый `Thread.Sleep(1500)` (`slforge/tests/FixturePlugin/Fixture.cs:37`) — только фикстура, не production |

Дополнительно `SOURCE_ANALYSIS`: все managed-колбэки синхронны; исключения ловятся и пишутся в
`Console.Error` (`PluginManager.cs:101/120/141/161`, `production.rs:394-397`), Rust-паники — через
`catch_unwind` (`slforge.rs:109-397`). Это не sandbox: `docs/slforge-architecture.md:17`,
`docs/slforge-inprocess-prototype.md:86-87`.

---

## 3. Три предлагаемые модели исполнения (`PROPOSAL`)

Модели — это контракт на будущее; в коде SLRusted `Sequential/Parallel/Background` не реализованы
(отчёт 11 §1). Все три работают при ограничениях §1: один мир, один владелец потока, прямой FFI.

### 3.1 Sequential — режим по умолчанию, совместимость EXILED/LabAPI

- `PROPOSAL`: dispatch строго на серверном потоке, в детерминированном порядке: приоритет
  плагина/подписчика, затем registration order (FIFO при равном приоритете). Обоснование —
  `SOURCE_ANALYSIS (report 11)`: EXILED `Event<T>` хранит `priority` и даёт FIFO при равенстве
  (`...\EXILED\Exiled.Events\Features\Event{T}.cs:41-53`, `125-158`), snapshot через `ArrayPool` и
  per-handler `try/catch` (`226-283`); LabAPI вызывает `GetInvocationList()` в `foreach` без
  lock/async (`...\LabAPI\LabApi\Events\EventManager.cs:12-56`), per-event priority нет
  (`CustomHandlersManager.cs:9-38`), приоритет плагина только при enable
  (`PluginLoader.cs:148`, `198-211`).
- `PROPOSAL`: изменение event args и `cancel` должно произойти до продолжения game path; все
  обработчики вызываются даже после cancel (сохранить текущее поведение
  `sl-plugin-api/src/lib.rs:149`, отчёт 07 §3); исключение одного плагина не прерывает обход.
- `PROPOSAL`: concurrency **только по явному opt-in**. Модель обязана либо разрешить чтение игрового
  состояния внутри damage-колбэка через безопасный read-only контекст, либо явно объявить такие
  плагины unsupported — половинчатый вариант запрещён (отчёт 11 §7).
- `SOURCE_ANALYSIS (report 11)`: реальный AnacondaFullRP подписан на EXILED `Hurting` с priority 100
  (`...\AnacondaFullRP\Exo\Enzo.cs:41-51`) и меняет game/static state прямо в handler
  (`Enzo.cs:68-101`, `Modules\RealisticDamageModul\Handlers\EventHandlers.cs:115-211`).

### 3.2 Parallel — только для явно потокобезопасных систем

- `PROPOSAL`: включается только для систем с объявленными read/write sets и изолированным
  состоянием; обычные плагины в Parallel **не переводятся**. `SOURCE_ANALYSIS (report 10 §4, §6.7)`:
  P0 (receive/event drain, `deal_damage`/`kill`, door ops flush, movement sweeps, `poll_send`)
  строго последовательны; P1 — кандидаты только после immutable snapshot и отдельных outbox;
  P2 (hitreg, effect ticks, firearm outbox, role switch, round) — без oracle-сравнения не трогать.
- `PROPOSAL`: scoped context на worker: immutable snapshot данных, собственный outbox, никаких
  `*mut Session/World/MirrorServer` и никаких global game API вызовов из worker'а. Scheduler
  respects barьеры тика: collision arrival → door/chamber sync → movement → hitbox motion →
  abilities; `poll_send` до gameplay; door changed pass 0/1
  (`main.rs:3377-3379`, `3545-3577`, `3578-3645`, `4837-4854`; отчёт 10 §5).
- `PROPOSAL`: результаты worker'ов.merge детерминированно по priority/ID до single commit в Rust;
  расхождения read/write set или попытка писать в чужой set — ошибка, не «тихий» fallback.
- `SOURCE_ANALYSIS (report 11)`: parallel по умолчанию несовместим с реальными плагинами:
  `Enzo.cs:36-38`, `PluginLoader.cs:36` — mutable static без lock; `HintExtensions.cs:35-37` —
  исключение, а не правило. Допуск только для помеченных чистых handler'ов.

### 3.3 Background — файлы, БД, тяжёлые вычисления

- `PROPOSAL`: off-thread только IO/CPU, не влияющий напрямую на игровое состояние; результат
  кладётся в bounded result queue с epoch и применяется на явно обозначенной safe point тика
  (фазы 1 и post-tick из отчёта 10 §2: `main.rs:2381-2551`, `3650-3657`; либо в launchpad окне
  Game API `main.rs:2623-2642` по отчёту 07 §8.1).
- `PROPOSAL`: background-код не вызывает Game API и не держит Rust-указатели; результат — owned
  value + epoch плагина; если epoch устарел (unload/reload/round), результат отбрасывается.
- `SOURCE_ANALYSIS (report 11)`: рабочий шаблон уже есть в production-плагине — `Task.Run` для
  файлового IO, затем `Timing.RunCoroutine(...)` и мания на main thread
  (`...\AnacondaFullRP\Audio\AudioService.cs:40-52`, `93-103`), тик через `Timing.WaitForOneFrame`
  (`Modules\CoreTickModule\TickDispatcher.cs:55`, `71-89`). MEC — не потоки:
  `...\EXILED\docs\articles\plugins\mec.md:8,16`; traditional threading «will crash the server».
- `PROPOSAL`: async-продолжение по умолчанию **не** влияет на текущее damage-решение; если плагин
  хочет влиять, он обязан вернуть proposal в следующую фазу commit (отчёт 11 §7).

---

## 4. `BeforeDamage`, reentrancy и владение состоянием (`PROPOSAL`)

### 4.1 `EventContext` с фазой

`EventContext { phase: Prepare | Dispatch | Commit, snapshot: EventSnapshot, proposals: Vec<EventProposal>, depth: u32, plugin_epoch: u64, round_epoch: u64, deadline: Option<CooperativeDeadline> }`.
`deadline` — только кооперативная подсказка, которую плагин проверяет сам; никакое численное
время и никакой kill in-process не предполагаются (`NOT_MEASURED`, `docs/slforge-events.md:26-27`).

1. **prepare:** под заимствование `&mut EventBus` (`sl-plugin-api/src/lib.rs:150`) берётся
   стабильный snapshot подписчиков (аналог EXILED `ArrayPool` snapshot — отчёт 11 §3) и immutable
   `EventSnapshot` (victim/attacker/damage/cancelled, generation, epoch). С него снимается
   `&mut MirrorServer` (шина лежит внутри сервера: `crates/sl-net/src/server.rs:140-166`, `197-199`,
   отчёт 07 §10.4).
2. **dispatch:** плагины получают `EventContext` в фазе `Dispatch` и возвращают proposals
   (`delta`, `absolute`, `cancel`), а не пишут в event напрямую. Сегодня C# пишет
   `value.Damage/Cancelled` после каждого плагина (`PluginManager.cs:154-160`) — это и нужно
   заменить. Исключения изолируются по-прежнему.
3. **commit:** Rust один раз детерминированно применяет merge-результат к исходному `BeforeDamage`
   внутри `Session::deal_damage`, **до** `AntiScp207` и `apply_damage` и после снятия заимствований
   (`session.rs:6495-6504`, `6643-6664`; отчёт 07 §10.1-10.2).

### 4.2 Детерминированный merge и cancel semantics

- `PROPOSAL`: порядок merge = `(priority DESC, plugin id ASC, registration order ASC)`; это
  эмулирует текущий последовательный «последний записавший выигрывает» и сохраняет
  `cancel` как записываемое поле (плагин может и снять cancel), а не как безусловный OR.
- `PROPOSAL`: все handler'ы вызываются даже после cancel (сохранить `lib.rs:149`, тест `290-310`);
  cancel применяется только при commit — `Outcome::Nothing, 0.0` до `AntiScp207`
  (`session.rs:6646-6647`). Sentinel instant-kill сохраняется, если значение не менялось
  (`production.rs:316-327`, `sl-plugin-api/src/lib.rs:229-230`, `260-273`).
- `PROPOSAL`: при Parallel и Background proposals.sort/merge выполняется в Rust, а не в C#;
  конфликтующие delta без объявленного write set — отклоняются.
- `SOURCE_ANALYSIS`: актуальный game path в LabAPI — `OnHurting → IsAllowed → ApplyDamage → Hurt →
  Dying`, аргументы mutable (`PlayerHurtingEventArgs.cs:15,17`, `PlayerStats.cs:149-177`, report 11
  §2); mapping `BeforeDamage` → `Hurting` — `ESTIMATED` (report 11 §6, §8).

### 4.3 Depth counter вместо плоского флага

- `PROPOSAL`: `AtomicU8 reentrancy` (`production.rs:113-114`, `295-334`) заменяется на
  `EventContext.depth` (+ явную фазу) с `guard`, который уменьшает depth в `Drop`; `game_state_allowed()`
  становится функцией от контекста и depth, а не одного глобального `u8`. C#
  `dispatchDepth: int` (`PluginManager.cs:20`, `27-31`) связывается с тем же epoch/depth.
- `SOURCE_ANALYSIS`: плоский флаг не различает вложенные события; при вложенном dispatch внешний
  `deal_damage` может записать stale health — риск описан в отчёте 09 §6.1 и отчёте 10 §6.1,
  `NOT_MEASURED`. Сегодня однопоточное `&mut Session` это исключает.
- `PROPOSAL`: никаких дублирующих `&mut`-ссылок на `Session`/`World`/`MirrorServer`: один commit
  в Rust, C# получает только snapshot и proposals; Game API — read-only через handle в
  разрешённой фазе (или явно unsupported).

### 4.4 Явно отвергнутые варианты

- `PROPOSAL`: **не** вводить global `Mutex<Session>` (или `RwLock<Session>`) — это сломает модель
  одного владельца, добавит reentrancy-deadlock и не даст детерминизма (§1, отчёт 09 §1).
- `PROPOSAL`: **не** делать per-FFI command queue как замену прямого вызова — `Host::command`
  остаётся синхронным (`production.rs:237-250`); общая очередь invocation только ускорит
  накопление stale-состояния и скроет владельца. Background result queue — отдельный механизм,
 не «command queue», и она drain’ится только в safe point.
- `PROPOSAL`: не «просто добавить lock» вокруг `GameApp`/`GameApiContext`: `unsafe impl Send/Sync`
  на raw pointers (`slforge.rs:24-38`) остаётся корректным только при аффинности; нужен typed context.

---

## 5. Владение ABI между фазами (`PROPOSAL`, база — `SOURCE_ANALYSIS`)

### 5.1 Сегодня: заимствование на время синхронного вызова

- `SOURCE_ANALYSIS`: `NativeDamage` — 24-байтный `#[repr(C)]` стековый объект
  (`production.rs:15-22`, layout test `435-439`), `NativeConnectionOpening` — 8 байт (`24-28`);
  C# копирует структуру и пишет результат обратно (`EntryPoint.cs:140-166`).
- `SOURCE_ANALYSIS`: строки/массивы — `byte* + len` под `fixed`, caller-owned output
  (`Services.cs:47-90`, `docs/slforge-architecture.md:27-29`); docs prototype прямо фиксирует
  «borrowed only during a call, no implicit ownership transfer»
  (`docs/slforge-inprocess-prototype.md:80-82`). Сохранять эти указатели между фазами нельзя.

### 5.2 Нужно: owned buffers и два этапа service call

- `PROPOSAL`: payload, переживающий `prepare → dispatch → commit`, должен быть owned:
  либо GC-safe `byte[]` с явными `abi_version/size/epoch/payload_len` и копией результата,
  либо Rust-аллоцированный буфер с refcount/release хендлом; deadline владения — commit или
  откат по epoch. Пустой/rejected payload не оставляет нативного указателя в C#.
- `SOURCE_ANALYSIS`: сегодня retry при `status == 3` делает мутирующий вызов дважды
  (`Services.cs:69-85`; пример мутации — `slforge-modules/src/lib.rs:306-328`), а `DrainEvents`
  повторяет уже опустошённый drain (`Services.cs:99-112`, `slforge-modules/src/lib.rs:253-271`,
  `crates/slrusted/src/slforge.rs:351-377`) — события молча теряются; `take_dropped_events()`
  (`lib.rs:274-276`) не вызывается. `PROPOSAL`: size query без side effects → execute, либо
  owned buffer с ёмкостью; разделить коды `not_found` для сервиса и метода (`lib.rs:235`, `248`).
- `PROPOSAL`: любые output-указатели проверяются по `len`, finite/diapason и owner до commit,
  как сейчас делает `Host::damage` (`production.rs:316-327`).

### 5.3 Generational handles: object generation, round/epoch

- `SOURCE_ANALYSIS`: `EntityHandle(uint id, uint generation)` (`Game.cs:5-14`), Rust
  `Handle { id, generation }` (`production.rs:78-83`); player generation заполняется и инкрементится
  (`slforge.rs:81-88`, `540-545`; вызовы на disconnect/round restart — `main.rs:3337`, `3433`).
- `SOURCE_ANALYSIS`: object generation вставляется один раз и **никогда не инкрементируется**
  (`slforge.rs:256-280`); README прямо указывает: «generational handles need additional lifecycle
  checks» (`README.md:63-67`), хотя `docs/slforge-architecture.md:47-52` обещает обратное.
- `PROPOSAL`: bump object generation при destroy/scene reload/restart и добавить round/server epoch
  в handle; валидация на каждый вызов против живого objects/world. Источник требования —
  `docs/slforge-inprocess-prototype.md:83-85`: «ID plus generation and a round/server epoch tied
  to the existing authoritative lifecycle; do not retain entity pointers or introduce a second
  authoritative component registry». Event IDs остаются transient (`sl-plugin-api/src/lib.rs:232-233`,
  `docs/slforge-events.md:14-15`).

### 5.4 Epoch выгрузки плагина для in-flight колбэков

- `SOURCE_ANALYSIS`: `dispatchDepth` — простой `int` (`PluginManager.cs:20`, `27-31`);
  `Reload = Unload + Load` (`78-85`); `Unload` запрашивает `context.Unload()` (`59-76`, `255-276`),
  GC не гарантирован (`docs/slforge-plugin-lifecycle.md:74-75`). Отложенный commit несовместим с
  выгрузкой ALC «посередине».
- `PROPOSAL`: каждый плагин получает `epoch`; `prepare` захватывает epoch, `commit`/release —
  отпускает; `unload/reload` отклоняется, пока есть in-flight proposals (как сейчас lifecycle
  отклоняется при `dispatchDepth != 0`, `PluginManager.cs:27-31`, но с явным счётчиком и для
  Background results). Host trampolines живут весь процесс, handler'ы снимаются до запроса unload
  (`docs/slforge-inprocess-prototype.md:77-79`).
- `PROPOSAL`: results старого epoch отбрасываются; `Context.Get<T>` не должен создавать новые
  подписки при каждом вызове без `Dispose` (`PluginManager.cs:237-249`, генератор
  `slforge-export.rs:201-209`) — иначе epoch не защитит от утечки ALC (`ESTIMATED`).

---

## 6. Учёт production-плагинов (`SOURCE_ANALYSIS (report 11)` / `PROPOSAL` / `UNVERIFIED`)

- **Sequential как база.** Реальные plugin APIs — последовательные: LabAPI `EventManager.cs:12-56`,
  `CustomHandlersManager.cs:9-38`; EXILED priority+FIFO+snapshot `Event{T}.cs:41-53`, `125-158`,
  `226-283`. AnacondaFullRP использует priority 100 (`Enzo.cs:41-51`), `PluginPriority.Higher`
  (`Plugin.cs:45`). Любой Parallel by default ломает эту семантику → только opt-in.
- **MEC — не потоки.** `mec.md:8,16`: traditional threading «will crash the server»; EXILED async
  handler уходит в `Timing.RunCoroutine` (`Event{T}.cs:267`, `327`), а не в synchronous вызов.
  Background-результаты обязаны возвращаться на main thread (шаблон `AudioService.cs:40-52`,
  `93-103`; `TickDispatcher.cs:55`, `71-89`).
- **Hurting мутирует живое состояние.** `PlayerHurtingEventArgs.cs:15,17`;
  `PlayerStats.cs:149-177`; `Enzo.cs:68-101` (static `ExoskeletonHealth`, `ev.Amount`, cancel);
  `EventHandlers.cs:115-211` (armor/injuries/router, cancel/amount). Мutable static без lock —
  `Enzo.cs:36-38`; `ConcurrentDictionary` в `HintExtensions.cs:35-37` — исключение. Текущий запрет
  Game API в `BeforeDamage` (`docs/slforge-events.md:28-30`) конфликтует: либо read-only context +
  proposal-мутации в Sequential, либо честный unsupported-список. `ESTIMATED`: mapping
  `BeforeDamage` → `Hurting` гипотетический.
- **Масштаб AnacondaFullRP.** `TickDispatcher.cs:26-108` (static tick events + per-subscriber
  try/catch), `AudioService.cs` (off-thread IO), `Exo`, `RealisticDamageModul` (большой damage
  handler). Нагрузка SLForge под таким плагином — `NOT_MEASURED`.
- **Harmony.** EXILED `Patcher.cs:36,66,85-117`, `Hurting.cs:34-71` патчат managed IL; в SLRusted
  нет managed IL для inline-патча (`docs/slforge-harmony-compatibility.md:3-7`). Эмуляция
  конкретных патчей на Rust-side или явная unsupported-политика; «тихая замена event’ом»
  запрещена.
- **Явный `UNVERIFIED` список (из отчёта 11 §8):** disable-order LabAPI; исходники
  `RaCustomMenu-master`, `AudioPlayerApi`, `HintServiceMeow`, `ASS-LabAPI`, `KittsMenuSystem`;
  claim про `AnacondaWardrobe\Config.cs`; момент завершения EXILED async coroutine относительно
  game event; порядок LabAPI `OnHurting` vs EXILED Harmony transpiler и порядок между Harmony
  патчами; `SynchronizationContext.Current`; поведение SLForge под нагрузкой. Mapping
  `BeforeDamage → Hurting` — `ESTIMATED`. `NOT_MEASURED`: порядок LabAPI/EXILED, задержки, частота
  конфликтов, число потоков CLR. Никаких выдуманных таймингов в этом документе нет.

---

## 7. Критерии приёмки и план измерений (`PROPOSAL`; измерения — `NOT_MEASURED`)

### 7.1 Критерии приёмки

1. **Владение и аффинность:** все мутации игры — на серверном потоке; новый контракт не вводит
   child host, IPC, global `Mutex<Session>` и per-FFI command queue. Проверка потока/epoch есть
   на **всех** путях FFI, включая сегодняшние пробелы: `Host::call_managed_service`
   (`production.rs:336-363`), `SlForgeNative.Invoke/DrainEvents/Subscribe` (`Services.cs:47-115`),
   `SlForgeGame` static API (`Game.cs:37-48`), service dispatch `slforge.rs:282-285`.
2. **Детерминизм:** одинаковый набор плагинов и вход → одинаковый результат; приоритет + registration
   order; параллельные handler'ы не включаются без opt-in и объявленных read/write sets; результат
   Background-задачи применяется только в безопасной точке тика.
3. **`BeforeDamage`:** вызываются все handler'ы; cancel и sentinel `KILL` сохраняются; один commit
   до `AntiScp207`/`apply_damage`; прямых записей в `Session` из C# нет; вложенный dispatch
   восстанавливает depth; stale health/role невозможны.
4. **ABI/жизненный цикл:** ни один borrowed pointer не переживает вызов; повтор при `status == 3`
   не дублирует эффект и не теряет events; `dropped_events` наблюдаем; generation объекта
   инкрементится, round/epoch проверяется; unload/reload блокируется при in-flight epoch;
   proxy-подписки не дублируются.
5. **Совместимость:** сценарии AnacondaFullRP-типа (priority 100, мутация args, cancel) работают в
   Sequential или честно помечены unsupported; Harmony-зависимые плагины — в явном unsupported
   списке; README/PLAN/docs обновлены в том же изменении (`AGENTS.md`: README/PLAN в одной правке).
6. **Тесты:** unit-тесты на module level + тесты с `data/`, которые skip, если данных нет; тест,
   который падал бы до исправления (flat reentrancy, потеря events, stale handle). `cargo fmt`,
   чистый `cargo clippy --workspace --all-targets`, `cargo test --workspace` — обязательны.

### 7.2 План измерений (проводится отдельно, владельцем; в этом audits не выполнялось)

- `SOURCE_ANALYSIS`: существующие точки — `Probe::NetPoll` (`main.rs:2573`), `Events` (`3376`),
  `NetSend` (`3379`), `RoundBuild` (`3455`), `GameTick` (`3648`); они не атрибутированы плагинам
  (отчёт 07 §10.11). `NOT_MEASURED`: какие-либо значения этих probes.
- `PROPOSAL`: добавить счётчики/таймеры по фазам `prepare/dispatch/commit`, per-plugin ID, invalid
  response, dropped events (`take_dropped_events()` сейчас не читается,
  `slforge-modules/src/lib.rs:274-276`), epoch rejection, unload failure, глубину depth и размер
  result queue; не смешивать их с общим `Probe::Events`.
- `PROPOSAL`: сравнить три конфигурации на одном и том же воспроизводимом наборе плагинов/клиентской
  нагрузке: SLForge disabled → Sequential → Sequential+opt-in Parallel/Background. Источник
  эталона — oracle dumps и те же сценарии damage/door/hitreg; каждый прогон фиксирует конфиг и
  версию сборки. Клиент в этом аудите не запускался и запускаться не будет.
- `PROPOSAL`: отчитываться распределениями и счётчиками (например, percentiles, max, overload
  events), **без предзаданных чисел**; любые пороги accept/refire задаются владельцем после
  получения данных. `NOT_MEASURED`: выигрыш от параллелизма, contention, latency, throughput.
- `PROPOSAL`: критерии отката — расхождение с oracle, недетерминированный damage-результат,
  принятие stale handle, потеря event, двойной эффект мутирующего сервиса, попытка мутации игры
  из background потока. При любом из них модель откатывается, а не «дописывается lock».

---

### Итог

`SOURCE_ANALYSIS`: текущий контракт — один CLR, один хост-поток, прямой синхронный FFI,
последовательный dispatch, плоский reentrancy flag, Game API только в ручном окне и raw pointers
с `unsafe Send/Sync`; таймаута нет, хотя `README.md:49-51` утверждает обратное.
`PROPOSAL`: рабочим решением является Sequential по умолчанию + `EventContext` с фазами,
depth counter, детерминированным merge proposals, owned ABI-буферами и generational handles
с round/epoch; Parallel и Background — только как явный opt-in с объявленными наборами данных
и safe points. `NOT_MEASURED`: стоимость любого варианта не измерена и в документе не выдумана.
