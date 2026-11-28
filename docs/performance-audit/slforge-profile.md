# SLForge / in-process managed runtime — профиль производительности (static audit)

**Статус документа:** `SOURCE_ANALYSIS` (код/документы); количественные выводы — `ESTIMATED` / `NOT_MEASURED`.  
**Дата аудита:** 2026-11-28.  
**Репозиторий:** `D:\SLRusted-new-main` (для SLForge-профиля сборки/тесты/сервер/измерения не запускались).  
**Основные источники:** `C:\Users\Finor\AppData\Local\Temp\opencode\perf-audit\07-slforge.md` (primary), `09-threading-locks.md`, `11-exiled-labapi-semantics.md`, `12-allocations-copies.md`. Важные цитаты сверены с текущим кодом.

## Легенда статусов

| Статус | Значение |
|---|---|
| `SOURCE_ANALYSIS` | Утверждение следует из кода/конфига/документации; указаны `file:line`. |
| `ESTIMATED` | Правдоподобный вывод по структуре кода; без runtime-профиля. |
| `NOT_MEASURED` | Количественная метрика не измерена в этом аудите. |

## 1. Архитектура

`SOURCE_ANALYSIS`. SLForge — in-process managed plugin host, встроенный в процесс сервера SLRusted; отдельного child process / IPC нет.

- **Один CoreCLR в процессе.** Host загружает `nethost`/`hostfxr`, инициализирует runtime config и получает unmanaged delegates через `get_function_with_unmanaged_callers_only` (`crates/slforge-inprocess/src/lib.rs:14-17,257-286`; `crates/slforge-inprocess/src/production.rs:145-192`). ABI version проверяется (`production.rs:147-153`, `slforge/SLForge.InProcess/EntryPoint.cs:241-242`).
- **Collectible ALC на плагин.** Каждый plugin load создаёт `PluginLoadContext(...): AssemblyLoadContext(isCollectible: true)` (`slforge/SLForge.InProcess/PluginManager.cs:255-276`). `SLForge.SDK` резолвится из host/default context, shared assemblies проверяются по имени/FullName/SHA256 (`PluginManager.cs:182-203,255-266`). Unload — `OnDisabled` + `Remove(scope)` + `context.Unload()` (`PluginManager.cs:68-76`), без принудительного GC.
- **Последовательный Rust `EventBus` и C# `PluginManager`.** Rust bus: `HashMap<TypeId, Vec<Subscription>>`, dispatch по `&mut self`, handler’ы вызываются последовательно; отмена не прерывает обход (`crates/sl-plugin-api/src/lib.rs:65-67,149-158,167-190,239-282`). C# dispatch тоже последовательный: `CheckThread()`, `dispatchDepth++/--`, обход `Ids` (sorted keys) с `try/catch` на каждый handler (`PluginManager.cs:20-31,87-165`).
- **Прямой FFI, не IPC.** Rust вызывает managed delegates напрямую; C# вызывает Rust callbacks/Game API через function pointers/`[UnmanagedCallersOnly]` (`production.rs:40-111,278-329,336-363`; `slforge/SLForge.InProcess/EntryPoint.cs:51-239`; `slforge/SLForge.SDK/Game.cs:25-116`).
- **Включение/конфиг.** `SlForgeSettings { enabled, host, nethost, plugins }`, `deny_unknown_fields`, default `enabled=false`; `event_timeout_ms` отсутствует и отклоняется конфигом (`crates/sl-config/src/lib.rs:441-465,910,943-952`). Runtime стартует только при `enabled=true` (`crates/slrusted/src/slforge.rs:408-411`).

## 2. Hot path урона: SLForge disabled vs enabled

### 2.1 SLForge disabled

`SOURCE_ANALYSIS` / `ESTIMATED`.

