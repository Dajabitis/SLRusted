# Практические измерения 2026-11-29 (MEASURED)

Статус: `MEASURED`. Все числа ниже скопированы из файлов в `docs/performance-audit/raw/` и из
`target/sl-bot-reports/load-2.json` / `load-10.json`. Производные значения (разницы счётчиков,
MiB) помечены как вычисленные из этих файлов. Никаких игровых данных, ключей и приватных дампов
здесь нет; `target/sl-bot-reports/` остаётся локальным артефактом и в коммит не идёт.

## 1. Окружение и ревизия

- Репозиторий: `D:\SLRusted-new-main`, ветка `research/performance-multicore-audit`, рабочее
  дерево `clean` на момент записи окружения.
- HEAD: **`ed2a287`** (полный хеш `ed2a287ee47a66b58080583348c477b4a6ada71e`, после коммитов
  аудита); базовый HEAD аудита — `5681b75e9f65bc92a278a72acc3c91cbc0de633b`.
- Полное описание окружения — `docs/performance-audit/raw/env-2026-11-29.md`: CPU
  `11th Gen Intel(R) Core(TM) i5-11400F @ 2.60GHz`, 6 физических / 12 логических ядер,
  `PROCESSOR_IDENTIFIER = Intel64 Family 6 Model 167 Stepping 1, GenuineIntel`, 34222522368 байт
  RAM (31,875 GiB), Windows 11 Pro 10.0.26200 (build 26200), affinity `0x0FFF`, активная схема
  питания High performance (`8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c`), Rust `1.99.1`, .NET SDK
  `10.0.200`, `data/schema/schema.json` и `data/world/items.json` присутствуют.
- В `env-2026-11-29.md` отмечено, что `target/release/slrusted.exe` уже был собран, а
  `target/release/sl-bot.exe` на момент записи отсутствовал; запуск `sl-bot` подтверждён
  файлами `slbot-*.txt`. Игровой клиент не запускался.

## 2. Протокол и точные команды

Протокол: для каждого примера (`replication_bench`, три сценария `session_bench`, оба режима
`physics_bench`) выполнен **1 warmup-прогон + 3 измеренных прогона**. Warmup-файлы
(`*-warmup.txt`) сохранены, но в таблицы ниже не включены. Профили `sl-bot` (`smoke`, `stress`)
запущены **один раз каждый**. Все команды выполнялись из корня репозитория; stdout/stderr
направлялись в соответствующие файлы `raw/*.txt`.

```sh
# Сборка (из корня репозитория)
cargo build --release -p sl-net --example replication_bench
cargo build --release -p sl-game --example session_bench --example admin_toys_bench
cargo build --release -p sl-game --features physics-profiler --example physics_bench
cargo build --release -p slrusted -p sl-bot

# Собранные примеры: по 4 запуска каждой команды (1 warmup + 3 measured)
target/release/examples/replication_bench.exe
target/release/examples/session_bench.exe --players 10 --ticks 600
target/release/examples/session_bench.exe --scenario doors --players 20 --physics
target/release/examples/session_bench.exe --players 40 --pickups 500 --physics
target/release/examples/physics_bench.exe hybrid
target/release/examples/physics_bench.exe legacy

# sl-bot: по одному запуску на профиль; сервер поднимается самим sl-bot в offline-режиме
target/release/sl-bot.exe load --data data --profile smoke --report target/sl-bot-reports
target/release/sl-bot.exe load --data data --profile stress --report target/sl-bot-reports
```

`admin_toys_bench` был собран, но не запускался. Сборка `physics_bench` пересобрала
`sl-physics`/`sl-game` с feature `physics-profiler`; затем сервер и `sl-bot` были собраны без
этой feature. Строки `NativeCommandError` в `slbot-smoke.txt` / `slbot-stress.txt` — это
отображение stderr в PowerShell, а не отказ прогона: в обоих файлах зафиксировано `exit_code=0`.

## 3. Границы применимости измерений

