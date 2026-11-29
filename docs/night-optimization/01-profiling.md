# 01 — Точное профилирование SLRusted

Дата: 2026-11-29  
Ветка: `opt/night-01-profiling`  
База: `7956bc3`  
Статус: инструментарий реализован; замеров игрового сервера в этой фазе не проводилось.

## Проблема

Существующие средства давали быстрый, но приблизительный взгляд на производительность:

- `sl-metrics` хранит 64 логарифмических ведра, поэтому p50/p95/p99 — это верхние
  границы ведёр, а не значения из измерений;
- в Prometheus `_sum` накапливается целое число наносекунд, остаток от деления
  теряется, а гистограмма по-прежнему не восстанавливает исходные сэмплы;
- `Metrics::timed()` в коде нигде не вызывается, замеры в `main.rs` делаются вручную;
- `physics-profiler` собирается только в отдельном example и не влияет на серверный бинарник;
- у SLForge нет таймингов, а доступные ETW/WPR не имели воспроизводимого harness
  с точными перцентилями.

Из-за этого нельзя было ответить на вопросы вида «каков реальный p99 кадра»,
«сколько времени ушло в ожидание, а не в CPU» и «сколько байт скопировал конкретный
прогон».

## Почему существующего подхода недостаточно

1. Гистограмма теряет форму распределения до интерпретации результата.
2. Одно число `mean` не различает синхронную работу и ожидание блокировки.
3. Инклюзивное время не показывает, сколько времени потратил именно код scope
   без вложенных вызовов.
4. Нет разделения «стоимость инструментария» и «стоимость обычного кода»:
   профилирование должно полностью отсутствовать в стандартной сборке.

## Файлы

| Файл | Назначение |
|---|---|
| `crates/sl-profiling/Cargo.toml` | Новый crate, `profiling` выключен по умолчанию; example требует фичу. |
| `crates/sl-profiling/src/lib.rs` | Публичный API, `is_enabled()`. |
| `crates/sl-profiling/src/clock.rs` | Монотонные часы и CPU-часы Windows/Linux. |
| `crates/sl-profiling/src/span.rs` | RAII spans, потоковый стек, inclusive/exclusive CPU, wait, deadline. |
| `crates/sl-profiling/src/collector.rs` | Per-thread буферы, глобальный сбор только в `collect_records()`. |
| `crates/sl-profiling/src/alloc.rs` | Счётчики аллокаций и явных копий; `CountingAllocator`. |
| `crates/sl-profiling/src/stats.rs` | Точные nearest-rank процентили по сырым сэмплам. |
| `crates/sl-profiling/src/report.rs` | CSV/JSON экспорт и `ReportGuard`. |
| `crates/sl-profiling/src/bin/sl-profile-harness.rs` | Воспроизводимый harness для внешних команд. |
| `crates/sl-profiling/examples/profiling_demo.rs` | Демо со вложенными spans и global allocator. |
| `crates/slrusted/Cargo.toml` | Опциональная зависимость и feature `profiling`. |
| `crates/slrusted/src/main.rs` | Feature-gated spans в существующих точках замера. |
| `docs/night-optimization/01-profiling.md` | Этот отчёт. |

Корневой `Cargo.toml` не изменялся: `members = ["crates/*", ...]` уже подхватывает новый crate.

## Что изменилось в измерительном пути

- `begin()` без фичи `profiling` — константный no-op, `SpanGuard` не имеет полей,
  сборщики не регистрируются, атомарные счётчики не компилируются.
- Имена и категории scope — `'static str`; выделение памяти происходит только при
  закрытии span и только в profiling-сборке.
- Стек span-ов и буфер записей — thread-local. Глобальная блокировка берётся только
  при `collect_records()`/`ProfileData::collect()`, то есть вне hot path.
- `Drop` span-а никогда не паникует: при рекурсивном логировании или завершении потока
  сэмпл отбрасывается.
- wall и CPU читаются из разных источников. wait = wall − thread CPU; это верхняя
  оценка ожидания для конкретного потока, а не диагноз причины.
- exclusive CPU = inclusive CPU − сумма inclusive CPU непосредственных дочерних
  span-ов на том же потоке.
- Процентили считаются по всем сырым сэмплам методом nearest-rank, без интерполяции
  и без ведёр. В JSON можно сохранить сырые span-ы и прогоны.
- `CountingAllocator` не устанавливается библиотекой; его объявляет только отдельный
  profiling-бинарник через `#[global_allocator]`.

## Интеграция в сервер

Spans добавлены только вокруг уже существующих замеров `sl_metrics::Probe`,
без переписывания цикла, `Session`, `World` и игровой логики.

| Scope | Точка в `crates/slrusted/src/main.rs` | Существующий Probe |
|---|---|---|
| `frame` | начало/конец итерации | `Probe::Frame` |
| `net_poll` | `driver.poll_receive` | `Probe::NetPoll` |
| `events` | разбор `poll_event()` | `Probe::Events` |
| `net_send` | `driver.poll_send` | `Probe::NetSend` |
| `round_build` | `build_round` | `Probe::RoundBuild` |
| `auth_fixed` | фиксированные шаги авторизации | — |
| `game_tick` | игровой тик | `Probe::GameTick` |
| `preauth` | `preauth.tick` | `Probe::Preauth` |