1. `Session::deal_damage(...)` проходит обычные проверки и модификаторы урона, формирует `BeforeDamage` и вызывает `server.plugin_events().dispatch(&mut event)` (`crates/sl-game/src/session.rs:6495-6649`).
2. Если bus пуст для `BeforeDamage`, `EventBus::dispatch` делает lookup в `HashMap<TypeId, Vec<Subscription>>` и сразу возвращает 0 (`crates/sl-plugin-api/src/lib.rs:150-153`). Cancel не срабатывает, damage применяется дальше (`session.rs:6646-6664`).
3. **Стоимость disabled path:** минимум hash lookup + отсутствие managed callbacks. `ESTIMATED`: overhead малый относительно остального damage pipeline, но в этом аудите не измерялся (`NOT_MEASURED`).

### 2.2 SLForge enabled

`SOURCE_ANALYSIS` / `ESTIMATED`.

| Шаг | Что происходит | Код | Статус |
|---|---|---|---|
| 1 | Rust создаёт `BeforeDamage`, dispatch в `EventBus` | `session.rs:6643-6645`, `sl-plugin-api/src/lib.rs:149-158` | `SOURCE_ANALYSIS` |
| 2 | Handler, зарегистрированный `Host::attach`, берёт `Host::check()` (active + owner thread), копирует `NativeDamage` (24B, `#[repr(C)]`), ставит reentrancy guard `REENTRANT_EVENT_ONLY` | `production.rs:114-120,295-315,435-439` | `SOURCE_ANALYSIS` |
| 3 | Синхронный FFI call в managed `HostDamage` | `production.rs:314-315`, `EntryPoint.cs:154-166` | `SOURCE_ANALYSIS` |
| 4 | C# валидирует pointer/range, формирует `BeforeDamageEvent`, вызывает `PluginManager.Damage` | `EntryPoint.cs:154-166` | `SOURCE_ANALYSIS` |
| 5 | `PluginManager.Damage`: `CheckThread`, `dispatchDepth++`, сортирует `Ids` (`OrderBy+ToArray`), создаёт event object на каждый plugin, вызывает `OnBeforeDamage`, ловит exceptions, пишет обратно `Damage/Cancelled` | `PluginManager.cs:21,146-165` | `SOURCE_ANALYSIS` |
| 6 | Возврат в Rust: проверка status/cancelled range/finite damage, clamp `MAX_PLUGIN_DAMAGE`, restore reentrancy guard | `production.rs:316-329`, `sl-plugin-api/src/lib.rs:229-230,260-273` | `SOURCE_ANALYSIS` |
| 7 | Rust применяет cancel/damage и продолжает обычный damage pipeline (`AntiScp207`, `apply_damage`, etc.) | `session.rs:6646-6664` | `SOURCE_ANALYSIS` |

**Важно:** dispatch синхронный и выполняется на server thread. `Host::check()` запрещает вызовы с чужого `ThreadId` для damage/command/player/connection API (`production.rs:227-235`). Game API разрешён только когда Rust выставил `Ready` и reentrancy не `REENTRANT_EVENT_ONLY` (`slforge.rs:55-79,99-107,526-539`; `production.rs:331-334`).

## 3. Конкретные источники overhead

Все количественные оценки ниже — `ESTIMATED / NOT_MEASURED`; точные ns/bytes/GC pauses не измерялись.