- **Все p50/p95/p99 из `sl-metrics` — верхние границы бакетов гистограммы, а не точные
  латентности** (`crates/sl-metrics/src/lib.rs:86-106`, комментарий к `HistogramSnapshot`).
  Значение дополнительно ограничено наблюдаемым максимумом. Это относится к `frame`,
  `game_tick`, `net_send` в `session_bench` и ко всем `*_upper_ms` в отчётах `sl-bot`.
- `physics_bench` считает p95/p99 своим собственным percentile по отсортированным сэмплам
  (`crates/sl-game/examples/physics_bench.rs:47-56`), а не через `sl-metrics`; его mean — среднее
  по сэмплам. `max` в `session_bench` — наблюдаемый максимум.
- Примеры выполняются **in-process**: в их выводе прямо сказано `SIMULATED sessions (no Unity
  clients, no UDP transport, no authentication)`. Они не включают UDP, аутентификацию, SLForge
  и реальных клиентов; это не замена нагрузке на настоящий сервер.
- `physics_bench` — **отдельная сборка с `--features physics-profiler`**; серверный бинарник эти
  замеры не использует. В `legacy` все сценарии с телами сообщают `max active 0, final active 0`,
  поэтому его `physics: ~0.02 us` не является честным сравнением с активной динамикой `hybrid`.
- Боты `sl-bot` — протокольные клиенты без Unity-рендера, клиентской физики и анимаций. Это не
  реальные игроки; их гистограммы получены на сервере с bot-клиентами, а не с игровыми
  клиентами.
- Реальные игровые клиенты, ETW/WPR-дампы и managed GC/alloc-метрики в этом прогоне не
  использовались; `data/` остаётся локальной.

## 4. `replication_bench`

Каждая ячейка — `us/tick (all observers)` из соответствующего файла. 2000 тиков на конфигурацию
(`crates/sl-net/examples/replication_bench.rs:47`).

| Конфигурация | run 1 | run 2 | run 3 |
|---|---:|---:|---:|
| objects=450 observers=1 clean | 1.2 | 1.2 | 1.3 |
| objects=450 observers=1 10% dirty | 1.4 | 1.4 | 1.5 |
| objects=450 observers=20 clean | 11.2 | 11.3 | 11.5 |
| objects=450 observers=20 10% dirty | 11.2 | 11.5 | 12.0 |
| objects=450 observers=40 clean | 23.2 | 22.0 | 25.0 |
| objects=450 observers=40 10% dirty | 21.8 | 22.5 | 21.6 |
| objects=950 observers=40 clean | 47.2 | 47.8 | 49.9 |
| objects=950 observers=40 10% dirty | 54.7 | 49.2 | 48.2 |

| Прогон | `wall_clock_ms` |
|---|---:|
| run 1 | 415.103 |
| run 2 | 387.164 |
| run 3 | 407.046 |

(Warmup: 387.644 ms; исключён.)

## 5. `session_bench`

Все времена в колонках `mean / p50 / p95 / p99 / max` указаны в **µs**; `n` равно числу тиков
из заголовка. p50/p95/p99 — верхние границы бакетов `sl-metrics` (см. §3). `bytes/tick` —
значение, напечатанное бенчмарком (в KiB/tick); абсолютный `batched bytes total` приведён отдельно.

### 5.1. 10 players / 600 ticks / physics=false

Исходники: `session-10p-600t-run-{1,2,3}.txt`. Round: 448 net objects, 219 doors, 10 players.

| Прогон | round build, ms | frame: mean / p50 / p95 / p99 / max | game_tick: mean / p50 / p95 / p99 / max | net_send: mean / p50 / p95 / p99 / max | bytes total; KiB/tick | wall_clock_ms |
|---|---:|---|---|---|---|---:|
| run 1 | 31.4 | 89.1 / 90.5 / 128.0 / 128.0 / 237.7 | 87.2 / 90.5 / 128.0 / 128.0 / 235.6 | 51.6 / 64.0 / 64.0 / 128.0 / 138.6 | 851450; 1.4 | 169.651 |
| run 2 | 32.6 | 88.0 / 90.5 / 128.0 / 128.0 / 199.0 | 86.1 / 90.5 / 128.0 / 128.0 / 197.1 | 52.0 / 64.0 / 64.0 / 128.0 / 135.5 | 851450; 1.4 | 172.457 |
| run 3 | 36.8 | 92.0 / 90.5 / 128.0 / 181.0 / 335.6 | 90.1 / 90.5 / 128.0 / 181.0 / 333.4 | 53.1 / 64.0 / 90.5 / 128.0 / 175.7 | 851450; 1.4 | 180.364 |