Отчёт пишется автоматически при выходе из цикла, если задан
`SLRUSTED_PROFILE_OUT`; `ReportGuard` открывается до цикла, поэтому любые `return`
внутри него тоже производят файлы `slrusted.json` и `slrusted.csv`.
Необязательный `SLRUSTED_PROFILE_FRAME_DEADLINE_MS` задаёт дедлайн для scope `frame`;
превышения попадают в колонки `deadline_misses`/`deadlines_checked`.

## Сложность и накладные расходы

- `begin()`: O(1), без аллокаций и без блокировок; чтение часов только при включённой фиче.
- Закрытие span: O(1) плюс аллокация двух строк и запись в per-thread `Mutex`.
- `summarize()`: O(n log n) по числу сэмплов из-за сортировки; память O(n).
- `collect_records()`: один проход по registry и по каждому thread-local буферу.
- Стандартная production-сборка: ноль записей, ноль атомарных счётчиков, вызовов часов
  и блокировок в hot path.

## Тесты

- `nearest_rank_percentiles_are_exact`, `nearest_rank_does_not_interpolate_or_round_down`,
  `summary_reports_all_requested_quantiles_and_sum` — точность процентилей.
- `csv_rows_mark_exact_percentiles`, `json_escapes_names_and_can_omit_raw_spans`,
  `writes_both_files`, `report_guard_writes_on_drop`,
  `disabled_report_guard_creates_nothing` — форматы экспорта и поведение `ReportGuard`.
- `nested_spans_record_inclusive_and_exclusive_cpu`,
  `sleeping_span_reports_wait_separately_from_cpu`,
  `deadline_miss_is_recorded_only_when_exceeded` — учёт CPU/wait и дедлайнов.
- `counters_track_live_bytes`, `copy_counter_is_explicit` — явные счётчики.
- `disabled_build_has_no_collected_records` — проверка нулевой стоимости без фичи.
- `safe_label_replaces_separators`, `summary_csv_marks_exact_percentiles`,
  `report_json_has_valid_metadata_objects` — harness.

## Проверки

Все команды запускались через `D:\SLRusted-night\run-locked.ps1`, чтобы не конфликтовать
с другими worktree. Результаты:

| Команда | Результат |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy -p sl-profiling --all-targets` с `RUSTFLAGS='-D warnings'` | exit 0 |
| `cargo clippy -p sl-profiling --features profiling --all-targets` с `RUSTFLAGS='-D warnings'` | exit 0 |
| `cargo test -p sl-profiling` | 11 + 2 + 0 тестов, exit 0 |
| `cargo test -p sl-profiling --features profiling --all-targets` | 15 + 3 + 0 тестов, exit 0 |
| `cargo check -p slrusted --features profiling` | exit 0 |
| `cargo run -p sl-profiling --features profiling --example profiling_demo -- target/sl-profile 2000` | 6000 span-ов, 3 scope, `allocator.enabled=true`, exit 0 |
| `sl-profile-harness ... --repeat 5 --raw cmd /c exit 0` | 5 прогонов, JSON разобран `ConvertFrom-Json`, exit 0 |

Контрольный harness-прогон с командой `cmd /c exit 0` дал точные значения по wall:
p50 = 10 976 400 нс, p95 = 11 270 000 нс, p99 = 11 270 000 нс, max = 11 270 000 нс.
Это проверка самого механизма измерений, а не производительность сервера.

Флаг `-D warnings` передаётся через `RUSTFLAGS`: PowerShell-обёртка `run-locked.ps1`
теряет разделитель `--`, поэтому `cargo clippy ... -- -D warnings` не работает в этом
окружении. Harness тоже принимает команду без `--`, если обёртка его съела.

## Достоверность измерений

- wall: `std::time::Instant`, монотонные часы.
- CPU: `GetThreadTimes`/`GetProcessTimes` на Windows; `clock_gettime` и `/proc/<pid>/stat`
  на Linux. Разрешение указано в JSON.
- Windows FILETIME имеет шаг 100 нс, но обновление счётчика планировщиком может быть
  реже; для очень коротких span-ов CPU может быть 0.
- wait вычисляется вычитанием потокового CPU из wall и включает вытеснение, сон,
  блокирующие syscall-ы и ожидание других потоков процесса.
- Внешний harness опрашивает CPU дочернего процесса не реже 200 мкс; его `cpu_ns`
  и `wait_ns` точны с такой гранулярностью. Внутренние spans не имеют этого ограничения.
- `CountingAllocator` добавляет atomics на каждую аллокацию и предназначен только для
  отдельного profiling-прогона, не для сравнения со стандартной сборкой.
- Никакой игровой клиент не запускался; сетевой протокол, физика и игровая семантика
  не изменялись, поэтому утверждений об ускорении игры в этом отчёте нет.

## Команды воспроизведения

```powershell
# Все тяжёлые вызовы идут через общий замок сборки.
& D:\SLRusted-night\run-locked.ps1 cargo fmt --all -- --check
$env:RUSTFLAGS = '-D warnings'
& D:\SLRusted-night\run-locked.ps1 cargo clippy -p sl-profiling --all-targets
& D:\SLRusted-night\run-locked.ps1 cargo clippy -p sl-profiling --features profiling --all-targets
Remove-Item Env:RUSTFLAGS
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-profiling
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-profiling --features profiling --all-targets