| Источник | Где видно | Почему это overhead | Статус |
|---|---|---|---|
| Пустой/минимальный dispatch path при disabled SLForge | `session.rs:6643-6649`, `sl-plugin-api/src/lib.rs:150-153` | Даже без handler’ов `BeforeDamage` создаётся и bus делает `HashMap` lookup по `TypeId`. | `ESTIMATED`, `NOT_MEASURED` |
| Atomics + `ThreadId` checks | `production.rs:118-120,227-235,305-315,331-334`; `PluginManager.cs:23-31` | На каждый host call проверяются `active`, owner thread, reentrancy; в C# — thread/lifecycle guard. | `ESTIMATED`, `NOT_MEASURED` |
| Копирование/материализация `NativeDamage` | `production.rs:16-22,298-327,435-439`; `EntryPoint.cs:154-166` | Rust копирует payload в `repr(C)` struct; C# читает/валидирует/пишет обратно поля. Дёшево по отдельности, но на hot damage path. | `ESTIMATED`, `NOT_MEASURED` |
| `Ids` sort + alloc на каждый event | `PluginManager.cs:21,94,112,133,152` | `plugins.Keys.OrderBy(..., StringComparer.Ordinal).ToArray()` создаёт новую sorted array на каждый dispatch. | `SOURCE_ANALYSIS`, `NOT_MEASURED` |
| Event objects на каждый handler/plugin dispatch | `PluginManager.cs:114,133,152-157` | Новый `BeforeDamageEvent`/другие event args создаются при dispatch; в damage path — один объект на событие, но dispatch сам по себе allocation-prone. | `ESTIMATED`, `NOT_MEASURED` |
| 4096-byte buffers + always-drain | `Services.cs:53-90,99-115` | `SlForgeNative.Invoke` выделяет `byte[4096]` output buffer и после успешного call всегда делает `DrainEvents()`, который тоже выделяет `byte[4096]` и может парсить/dispatch’ить events. Это добавляет FFI/allocations даже при отсутствии service events. | `SOURCE_ANALYSIS`, `NOT_MEASURED` |
| LINQ + lock под `EventGate` | `Services.cs:44-46,95,117-141,164,169` | `DrainEvents` берёт snapshot handlers через `Where(...).ToArray()` под `lock`; subscribe/unsubscribe/reset тоже используют lock. На частых service calls/event drains это contention/alloc источник. | `ESTIMATED`, `NOT_MEASURED` |
| stderr/console I/O при ошибках | `production.rs:394-398`; `PluginManager.cs:101,120,141,161` | Ошибки handler’ов пишутся в `Console.Error`/stderr. Не hot path при нормальной работе, но может стать latency spike при ошибочном плагине. | `SOURCE_ANALYSIS`, `NOT_MEASURED` |
| ABI/service serialization | `slforge.rs:287-397`; `slforge-modules/src/lib.rs:253-276`; `Services.cs:47-90,201-219` | UTF-8 conversion, `Vec<u8>`/`byte[]` копии, `AbiWriter.ToArray()`, `ReadOnlySpan/ToArray()` при drain/dispatch. | `ESTIMATED`, `NOT_MEASURED` |

## 4. Документированные дефекты, влияющие на performance/correctness

| Дефект | Влияние | Доказательство | Статус |
|---|---|---|---|
| Нет timeout для `BeforeDamage`; README противоречит коду | Correctness/operability: долгий/зависший handler блокирует server thread; документация обещает timeout. | README обещает timeout: `README.md:50`. Реальный путь синхронный: `production.rs:295-329`, `PluginManager.cs:146-165`. В `SlForgeSettings` нет timeout; `event_timeout_ms` отклоняется: `sl-config/src/lib.rs:441-465,952`. | `SOURCE_ANALYSIS` |
| Mutating service может быть повторён при `status == 3` | Correctness/data integrity: повторный вызов может применить side effect дважды. | `SlForgeNative.Invoke` при `status==3` увеличивает buffer и повторяет тот же call: `Services.cs:69-85`. Контракт Rust `write_out` использует `3` как “buffer too small”: `slforge.rs:379-397`. | `SOURCE_ANALYSIS` |
| Retry `DrainEvents` при `status == 3` теряет события | Correctness: потеря событий/наблюдаемости. | C# drain повторяет вызов после `status==3`: `Services.cs:107-115`. Rust `service_drain` сначала `app.drain_events()` (очередь очищается), затем сериализует и может вернуть `3` через `write_out`: `slforge.rs:351-397`, `slforge-modules/src/lib.rs:253-272`. | `SOURCE_ANALYSIS` |
| Перегруженный `not_found` | Correctness/API semantics: “service not found” и “method not exported” смешаны; fallback может маскировать ошибки. | Rust service lookup возвращает `not_found` для отсутствующего service и для неэкспортированного method: `slforge-modules/src/lib.rs:232-251`. Rust FFI fallback на managed service делает это для любого `code == "not_found"`: `slforge.rs:322-338`. | `SOURCE_ANALYSIS` |
| `dropped_events` не читается/не репортится | Observability/correctness: silent drop service events. | Счётчик инкрементируется и есть `take_dropped_events()`, но в репозитории нет внешнего потребителя кроме определения: `slforge-modules/src/lib.rs:129,267,274-276`. | `SOURCE_ANALYSIS` (по grep), `NOT_MEASURED` по фактическому runtime-impact |
| Generation для object handles никогда не bump’ается | Correctness/safety: stale object handle может совпасть по `net_id` после reuse/recreate сценария. | Player generation bump есть: `slforge.rs:81-88,540-545`. Object handle берёт/вставляет generation=1 и не увеличивает: `slforge.rs:33,51,256-280`. README уже отмечает ограничение: `README.md:65`. | `SOURCE_ANALYSIS` |
| `Get<T>()` создаёт proxy на каждый вызов для `[SlForgeService]` | Performance/allocation + semantics: лишние allocations; proxy может быть не тем же объектом/жизненным циклом, который ожидал плагин. | `Context.Get<T>()`: если service не зарегистрирован как instance, но тип помечен `SlForgeServiceAttribute`, создаёт `Activator.CreateInstance(typeof(T))` и возвращает новый proxy: `PluginManager.cs:237-249`. | `SOURCE_ANALYSIS`, `NOT_MEASURED` |