Final: 448 net objects, 0 pickups tracked. Warmup исключён (build 32.0 ms, 181.144 ms wall).

### 5.2. Doors: 20 players / physics=true

Исходники: `session-doors-20p-run-{1,2,3}.txt`. Round: 458 net objects, 219 doors, 20 players,
`ticks=1200`, `pickups=0`; физика: 7752 colliders, 0 rigid bodies (0 active).

| Прогон | round build, ms | frame: mean / p50 / p95 / p99 / max | game_tick: mean / p50 / p95 / p99 / max | net_send: mean / p50 / p95 / p99 / max | bytes total; KiB/tick | wall_clock_ms |
|---|---:|---|---|---|---|---:|
| run 1 | 484.3 | 479.0 / 512.0 / 1024.0 / 1448.0 / 2006.2 | 478.5 / 512.0 / 1024.0 / 1448.0 / 2005.5 | 108.6 / 128.0 / 256.0 / 362.0 / 724.6 | 1661240; 1.4 | 1260.33 |
| run 2 | 472.7 | 448.6 / 512.0 / 724.0 / 998.7 / 998.7 | 448.3 / 512.0 / 724.0 / 996.8 / 996.8 | 96.7 / 90.5 / 181.0 / 256.0 / 467.9 | 1661240; 1.4 | 1198.097 |
| run 3 | 472.4 | 480.9 / 512.0 / 1024.0 / 1024.0 / 2269.9 | 480.5 / 512.0 / 1024.0 / 1024.0 / 2269.2 | 99.7 / 90.5 / 181.0 / 256.0 / 565.0 | 1661240; 1.4 | 1238.332 |

Warmup исключён (build 471.8 ms, 1174.229 ms wall).

### 5.3. 40 players / 500 pickups / physics=true

Исходники: `session-40p-500pk-run-{1,2,3}.txt`. Round: 978 net objects, 219 doors, 40 players,
`ticks=1200`; финал: 965 net objects, 487 pickups tracked; физика: 7752 colliders, 487 rigid
bodies (4 active).

| Прогон | round build, ms | frame: mean / p50 / p95 / p99 / max | game_tick: mean / p50 / p95 / p99 / max | net_send: mean / p50 / p95 / p99 / max | bytes total; KiB/tick | wall_clock_ms |
|---|---:|---|---|---|---|---:|
| run 1 | 513.1 | 1740.0 / 2048.0 / 4096.0 / 8192.0 / 12126.1 | 1731.9 / 2048.0 / 4096.0 / 8192.0 / 12117.9 | 482.7 / 512.0 / 1024.0 / 1448.0 / 3707.1 | 30588107; 24.9 | 3252.376 |
| run 2 | 511.2 | 1763.6 / 2048.0 / 4096.0 / 8192.0 / 12213.5 | 1755.4 / 2048.0 / 4096.0 / 8192.0 / 12204.9 | 482.0 / 512.0 / 1024.0 / 1448.0 / 3143.9 | 30578279; 24.9 | 3276.415 |
| run 3 | 498.0 | 1843.2 / 2048.0 / 4096.0 / 8192.0 / 11714.4 | 1832.6 / 2048.0 / 4096.0 / 8192.0 / 11706.8 | 485.0 / 512.0 / 1024.0 / 1448.0 / 3213.5 | 30556712; 24.9 | 3362.869 |

Warmup исключён (build 520.9 ms, 3456.95 ms wall, 30599027 bytes).

## 6. `physics_bench` (отдельная сборка с `physics-profiler`)

Исходники: `physics-hybrid-run-{1,2,3}.txt` и `physics-legacy-run-{1,2,3}.txt`. В hybrid:
`door animation: off (0 panel groups)`, Rapier import — 7314 map colliders, 514 shared mesh
variants, 53 prototypes. build CPU и resident/peak — вывод `report_process` бенчмарка.

