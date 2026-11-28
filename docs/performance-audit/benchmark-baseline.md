# SLRusted: базовый профиль производительности (только задокументированные наблюдения)

**В этом аудите не выполнено ни одного нового измерения.** Репозиторий читался в режиме
`read-only`: не запускались сборки, тесты, серверы, боты, бенчмарки, профилировщики и не
завершались процессы. База ниже состоит **исключительно из уже задокументированных наблюдений**;
все они помечены `MEASURED (documented)` и снабжены ограничениями. Никакие новые числа,
экстраполяции и «ожидаемые» результаты в документ не внесены.

Метки:

- `MEASURED (documented)` — число уже зафиксировано в документах репозитория или в отчёте
  владельца/интеграционного агента; в рамках этого аудита **не воспроизводилось**.
- `NOT_MEASURED` — данных нет, измерение относится к будущей фазе.
- `SOURCE_ANALYSIS` — факт прочитан из кода/конфигурации, не измерение.

## 1. Задокументированные наблюдения

Важно: percentiles серверных гистограмм и bot-отчёта — **верхние границы корзин** (`bucket
upper bounds`), а не точные квантили. Гистограммы хранят 64 log-spaced buckets
(`docs/observability.md:59-61`), bot вычисляет разность накопительных счётчиков между двумя
снимками (`tools/sl-bot/src/metrics.rs:60-97`) и хранит кольцо не более 4096 снимков
(`docs/sl-bot-scenarios.md:151-156`). Поэтому числа ниже **не являются сопоставимыми значениями
latency** с какими-либо внешними замерами и не могут использоваться как «p95 сервера» или как
доказательство преимущества/отставания от Unity-сервера.

В таблице использована русская десятичная запятая: `2,048 мс` = `2.048 ms` в английских
документах. Это **не 2048 мс**.

| Наблюдение | Метка | Задокументированное значение | Источник и ограничения |
|---|---|---|---|
| Утверждение интеграционного агента о прогоне тестов | `MEASURED (documented)` | `1399 tests passed` | Сообщено владельцем/интеграционным агентом, **не воспроизведено здесь** и не найдено как результат в файлах репозитория. В других снимках документации указаны иные числа (`STATUS.md`: 1071 passed; `docs/full-integration-report.md`: 1,238 passed) — это разные снимки, а не подтверждение 1399. Не переносить на текущий HEAD без повторного прогона. |
| Короткий stress-прогон 27.11.2026 | `MEASURED (documented)` | `10/10` ботов, `5` reconnect, `3` restart; `1959` измерений `game_tick`; верхние границы корзин p50/p95/p99: `2,048 / 4,096 / 8,192 мс` | `STATUS.md:36-38`; данные `sl-bot` в offline-режиме. Короткий локальный прогон, не проверка Unity-клиентов и не проверка утечек; без ошибок poll/decode. Границы корзин, а не латентность. |
| Пятиминутный прогон 27.11.2026 | `MEASURED (documented)` | `5` ботов, `35` reconnect, `20` restart, `11 756` тиков; верхние границы корзин p50/p95/p99: `2,048 / 8,192 / 46,336 мс`; RSS примерно `171 → 210 MiB`; player gauge восстановился за `241 мс` | `STATUS.md:39-41`, `docs/sl-bot-scenarios.md:158-163`. Без ошибок poll/decode; один прогон недостаточен для вывода об утечке и не объясняет причину пиков при частых рестартах. `241 мс` — время восстановления gauge, не latency тика. |
| Сценарии `sl-bot` | `MEASURED (documented)` | `join-and-role`, `multi-client-join`, `late-join-reconnect`, `repeated-restart`, `door-damage-restart`, `pickup-drop` прошли локально 27.11.2026; `target-rpc-recipient` прошёл с двумя ботами отдельно | `docs/sl-bot-scenarios.md:121-124`. Протокольные проверки на приватной offline-экстракции; не подтверждают поведение Unity-клиента и не измеряют производительность. |

Дополнительно в репозитории есть задокументированные микро- и симуляционные прогоны; они
перечислены здесь только как источники команд в разделе 3 и **не складываются** с таблицей выше:

- `MEASURED (documented)` `docs/physics-benchmark.md`: `physics_bench` на Windows, Core
  i5-11400F, Rust 1.99.1, seed 12345, Rapier на одном потоке; microbenchmark без игроков,
  authentication, voice и живого транспорта, JSON decoding исключён, субмиллисекундные
  интервалы могут округляться в ноль (`docs/physics-benchmark.md:19-43`).