# Демо вложенных span-ов и аллокационного счётчика.
& D:\SLRusted-night\run-locked.ps1 cargo run -p sl-profiling --features profiling --example profiling_demo -- target/sl-profile 2000

# Воспроизводимый harness внешней команды (сначала собрать бинарник).
& D:\SLRusted-night\run-locked.ps1 cargo build -p sl-profiling --bin sl-profile-harness
& D:\SLRusted-night\run-locked.ps1 D:\SLRusted-night\target\debug\sl-profile-harness.exe --out target/sl-profile --label demo --warmup 2 --repeat 10 --raw cmd /c exit 0

# Сервер с профилированием; отчёт появится при завершении процесса.
$env:SLRUSTED_PROFILE_OUT = "target/sl-profile"
$env:SLRUSTED_PROFILE_FRAME_DEADLINE_MS = "20"
& D:\SLRusted-night\target\release\slrusted.exe --offline --port 7777
```

Артефакты профилирования остаются под `target/sl-profile/` и не коммитятся.

## ETW/WPR и managed-диагностика

```powershell
wpr -start CPU -start VirtualAllocation -start FileIO -start DiskIO
# запустить нужный прогон сервера/нагрузки
wpr -stop target/perf/cpu.etl
wpa target/perf/cpu.etl
```

ETL хранить вне git, например под `target/perf/`. `wpr.exe` и `wpa.exe` доступны;
`dotnet-trace`, `dotnet-counters`, `dotnet-dump` и PerfView в окружении не найдены,
поэтому для managed-стороны это только инструкции, а не результаты измерений.
Если managed-инструменты появятся:

```powershell
dotnet-trace collect -p <pid> --providers Microsoft-DotNETCore-SampleProfiler
dotnet-counters monitor -p <pid> --process-env-duration 30
dotnet-dump collect -p <pid> -o target/perf/managed.dmp
```

## Карта дальнейшего внедрения

Эти точки не изменялись в этой фазе, но являются следующими кандидатами:

| Точка | Файл | Что можно измерить |
|---|---|---|
| `Session::update_with_doors` | `crates/sl-game/src/session.rs` | обновление игроков и дверей |
| `Session::deal_damage` | `crates/sl-game/src/session.rs` | урон, ragdolls, рассылка |
| `World::entity_states` | `crates/sl-net/src/world.rs` | стоимость репликации |
| `Host::receive` | `crates/litenet/src/host.rs` | разбор датаграмм |
| `Dynamics::advance` | `crates/sl-physics/src/dynamics.rs` | шаг физики |
| SLForge dispatch | `crates/slforge-inprocess/src/production.rs`, `slforge/SLForge.InProcess/PluginManager.cs` | время плагинов |

## Риски

- Добавление span-ов меняет порядок чтения часов в hot path; при включённой фиче
  это ожидаемые накладные расходы, при выключенной — код удалён компилятором.
- Дочерний span учитывает только иерархию на одном потоке; асинхронная работа в
  других потоках попадёт в wait родителя, а не в exclusive CPU.
- `ReportGuard` пишет файлы в `Drop`; при аварийном завершении процесса отчёт отсутствует.
- Размер JSON с `raw_spans` растёт линейно с числом кадров; для долгих прогонов
  следует выключать raw export или ограничивать число итераций.
- Несколько процессов могут писать в один каталог; используйте разные `--label`.

## Конфликты и совместимость

- Работа ведётся только в worktree `D:\SLRusted-night\01-profiling`, ветка
  `opt/night-01-profiling`, без merge/rebase/push.
- Общие документы проекта (`README.md`, `PLAN.md`, `AGENTS.md`, `CLAUDE.md`,
  `STATUS.md`) не трогались.
- `sl-metrics` не изменялся и не дублируется: точная статистика живёт отдельно.
- Опциональная зависимость не ломает стандартную сборку `slrusted`.
- `data/`, ключи Центрального сервера, ETL, JSON-отчёты и бинарные артефакты
  в коммит не попадают.

## Что не сделано

- Нет замеров реального сервера под нагрузкой и нет данных о приросте производительности.
- Нет автоматического сравнения двух сборок (обычная и profiling) в CI.
- Нет встроенных таймингов в gameplay-коде, физике и SLForge — только карта выше.
- Нет managed-диагностики в этом окружении (инструменты отсутствуют).
- Нет RSS/IO/сэмплирования стека внутри `sl-profiling`; для этого предполагается ETW/WPR.

## Коммиты

- `c1bd3e1` — `Add exact opt-in profiling crate and server integration`.
- `HEAD` — `Document exact profiling tooling and reproduction` (этот коммит;
  точный хеш можно получить через `git log -1 --oneline`).

База ветки: `7956bc3`. Пуш, merge, rebase и force push не выполнялись.