### 6.1. Постройка Facility и общий wall-clock

| Режим / прогон | colliders | triangles | Facility, ms | build CPU, s | resident delta | peak RSS | wall_clock_ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| hybrid run 1 | 7974 | 452074 | 324.1 | 0.328 | +95.9 MiB | 139.0 MiB | 13895.737 |
| hybrid run 2 | 7974 | 452074 | 304.4 | 0.312 | +95.8 MiB | 138.9 MiB | 13199.026 |
| hybrid run 3 | 7974 | 452074 | 296.6 | 0.297 | +95.7 MiB | 138.6 MiB | 13958.018 |
| legacy run 1 | 7974 | 446948 | 60.1 | 0.062 | +21.9 MiB | 67.7 MiB | 8047.28 |
| legacy run 2 | 7974 | 446948 | 61.4 | 0.062 | +21.6 MiB | 66.4 MiB | 8195.873 |
| legacy run 3 | 7974 | 446948 | 60.4 | 0.062 | +21.8 MiB | 66.9 MiB | 8074.694 |

Warmup-значения (исключены): hybrid 302.0 ms / 0.297 s / +95.7 MiB / peak 138.9 MiB /
13700.697 ms wall; legacy 62.4 ms / 0.062 s / +22.0 MiB / peak 67.7 MiB / 8064.253 ms wall.

### 6.2. Циклы запросов (`queries + kinematic pose`)

Значения `mean / p95 / p99` в µs; `process CPU` и `work` в секундах за цикл.

| Режим / прогон | 0 legacy sweeps: mean / p95 / p99 | CPU / work, s | 100 legacy sweeps: mean / p95 / p99 | CPU / work, s |
|---|---|---|---|---|
| hybrid run 1 | 74.39 / 86.50 / 124.60 | 0.156 / 0.149 | 526.04 / 573.90 / 700.90 | 1.109 / 1.052 |
| hybrid run 2 | 78.09 / 99.90 / 117.90 | 0.156 / 0.156 | 546.34 / 634.50 / 755.50 | 1.141 / 1.093 |
| hybrid run 3 | 74.80 / 88.80 / 122.60 | 0.141 / 0.150 | 540.55 / 633.80 / 772.50 | 1.125 / 1.081 |
| legacy run 1 | 77.95 / 101.00 / 126.80 | 0.172 / 0.156 | 536.30 / 614.20 / 703.30 | 1.109 / 1.073 |
| legacy run 2 | 74.23 / 85.90 / 119.40 | 0.156 / 0.148 | 552.40 / 667.00 / 914.90 | 1.172 / 1.105 |
| legacy run 3 | 77.33 / 99.90 / 130.70 | 0.156 / 0.155 | 552.24 / 672.30 / 874.70 | 1.172 / 1.104 |

### 6.3. `physics:` по сценариям

`mean / p95 / p99` в µs, взято из строки `physics:`. Для hybrid p95/p99 — percentile по
сэмплам бенчмарка, не бакеты `sl-metrics`. В legacy все сценарии имеют `max active 0, final
active 0` (тела не активируются), поэтому значения около нуля не описывают реальную динамику.

| Сценарий | hybrid run 1 | hybrid run 2 | hybrid run 3 | legacy run 1 | legacy run 2 | legacy run 3 |
|---|---:|---:|---:|---:|---:|---:|
| 0 settled | 0.03 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 50 settled | 0.04 / 0.10 / 0.10 | 0.04 / 0.10 / 0.10 | 0.05 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.03 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 200 settled | 0.04 / 0.10 / 0.10 | 0.04 / 0.10 / 0.10 | 0.04 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 500 settled | 6.52 / 40.30 / 54.80 | 6.57 / 40.60 / 55.40 | 6.96 / 43.50 / 58.80 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 50 moving | 284.40 / 386.70 / 501.70 | 271.23 / 363.90 / 487.10 | 281.18 / 386.20 / 496.70 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 100 moving | 562.51 / 796.10 / 935.70 | 534.94 / 740.50 / 893.10 | 575.58 / 858.30 / 1081.50 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 200 moving | 1166.49 / 1640.80 / 1955.70 | 1080.05 / 1460.20 / 1877.50 | 1237.99 / 1929.70 / 2688.90 | 0.03 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 500 moving | 2603.29 / 3486.60 / 4529.50 | 2362.58 / 3095.40 / 3982.00 | 2557.16 / 3541.20 / 4316.20 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |
| 100 impulse | 239.57 / 873.90 / 1522.50 | 209.80 / 688.80 / 1219.80 | 227.87 / 766.10 / 1342.20 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 | 0.02 / 0.10 / 0.10 |