- `MEASURED (documented)` `docs/performance-report.md`: `session_bench` / `replication_bench`
  на синтетических игроках, без UDP, authentication и voice, с шумом от параллельных сборок;
  документ прямо рекомендует чистый повтор перед цитированием точных процентов
  (`docs/performance-report.md:3-17`, `83-95`).
- `MEASURED (documented)` `docs/physics-benchmark.md`: контролируемое сравнение с PhysX через
  oracle — только отдельная фикстура падения/покоя/пробуждения, а не сравнение пропускной
  способности Facility (`docs/physics-benchmark.md:108-126`).
- `MEASURED (documented)` `docs/full-integration-report.md`: другой снимок интеграции с иными
  счётчиками и коротким stress-прогоном; как отдельный snapshot не объединяется с базой выше.

## 2. Окружение для будущих прогонов — пустые поля

Заполняется только при фактическом прогоне в поздней фазе. Сейчас все поля намеренно пустые.

| Поле | Значение |
|---|---|
| CPU model | |
| Physical cores | |
| Logical cores | |
| RAM (объём, тип, частота) | |
| OS (version/build) | |
| CPU affinity | |
| Power plan | |
| Rust version / toolchain | |
| .NET / hostfxr version (для SLForge) | |
| HEAD (commit) | |
| Рабочее дерево (clean/dirty) | |
| Конфигурация (`slrusted.toml`, `--seed`, `--tickrate`, `--slots`, режим idle/online) | |
| Источник и версия извлечённых `data/` | |
| Команда/профиль прогона | |

Исходный срез статического аудита читался с HEAD `7b7b7ac75acab46cc18ecc2f01748e95fd204ebd`.
Окончательный HEAD после завершения интеграции: `5681b75e9f65bc92a278a72acc3c91cbc0de633b`;
между ними изменились только документальные файлы, Rust-код идентичен. Перед каждым прогоном
поле `HEAD` в таблице выше нужно заполнить заново и сохранить вместе с отчётом.

## 3. Точные команды воспроизведения из репозитория

Ниже — **только цитаты из документации/кода репозитория**. Это команды, которые следует
выполнить в поздней фазе; в этом аудите они **не запускались**. Пути `DIR`, `PATH`, `N` и адреса
оставлены в том виде, в каком приведены в документах.

### Подготовка и сборка

Из `README.md:91-109` (предварительное извлечение данных из собственной установки игры):

```sh
SL="D:/SteamLibrary/steamapps/common/SCP Secret Laboratory Dedicated Server"

# network schema
dotnet run -c Release --project tools/schema-extract -- "$SL/SCPSL_Data/Managed" data/schema/schema.json

# world data
python -I -m venv tools/asset-extract/.venv
tools/asset-extract/.venv/Scripts/python -I -m pip install UnityPy TypeTreeGeneratorAPI
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world
# Animated locker panels, seasonal objects and the OH-58D use separate extraction targets.
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world lockers
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world seasonal
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world chopper
# Re-run the collider extraction too: it marks the animated OH-58D capsules.
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world colliders
```

Сборка (`docs/testing-lab.md:38`, `STATUS.md`):

```sh
cargo build --release -p slrusted
```

Запуск сервера (`README.md:132-134`):

```sh
cargo run --release -p slrusted -- [--config slrusted.toml] [--bind IP] [--port N] [--data DIR] [--seed N] [--slots N] [--tickrate N] [--title TEXT] [--offline]
```

Проверки рабочего дерева (`STATUS.md`, `AGENTS.md`):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
```

### Физический бенчмарк и сравнение с PhysX

`docs/physics-benchmark.md:26-29`:

```sh
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- legacy
cargo run --release -p sl-game --features physics-profiler --example physics_bench -- hybrid
```

`docs/physics-benchmark.md:117-119`:

```sh
cargo test -p sl-physics compares_drop_rest_and_wake_with_the_official_server
```

### Симуляционные бенчмарки

`docs/performance-report.md:21-28`:

```sh
cargo run --release -p sl-game --example session_bench -- --players 20 --ticks 1200
cargo run --release -p sl-game --example session_bench -- --players 40 --pickups 500 --physics
cargo run --release -p sl-game --example session_bench -- --scenario doors --players 20 --physics
cargo run --release -p sl-game --example session_bench -- --scenario elevator --players 10 --physics
cargo run --release -p sl-game --example session_bench -- --scenario restart --players 10 --ticks 600
cargo run --release -p sl-net --example replication_bench
```

### `sl-bot`: режимы и профили

`docs/sl-bot-scenarios.md:10-15`:

```sh
sl-bot run    --data DIR [--binary PATH] [--report DIR] SCENARIO.toml...
sl-bot join   --data DIR [--seed N] [--nick NAME] [--seconds N] [--server ADDR]
sl-bot load   --data DIR [--clients N] [--seconds N] [--seed N] [--churn] [--restart] [--metrics] [--report DIR]
sl-bot load   --data DIR --profile smoke|stress [--report DIR]
```

Профили: `smoke` — 2 бота / 6 с, `stress` — 10 ботов / 45 с с reconnect и restart; оба
включают metrics (`docs/sl-bot-scenarios.md:22-26`; совпадает с разбором аргументов в
`tools/sl-bot/src/main.rs:105-123`).

Готовые примеры из `docs/testing-lab.md:44-63`:

```sh
# One scenario against a fresh private server:
cargo run -p sl-bot -- run --data data --report target/sl-bot-reports \
  tools/sl-bot/scenarios/join-and-role.toml