## 5. Managed allocation/GC design

`SOURCE_ANALYSIS` / `ESTIMATED` / `NOT_MEASURED`.

- **Что относительно stack/pinned/fixed:** FFI structs для event payload передаются как blittable/value data (`NativeDamage`, `NativeConnectionOpening`, handles/args structs). C# использует `fixed` для byte buffers в service calls/drain (`Services.cs:55-87,104-115`; `production.rs:15-28,46-76,435-439`).
- **Что heap-allocated в managed hot/warm paths:** `byte[4096]` buffers в `Invoke/DrainEvents`, `ToArray()` копии результата, `BeforeDamageEvent`/другие event args, `Ids.OrderBy(...).ToArray()`, строки/byte arrays при ABI decode/dispatch, LINQ snapshots handler’ов (`PluginManager.cs:21,146-165`; `Services.cs:53-141,201-219`).
- **GC/CLR режим:** явная конфигурация GC/server GC в репозитории не обнаружена этим обзором; фактический режим зависит от runtime/env. `NOT_MEASURED`.
- **Production allocation metrics отсутствуют.** Есть только prototype/benchmark scaffolding (`Runtime` probe/benchmark delegates, FixturePlugin), но не production counters для alloc/GC/FFI на живом сервере. `NOT_MEASURED`.
- **`StopHost` не форсирует GC.** Он останавливает managed host, сбрасывает dispatch/API и очищает manager; `GC.Collect/WaitForPendingFinalizers` не вызываются (`EntryPoint.cs:225-239`; `Services.cs:159-165`; `Game.cs:43`). Collectible ALC unload может быть отложен runtime’ом — `SOURCE_ANALYSIS` + docs note.

## 6. План измерений (все пункты — placeholders, NOT_MEASURED)

> Ниже только план. В этом аудите измерения не выполнялись.