Активность тел в hybrid: `500 settled` — max active 2, final active 0; `100 impulse` — max
active 100, final active 2; у всех `moving` — max active = final active = числу тел. Первый тик
импульса (`mass impulse first tick`, µs): hybrid 1522.50 / 1340.80 / 1455.10, legacy
0.10 / 0.00 / 0.10.

### 6.4. Двери и лифт

Строка `door toggles and moving elevator carrying a pickup`, `mean / p95 / p99` в µs:

| Прогон | hybrid | legacy |
|---|---:|---|
| run 1 | 19.03 / 21.30 / 24.60 | строка отсутствует в файле |
| run 2 | 19.52 / 23.20 / 29.50 | строка отсутствует в файле |
| run 3 | 19.10 / 21.40 / 23.20 | строка отсутствует в файле |

Для legacy этот сценарий в raw-файлах не выведен — значение **`NOT_MEASURED`**, не ноль.

## 7. `sl-bot load` (smoke и stress, по одному прогону)

Отчёты: `target/sl-bot-reports/load-2.json`, `target/sl-bot-reports/load-10.json`; консольные
логи — `raw/slbot-smoke.txt`, `raw/slbot-stress.txt`. Оба профиля завершились с `exit_code=0`,
`ok=true`, `server_stopped=true`, `poll_errors=0`, `scrape_errors=0`,
`unexpected_disconnects=[]`, `duplicate_spawns=0`, `stale_objects=0`, `object_growth=0`.

| Профиль | exit code | joins / reconnects / round_restarts / failures | alive_at_end / with_role | role_change_requests | duration_ms | wall_clock_ms |
|---|---:|---|---|---|---:|---:|
| `smoke` (2 clients, 6.0 s, churn=false) | 0 | 2 / 0 / 0 / 0 | 2 / 2 | 1 | 9381 | 9816.38 |
| `stress` (10 clients, 45.0 s, churn=true) | 0 | 10 / 5 / 3 / 0 | 10 / 1 | 9 | 72426 | 72807.673 |

Дополнительно в `stress`: `connections_total=15`, `disconnections_total=5`,
`preauth_rejected_total=53`, `auth_failed_total=0`, `rate_limited_total=0`,
`send_queue_drops_total=0`; в `smoke`: `connections_total=2`, `disconnections_total=0`,
`preauth_rejected_total=6`.

### 7.1. RSS и счётчики сообщений

`delta` для сообщений — разница `load_end - load_start`, то есть изменение за измерительное окно
нагрузки; в скобках указаны абсолютные значения `load_start → load_end`. RSS-дельта —
`load_end - load_start`; `baseline` и `load_end` приведены как есть (байты).

| Профиль | RSS baseline | RSS load_start | RSS load_end | delta start→end (MiB) | messages_sent start→end | messages_received start→end | events_delivered start→end |
|---|---:|---:|---:|---:|---:|---:|---:|
| `smoke` | 65679360 | 173559808 | 173854720 | 294912 B (0.281) | 2439 → 4320 (+1881) | 8 → 13 (+5) | 6 → 6 (+0) |
| `stress` | 57208832 | 174366720 | 181354496 | 6987776 B (6.664) | 23875 → 118120 (+94245) | 101 → 395 (+294) | 30 → 100 (+70) |