# All regression scenarios:
cargo run -p sl-bot -- run --data data --report target/sl-bot-reports \
  tools/sl-bot/scenarios/*.toml

# Bounded load (local only):
cargo run -p sl-bot -- load --data data --clients 10 --seconds 25 --churn --restart

# Replay a synthetic fixture:
cargo run -p protocol-replay -- replay --data data tools/protocol-replay/fixtures/join-handshake.json

# Fuzz the decoders:
cargo test -p sl-fuzz

# Whole workspace:
cargo test --workspace --no-fail-fast
```

Тест с приватными данными (`docs/sl-bot-scenarios.md:130-135`):

```powershell
cargo build --release -p slrusted
$env:SLRUSTED_TEST_DATA = "D:/path/to/private/data"
cargo test -p sl-bot --lib waiting_for_one_bot_keeps_other_clients_alive_with_local_data
Remove-Item Env:SLRUSTED_TEST_DATA
```

### Метрики сервера

Включение в `slrusted.toml` (`docs/observability.md:9-16`):

```toml
[metrics]
enabled = true            # collect histograms and counters
report_interval = 30      # log a one-line summary every 30 s (0 disables)
prometheus_bind = "127.0.0.1:9100"   # optional HTTP endpoint (loopback only)
```

Локальные диагностические команды (`docs/observability.md:40-43`): `metrics` и
`metrics prometheus`. Переменные трассировок — `docs/observability.md:26-39`.

## 4. Матрица сценариев для будущих прогонов

Все строки — `NOT_MEASURED`: в этом аудите измерения не проводились. Пороги приёмки и целевые
значения намеренно не выдумываются и должны быть зафиксированы до прогона.

| Сценарий | Что фиксируем (English identifiers) | Блокеры / ограничения |
|---|---|---|
| Пустой сервер | `frame`, `game_tick`, `net_poll`, `net_send`, RSS, сон цикла в idle | `NOT_MEASURED`; нужен отдельный idle/non-idle прогон; profiling в этом аудите запрещён |
| 1 игрок | `players`, `active_connections`, `frame`, `game_tick`, `net_send` | `NOT_MEASURED`; бот не является реальным игроком |
| 10 игроков | то же + `net_objects`, `send_queue_datagrams`, `messages_*` | `NOT_MEASURED`; bot load — offline-режим, не production authentication |
| 20 игроков | то же + стоимость `entity_states` | `NOT_MEASURED`; нет генератора реальных клиентов |
| 50 игроков | то же + RSS/heap до и после | `NOT_MEASURED`; нет генератора реальных клиентов |
| 100 игроков | то же + проверка счётчиков Discard/Loss | `NOT_MEASURED`; нет генератора реальных клиентов; границы reliable queue не подтверждены |
| 200 игроков | то же + время сборки/рестарта сцены | `NOT_MEASURED`; нет генератора реальных клиентов; требуется отдельный soak |
| Движение (FPC, motor) | `game_tick`, `SLRUSTED_MOTOR_TRACE`, число position override | `NOT_MEASURED`; бот шлёт сообщения, но не эмулирует рендер/предсказание клиента |
| Перестрелка (firearms, hitreg) | `game_tick`, `SLRUSTED_SHOT_TRACE`, RPC/эффекты попаданий | `NOT_MEASURED`; нет реального клиента и записанных hitbox-поз для всех поз |
| Респавн / раунд | `round_build`, `round_restarts_total`, длительность синхронной сборки сцены | `NOT_MEASURED`; `build_round` идёт на потоке цикла (`report 01`), профиль не снимался |
| Предметы (pickup/drop/search) | `physics_bodies`, `pending_requests`, `net_objects` | `NOT_MEASURED`; бот не проверяет клиентскую анимацию/визуализацию |
| Динамические коллайдеры (Rapier, panel/locker) | `physics_bodies`, `SLRUSTED_PHYSICS_TRACE`, `SLRUSTED_DOOR_TRACE` | `NOT_MEASURED`; спрос/сон/CCD под нагрузкой не измерялись |
| Двери / лифты | `SLRUSTED_DOOR_TRACE`, `SLRUSTED_ELEVATOR_TRACE`, число смен состояния | `NOT_MEASURED`; нет второго реального игрока и late join с клиентом |
| Физические запросы (BVH, sphere cast) | `physics_bench` legacy/hybrid, mean/p95/p99 в µs | `NOT_MEASURED` для живого сервера; microbenchmark исключает игроков и транспорт |
| SCP-018 | `SLRUSTED_PHYSICS_TRACE`, частота bounce, `game_tick` | `NOT_MEASURED`; серверная физика есть, но точная траектория и клиентский модуль требуют приёмки |
| Голос (Opus fan-out) | `messages_sent_total`, `send_queue_bytes`, время `on_voice` | `NOT_MEASURED`; реальный голосовой трафик не генерировался; экстраполяция по слушателям запрещена |
| Репликация | `World::entity_states`, `replication_bench`, `net_send` | `NOT_MEASURED` в live-прогоне; симуляционный бенчмарк не заменяет UDP |
| SLForge off / on | число CLR-потоков, стоимость event dispatch, RSS | `NOT_MEASURED`; число CLR-потоков и цена вызовов не определены (`report 01`, `report 08`) |
| Тестовые плагины (Rust `EventBus`, C# SDK) | время dispatch, alloc'и, задержка `BeforeDamage` | `NOT_MEASURED`; данные есть только для фикстуры 1M итераций, не для production-пути |

Общие блокеры для всей матрицы:

1. **Нет генератора реальной нагрузки реальными клиентами.** `sl-bot` — protocol-level client
   без рендера, клиентской физики и анимаций (`docs/sl-bot-scenarios.md:1-6`).
2. **Боты не являются игроками.** Их offline-режим и offline RA password не проходят
   Central Server (`docs/sl-bot-scenarios.md:41-47`); production-аутентификация под нагрузкой
   не проверялась.
3. **Профилировочный прогон в этом аудите не разрешён.** Любые `[ESTIMATED]` из отчётов 01/08
   остаются оценками по коду и не переносятся в baseline как измерения.

## 5. Правила сравнимости с оригинальным Unity-сервером

1. Сравнение допустимо только при одинаковом workload: тот же seed, tickrate/send rate,
   число players, сценарии, конфигурация, версия игры 14.2.9 и сопоставимые точки замера.
2. Нельзя сравнивать верхние границы корзин SLRusted с квантилями другой системы как
   «одинаковую метрику»: нужны либо идентичные гистограммы с теми же границами, либо сырые
   распределения/источки с пересчётом по одному алгоритму.
3. `sl-bot` получает percentiles как разность накопительных bucket count между снимками
   (`tools/sl-bot/src/metrics.rs:60-97`) и кольцо с ограничением в 4096 снимков; результат одного
   короткого прогона не описывает установившийся режим.
4. Микробенчмарки (`physics_bench`, `session_bench`, `replication_bench`) и oracle-фикстура с
   PhysX не являются измерениями живого сервера и не дают права говорить о скорости всего
   сервера относительно Unity.
5. Показатель RSS — измерение процесса ОС, а не использование allocator'а
   (`docs/observability.md:73-79`); рост `171 → 210 MiB` из одного пятиминутного прогона не
   доказывает утечку.
6. **Не заявлять о превосходстве (или отставании) SLRusted без сопоставимых измерений.**
   Пока нет прогона с теми же условиями на официальном 14.2.9 dedicated server и с совместимой
   инструментацией, любые такие выводы остаются бездоказательными; это особенно важно для
   клиентского опыта, который проверяет владелец, а не этот аудит.

## 6. Сырые данные

- Плановое место для компактных обезличенных сырых данных этого аудита:
  `docs/performance-audit/raw/`.
- Крупные JSON-отчёты `sl-bot`, логи и снимки метрик по существующей рекомендации хранятся под
  `target/` (`docs/sl-bot-scenarios.md:165-168`) и **не коммитятся**, если они большие; в Git
  попадают только компактные обработанные сводки без персональных данных, ключей и данных,
  производных от игры.
- Файлы, производные от игры (`data/`, дампы oracle, декомпиляция) и любые credentials в
  `docs/performance-audit/raw/` не попадают ни при каких условиях.
- Каждый будущий raw-файл должен сопровождаться заполненной таблицей окружения из раздела 2
  и точной командой воспроизведения из раздела 3.