| ID | Что измерить | Как | Метрика/артефакт | Статус |
|---|---|---|---|---|
| M1 | Overhead `BeforeDamage` disabled vs enabled | Микробенч/инструментированный server loop: N damage events с `slforge.enabled=false/true`, без плагинов и с no-op plugin. | ns/event, p50/p95/p99, CPU cycles. | `NOT_MEASURED` placeholder |
| M2 | Per-plugin handler time | Добавить временные scoped timers вокруг `PluginManager.Damage/Player/Connection/ConnectionOpening` и вокруг каждого plugin handler. | ns/plugin, ns/event, max handler time, count. | `NOT_MEASURED` placeholder |
| M3 | FFI counts/rates | Счётчики: Rust->C# event calls, C#->Rust Game API calls, `Invoke/DrainEvents`, `status==3` retries, `dropped_events`. | calls/sec, calls/event, retries, drops. | `NOT_MEASURED` placeholder |
| M4 | Managed allocations | `dotnet-counters`/EventPipe GC/AllocationTick или `GC.GetAllocatedBytesForCurrentThread` в диагностическом режиме; сравнить no-op и real plugins. | bytes/event, allocs/event, Gen0/1/2 counts. | `NOT_MEASURED` placeholder |
| M5 | GC pauses | `dotnet-trace` (`gc-verbose`/`gc-collect`) или PerfView/EventPipe во время damage burst. | pause ms, % pause time, heap size. | `NOT_MEASURED` placeholder |
| M6 | Queue/drain behavior | Инструментировать `GameApp.events` depth, drain size, `dropped_events`, `status==3` drain retries. | max queue depth, drops, retry count, bytes drained. | `NOT_MEASURED` placeholder |
| M7 | ALC unload latency | Тест reload/unload циклов с диагностическим GC/heap snapshot после `StopHost`/reload. | time-to-unload, managed heap delta, alive assemblies. | `NOT_MEASURED` placeholder |
| M8 | Threading/concurrency audit for Game API | Runtime asserts/logging на `ThreadId` для всех FFI entries + stress test custom plugins. | violations count, stack traces. | `NOT_MEASURED` placeholder |

## 7. Приоритеты

| Приоритет | Тема | Почему | Статус |
|---|---|---|---|
| P0 | Timeout/watchdog для sync managed callbacks (`BeforeDamage` прежде всего) | Синхронный plugin callback может блокировать server thread; документация сейчас вводит в заблуждение. | `SOURCE_ANALYSIS` |
| P0 | Убрать небезопасные retry semantics (`Invoke` status 3; `DrainEvents` status 3) | Риск двойного side effect и потеря событий. | `SOURCE_ANALYSIS` |
| P1 | Наблюдаемость: per-plugin timing, FFI counters, dropped events, alloc/GC metrics | Сейчас нет production данных; любые performance claims остаются `NOT_MEASURED`. | `NOT_MEASURED` gap |
| P1 | Уточнить/исправить контракты `not_found`, object handle generation, `Get<T>` proxy lifecycle | Семантические дефекты могут проявляться как correctness bugs и скрытые alloc/behavior issues. | `SOURCE_ANALYSIS` |
| P2 | Снизить allocation churn в managed dispatch (`Ids` cache, reuse buffers, avoid LINQ/ToArray in hot paths) | Вероятный Gen0/CPU overhead на частых событиях/service calls. | `ESTIMATED`, `NOT_MEASURED` |
| P2 | Явная стратегия unload/GC для collectible ALC | Reload/unload без forced GC может удерживать память дольше ожидаемого; нужен измеренный операционный контракт. | `SOURCE_ANALYSIS`, `NOT_MEASURED` |

## Короткие выводы

- SLForge — in-process CoreCLR host: прямой FFI, один runtime, collectible ALC, последовательные Rust/C# dispatchers. `SOURCE_ANALYSIS`.
- Hot damage path при включенном SLForge добавляет sync Rust->C# callback, проверки thread/reentrancy, сортировку plugin IDs, event object и запись результата обратно. `SOURCE_ANALYSIS`.
- Главные количественные overhead’ы (allocations, GC, FFI cost) правдоподобны, но в этом аудите не измерены. `ESTIMATED/NOT_MEASURED`.
- Самые важные дефекты: отсутствие timeout при обещании в README, retry mutating service на `status==3`, потеря events при `DrainEvents` retry, перегруженный `not_found`, silent `dropped_events`, object handle generation не bump’ается, `Get<T>` создаёт proxy заново. `SOURCE_ANALYSIS`.