Для полноты: `baseline → load_end` по RSS — 65679360 → 173854720 B (= +108175360 B, 103.164 MiB)
для smoke и 57208832 → 181354496 B (= +124145664 B, 118.395 MiB) для stress; по сообщениям —
+4320 sent / +13 received / +6 events (smoke) и +118120 / +395 / +100 (stress). Во время
рестартов раунда RSS в сэмплах падал (например, 78753792 B на 40650 ms в stress), поэтому
`load_end` — это снимок на момент окончания, а не пик; наибольшее значение `resident_bytes` в
отчёте stress — 181354496 B (`load_end`).

Наблюдения ботов (`bot_observed_messages`): smoke — spawns 1250, destroys 0, rpcs 520,
undecodable 0; stress — spawns 28371, destroys 45, rpcs 14913, undecodable 0.

### 7.2. Гистограммы тика

**Все значения — верхние границы бакетов `sl-metrics` (`*_upper_ms`), не точные латентности.**
Числа приведены с точностью JSON-отчёта (длинные дроби — артефакт `f64`).

| Профиль | frame p50 / p95 / p99 upper, ms | frame samples | game_tick p50 / p95 / p99 upper, ms | game_tick samples |
|---|---|---:|---|---:|
| `smoke` | 0.256 / 2.048 / 2.8960000000000004 | 3284 | 2.048 / 2.8960000000000004 / 4.096 | 343 |
| `stress` | 0.18100000000000002 / 2.048 / 2.8960000000000004 | 19046 | 2.048 / 4.096 / 5.792000000000001 | 1995 |

## 8. Какие строки `system-cost-table.md` можно обновить

Перечисленные строки `docs/performance-audit/system-cost-table.md` до практической фазы имели
`NOT_MEASURED` в числовых колонках; по указанным значениям они обновлены. Единицы приведены;
p50/p95/p99 `sl-metrics`/`sl-bot` — верхние границы бакетов:

1. `Mirror | World::entity_states` — `replication_bench`, µs/tick: 450 obj / 1 observer clean
   **1.2, 1.2, 1.3** (runs 1–3), 450/40 clean **23.2, 22.0, 25.0**, 950/40 10% dirty
   **54.7, 49.2, 48.2**; полная матрица 8×3 — §4.
2. `Gameplay | Session::update_with_doors` — `game_tick` mean из `session_bench`, µs:
   10p/600t **87.2, 86.1, 90.1**; doors 20p **478.5, 448.3, 480.5**; 40p/500pk
   **1731.9, 1755.4, 1832.6**. Это весь probe `game_tick` (gameplay + doors), а не только
   `update_with_doors`; в таблице нужно явно отметить вложенность.
3. `Mirror | NetDriver::poll_send` (probe `net_send`: entity states, batching, transport flush) —
   mean, µs: **51.6, 52.0, 53.1** (10p), **108.6, 96.7, 99.7** (doors 20p),
   **482.7, 482.0, 485.0** (40p/500pk). Примеры не используют UDP, поэтому в комментарии
   сохранить ограничение «in-process, без UDP».
4. `Main loop | run (frame loop)` — из `sl-bot`, `frame` upper bounds, ms: smoke
   p50 **0.256**, p95 **2.048**, p99 **2.8960000000000004** (3284 сэмпла); stress p50
   **0.18100000000000002**, p95 **2.048**, p99 **2.8960000000000004** (19046 сэмплов).
   Клиенты — боты, не Unity players.
5. `Physics | Dynamics::advance` — `physics_bench` hybrid `physics:` mean, µs: 500 settled
   **6.52, 6.57, 6.96**; 100 moving **562.51, 534.94, 575.58**; 500 moving
   **2603.29, 2362.58, 2557.16**; 100 impulse **239.57, 209.80, 227.87**. Замерен
   `sim.advance`, а не весь `update_pickup_dynamics`; legacy **0.02–0.03** µs при
   `max active 0` не сравнивается напрямую с hybrid.

Остальные строки таблицы остаются `SOURCE_ANALYSIS` / `NOT_MEASURED`: в raw-файлах нет ни
per-thread CPU time, ни alloc/GC, ни сетевых датаграмм с реальными клиентами, ни ETW-трасс.
