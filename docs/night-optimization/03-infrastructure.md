# Ночь оптимизации 03 — Infrastructure Zero Waste

Дата: 2026-11-29. Ветка: `opt/night-03-infrastructure`. База: `7956bc3`
(интеграционная база `5681b75e9f65bc92a278a72acc3c91cbc0de633b`). Изменения закоммичены
локально, не запушены, слияний не делалось.

## Цель и границы

Убрать избыточную работу инфраструктуры на горячем пути сервера, не меняя игровую логику,
сетевой протокол, порядок игрового цикла, частоту физики и семантику диагностики.

Не трогались: репликация, игровые коллекции, сортировка моторов (она задаёт детерминированный
порядок симуляции и отправки), запись SyncVar в `movement.rs`, форматы консоли/TCP/query,
время опроса сети и частота физики. `unsafe` не добавлялся.

## Что изменено

### 1. Опрос файлов конфигурации: 10 Гц вместо каждого тика

Раньше каждый тик сервера делал `stat` по трём файлам конфигурации, получал `modified()`,
собирал `Vec<(PathBuf, Option<SystemTime>)>` и отдельно клонировал три `PathBuf` в
`watch_files`. Теперь:

- `sl_config::reload::Sources::paths()` строит список путей один раз при старте;
- `sl_config::reload::mtimes(&[PathBuf])` переиспользует этот список и возвращает только
  mtime без концевых пар с путями;
- `sl_config::reload::PollGate` пропускает первый опрос сразу и дальше не чаще раза в
  100 мс (`CONFIG_POLL_INTERVAL`). Длинная пауза не вызывает пачку «догоняющих» опросов;
- для проверки changed/debounce и вызова `note()` используется одно `Instant::now()` на тик
  вместо двух.

Семантика перезагрузки сохранена:

- `Watcher::note()` по-прежнему вызывается при изменении mtime и при `/config reload`;
- `DEBOUNCE = 400 ms` и двухэтапная проверка стабильности размера не изменены;
- `pending_reload` по-прежнему применяется каждый тик;
- невалидная конфигурация по-прежнему не применяется;
- CLI-оверрайды и `-port`/`-appdatapath` по-прежнему выигрывают у файлов.

Задержка обнаружения изменения файла выросла не более чем на 100 мс; на общую задержку
перезагрузки она влияет меньше, чем существующий дебаунс 400 мс + проверка стабильности.

### 2. Диагностика движения: дорогая часть только при включённом trace

В `session::movement::update_motor` без `SLRUSTED_MOTOR_TRACE=1` вычислялись
`client_world = Waypoints::world(...)`, `delta`, `received_waypoint`, `accepted_waypoint`
и `grounded`, хотя читались они только внутри веток `if trace`. `Waypoints::world` — линейный
поиск по movable/toy/list, то есть это реальная работа на каждого игрока каждый тик.

Добавлен `MotorTraceCapture::capture`, который резолвит world-позицию и delta только когда
trace включён. Проверка флага `motor_trace()` теперь делается один раз за тик в
`update_movement` и передаётся в `update_motor`, вместо чтения `OnceLock` для каждого игрока.
При включённом trace выводимые значения и формат строк не изменились. Сортировка
`conns.sort_unstable()` и gameplay-путь через `Waypoints::world(&r)` в ветке `moved`
не тронуты.

### 3. Воспроизводимый микробенчмарк опроса

Добавлен `crates/sl-config/examples/config_poll_bench.rs`. Он в одном процессе прогоняет два
пути через общий `sl_config::reload::mtimes`:

- «every tick» — stat всех файлов на каждом синтетическом тике (старое поведение);
- «100 ms gate» — тот же вызов через `PollGate` с теми же синтетическими метками времени.

Это позволяет воспроизвести сравнение до/после без игровых ассетов и без реального клиента.

## Тесты

Добавлены unit-тесты:

- `sl-config::reload::poll_gate_checks_immediately_then_at_most_once_per_interval` — первый
  опрос происходит сразу, затем не чаще интервала, после длинной паузы нет catch-up-шторма;
- `sl-config::reload::sources_paths_keep_reload_order_and_skip_absent_files` — порядок путей
  совпадает с порядком чтения конфигурации;
- `session::movement::tests::trace_capture_avoids_waypoint_lookup_unless_tracing` — счётчик
  вызовов резолвера остаётся нулевым при выключенном trace и даёт точные
  `client_world`, `received_waypoint` и `delta` при включённом.

Выполнено через `run-locked.ps1`:

- `cargo fmt --all` — без изменений после форматирования;
- `cargo test -p sl-config -p sl-game --lib` — 34 + 460 тестов, все зелёные;
- `cargo check -p slrusted --all-targets` — без ошибок;
- `cargo test -p slrusted --test server_ops config_hot_reload_during_an_active_round` — зелёный,
  но фактически пропущен: в этом worktree нет `data/`;
- `cargo test --workspace` — все тесты зелёные; data-зависимые тесты, включая три теста
  горячей перезагрузки, корректно пропустились из-за отсутствия `data/`;
- `cargo clippy --workspace --all-targets` — без предупреждений.

## Измерения

Команда (release, синтетические метки времени, 3 файла, 20 000 тиков):

```powershell
& D:\SLRusted-night\run-locked.ps1 cargo run --release -p sl-config --example config_poll_bench -- 20000
& D:\SLRusted-night\run-locked.ps1 D:\SLRusted-night\target\release\examples\config_poll_bench.exe 20000
```

Четыре прогона: «every tick» против «100 ms gate»:

| Прогон | every tick | gate 100 ms | Отношение |
|---:|---:|---:|---:|
| 1 | 1416,687 мс / 20 000 stat-пачек | 14,697 мс / 200 пачек | 96,39× |
| 2 | 1525,340 мс | 15,379 мс | 99,19× |
| 3 | 1466,458 мс | 14,096 мс | 104,03× |
| 4 | 1434,203 мс | 13,773 мс | 104,13× |

Статус: `MEASURED (synthetic in-process microbenchmark)`, **не** `MEASURED` для живого сервера.
Параллельные агенты могли влиять на машину, поэтому абсолютные числа и отношение
не выдаются за надёжную оценку выигрыша в end-to-end. Надёжно только то, что старый путь
выполняет 20 000 пачек `stat`, а новый — 200 при том же числе тиков.

End-to-end бенчмарки из `docs/performance-audit/benchmark-baseline.md` §3.1 подготовлены, но
**не запущены**: в worktree отсутствует `data/`, реального клиента и SLForge-нагрузки нет.
Команды для owner-а:

```powershell
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-net --example replication_bench
& D:\SLRusted-night\run-locked.ps1 D:\SLRusted-night\target\release\examples\replication_bench.exe
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --example session_bench
& D:\SLRusted-night\run-locked.ps1 D:\SLRusted-night\target\release\examples\session_bench.exe --players 10 --ticks 600
& D:\SLRusted-night\run-locked.ps1 sl-bot load --profile smoke --data DIR
& D:\SLRusted-night\run-locked.ps1 sl-bot load --profile stress --data DIR
```

Ожидаемый эффект от правки движения в этих бенчмарках может быть ниже порога шума:
`SLRUSTED_MOTOR_TRACE` по умолчанию выключен, а синтетическая сессия не делает реальных
`Waypoints::world` для диагностики. Выигрыш конфиг-опроса в них тоже не измеряется,
поскольку цикл бенчмарка не содержит file watcher-а.

## Не сделано и почему

- **Гашение RSS-гауга** в `refresh_gauges` (системный вызов каждый тик при включённой
  метрике). Запрос отчёта `metrics` читает то же значение; без отдельного принудительного
  обновления отчёт получал бы устаревшее значение до 1 с. Требует решения о семантике
  метрик, поэтому оставлено как proposal.
- **Early return в `send_feed_line`** до `serialize_response`, когда слушателей нет.
  Побочных эффектов у сериализации нет, но поведение сложно покрыть регрессионным тестом,
  который действительно отличался бы до/после; риск незамеченной регрессии не оправдан.
- **Форматирование консоли/TCP/query и кэш ширин колонок логов.** Выигрыш маленький, а
  таймстампы, пробелы, UTF-16 split и байты протокола легко сломать без байтовых тестов.
- **Дублирующие чтения при старте/рестарте** (`items.json`, `colliders.json`) — не
  steady-state hot path, в эту ночь не входили.
- **Оптимизация network replication и игровых коллекций** — зона других агентов.

## Окружение

- Windows, PowerShell + Git Bash, общий target `D:\SLRusted-night\target`, все cargo/dotnet
  команды через `run-locked.ps1`, `CARGO_BUILD_JOBS=4`.
- Свободно на диске D: около 498 ГБ после прогонов; `cargo clean` не выполнялся.
- Игровой клиент не запускался; сетевые тесты используют loopback/временные конфиги.
- Никаких файлов из `data/`, ключей Central Server или декомпилированного кода в изменениях нет.
