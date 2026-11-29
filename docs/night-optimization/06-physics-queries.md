# Ночная оптимизация 06: физические запросы

> Статус: **реализовано и проверено локально**, ветка `opt/night-06-physics-queries`.
> База: `7956bc30a3e548d09522faf6d81c502e75ddd92b`.
> Измерения помечены как `MEASURED`; причины затрат и оценка сложности — как
> `[SOURCE_ANALYSIS]` / `ESTIMATED` по аудиту `docs/performance-audit/physics-profile.md`.
> Ветка не публиковалась, merge/rebase не выполнялись.

## 1. Исходная проблема

Аудит производительности (`docs/performance-audit/physics-profile.md`, разделы 5 и 7) показал,
что query-путь `PhysicsWorld` устроен так:

- статические коллайдеры лежат в TLAS/BVH, но **динамические коллайдеры обходятся линейно**
  в каждом `raycast`, `check_sphere`, `overlap_sphere`, `sphere_cast` и `sphere_cast_all`;
- каждый dynamic-коллайдер всё равно проверяется по AABB, то есть стоимость broad phase
  зависит от общего числа dynamic-коллайдеров, а не от числа реально затронутых запросом тел;
- для swept-запросов `Aabb::padded(...).ray(...)` создавал временный `Aabb` на каждый BVH-узел
  и каждый triangle-тест;
- внутри посещённого mesh-листа точная `sphere_triangle`/`ray_triangle` вызывалась для всех
  треугольников листа, хотя большинство из них не пересекает даже padded AABB;
- для box-формы один sweep всегда разворачивался в 12 triangle-тестов без дешёвого AABB-фильтра.

Бенчмарк `physics_bench hybrid` на аудитной базе показывал `0 sweeps` около 74–78 µs и
`100 sweeps` около 526–546 µs (см. раздел 5 и исходный аудит).

## 2. Что именно изменено

| Файл | Изменение |
|---|---|
| `crates/sl-physics/src/lib.rs` | per-body broad phase, triangle AABB-prefilter, устранён `unwrap()` при реинсерте Rapier chamber |
| `crates/sl-physics/src/math.rs` | `Aabb::ray_padded(...)` вместо temporary-box padded ray |
| `crates/sl-physics/src/bvh.rs` | `Bvh::ray_padded` использует новый inlined slab-тест |
| `docs/night-optimization/06-physics-queries.md` | этот отчёт |

Не менялись: Rapier solver, Cargo features, конфигурация physical pipeline, игровая геометрия,
сетевой протокол, `Session`/`World`/главный цикл, caller-код в `sl-game`.

### 2.1. Per-body broad phase для dynamic-коллайдеров

В `PhysicsWorld` добавлен `body_bounds: Vec<Aabb>` — по одному AABB на тело, параллельно `bodies`.
Каждый box — объединение AABB всех динамических инстансов, принадлежащих телу. Он пересчитывается:

- в `rebuild_dynamic()` после перестройки dynamic-массива;
- в `set_body_pose()` и `set_body_transform()` после перепозиционирования инстансов;
- в body-ветке `set_group_progress()` после изменения baked-поз створок.

Новый `walk_dynamic(limit, intersects, visit)` сначала проверяет `body_bounds`, и только для
прошедших тел обходит их коллайдеры. Callback `visit` может вернуть `false` для раннего выхода;
порядок обхода должен оставаться тем же, что и у старого линейного цикла, поэтому порядок hit'ов
и результат `sphere_cast` (первый hit) не меняются.

`walk_dynamic` используется в четырёх местах:

- `walk_ray` — `bounds.ray(origin, inv_dir, limit)`;
- `sphere_contacts` и `overlap_sphere` — `bounds.overlaps(&query)`;
- `walk_sphere` — `bounds.ray_padded(pad, origin, inv_dir, limit)`.

### 2.2. Inlined padded AABB-ray

`Aabb::ray()` теперь просто вызывает `Aabb::ray_padded([0.0; 3], ...)`. Padding применяется
внутри slab-теста по каждой оси, без выделения временного `Aabb`. `Bvh::ray_padded` и
`hit_sphere` больше не строят `bounds.padded(...)`.

### 2.3. AABB-prefilter для треугольников

Добавлен `triangle_bounds(&[Vec3; 3]) -> Aabb`. Он используется:

- в mesh-пути `ray_instance`: до точного `ray_triangle`;
- в mesh-пути `sphere_instance`: до точного `sphere_triangle`, с тем же консервативным `pad`,
  что и у BVH-узла;
- перед каждым из 12 triangle-sweep бокса в `sphere_instance`: `ray_padded([radius; 3], ...)`.

Prefilter ничего не отбрасывает за границы padded AABB, поэтому касательные попадания по ребру
и начальные пересечения (`initial_overlap`) сохраняются.

### 2.4. Мелкая правка надёжности

В `set_body_transform()` убран `unwrap()` при повторной вставке chamber в Rapier: теперь используется
`let Some(body) = self.bodies.get(index)`. Это не меняет поведения, но убирает панику на невозможном
ранее пути.

## 3. Сложность

| Путь | До | После |
|---|---|---|
| Dynamic broad phase одного запроса | `O(D)` AABB-тестов, где `D` — все dynamic-коллайдеры | `O(B)` тестов box тела + `O(C_visited)` его коллайдеров; худший случай `O(B + D)`, обычный — только затронутые тела |
| BVH padded ray | temporary AABB на узел | тот же тест трёх осей без аллокации; асимптотика `O(log N + k)` не изменилась |
| Треугольники в посещённом листе | `O(T_leaf)` точных ray/triangle вызовов | `O(T_leaf)` дешёвых AABB-тестов + только кандидаты с точной математикой |
| 12 triangle-sweep бокса | 12 вызовов `sphere_triangle` | 12 AABB-тестов + только реальные кандидаты |

`B` — число тел, `C_visited` — число коллайдеров прошедших фильтр тел, `T_leaf` — треугольники
посещённого листа. Для сцены бенчмарка с одним движущимся телом `9000` per-body фильтр почти
не даёт выигрыша: он проверен regression-тестами, а видимый прирост в `100 sweeps` в основном
даёт triangle-prefilter.

## 4. Тесты

Добавлены/расширены:

- `math::tests::triangle_queries` — проверки `Aabb::ray_padded`, включая попадание в расширенную
  грань и промах за ней;
- `tests::dynamic_broad_phase_tracks_body_bounds` — moved body виден `raycast`/`check_sphere`/
  `overlap_sphere`/`sphere_cast`, перестаёт попадаться после перемещения, масштабирование обновляет box;
- `tests::body_panel_bounds_follow_baked_progress` — swept-box створки до `set_group_progress`
  и сужение до baked-позы после него;
- `tests::mesh_triangle_prefilter_keeps_thin_face_edge_and_initial_contacts` — radius `0.049`,
  попадание в грань, касание ребра вне центральной плоскости и initial overlap в `SphereCastAll`.

Команды и результат:

```sh
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p sl-physics --lib          # 32 passed
cargo test --workspace                  # all passed
```

Все команды выполнялись через `& D:\SLRusted-night\run-locked.ps1 ...`; `cargo clean` не вызывался.

## 5. Бенчмарк

### 5.1. Протокол

Использован существующий `crates/sl-game/examples/physics_bench.rs`, режим `hybrid`:

```sh
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --features physics-profiler --example physics_bench
& D:\SLRusted-night\run-locked.ps1 'D:\SLRusted-night\target\release\examples\physics_bench.exe' hybrid
```

На каждый замер: 1 warmup + 3 измеренных запуска. Warmup (`run1`) в таблицы не включён.
Сцена: seed `12345`, 7974 коллайдера, 452074 треугольника, 7314 map-коллайдеров импортированы
в Rapier, 514 shared mesh variants, 53 прототипа, один body `9000` перемещается каждый tick,
door animation выключена (`0 panel groups`). За один tick выполняется 20 `raycast` + 20
`check_sphere`, плюс 0 или 100 `sphere_cast` с radius `0.25` и limit `0.1`.

Из-за Concurrent benchmark в общем `target` (`physics_bench`, другой PID, команда с
`--physics-mode seq`) общий `physics_bench.exe` был пересобран чужим процессом, а команда
сборки после правок получила `LNK1104`. Чужой процесс не убивался. Поэтому baseline-выводы
взяты только из сохранённых `run{1..4}.txt` до правок, а после-бинарник собран в отдельный
`target\opt06`:

```sh
& D:\SLRusted-night\run-locked.ps1 cargo build --release --target-dir D:\SLRusted-night\target\opt06 -p sl-game --features physics-profiler --example physics_bench
& D:\SLRusted-night\run-locked.ps1 'D:\SLRusted-night\target\opt06\release\examples\physics_bench.exe' hybrid
```

Raw-выводы: `C:\Users\Finor\AppData\Local\Temp\opencode\physics-bench-baseline\run{1..4}.txt`
и `...\physics-bench-after\run{1..4}.txt`.

### 5.2. Результаты, измеренные run 2–4

Все значения в µs; `mean` — среднее по трём измеренным запускам.

| Метрика | Baseline mean (range) | После mean (range) | Relative |
|---|---:|---:|---:|
| `0 legacy sweeps` mean | 84.18 (80.25–89.21) | 78.45 (71.19–86.32) | −6.8% |
| `0 legacy sweeps` p95 | 111.37 (97.50–132.60) | 105.93 (96.40–124.40) | −4.9% |
| `0 legacy sweeps` p99 | 138.73 (117.80–169.40) | 137.93 (121.50–152.00) | −0.6% |
| `100 legacy sweeps` mean | 618.11 (591.64–654.37) | 426.06 (392.80–472.48) | −31.1% |
| `100 legacy sweeps` p95 | 869.57 (791.40–974.10) | 601.40 (529.00–708.30) | −30.8% |
| `100 legacy sweeps` p99 | 1034.27 (941.70–1150.00) | 697.30 (601.00–878.90) | −32.6% |
| door toggles + elevator mean | 22.80 (21.13–26.03) | 22.97 (19.03–26.59) | шум, ≈0 |

Как видно из таблицы, `100 sweeps` имеет непересекающиеся диапазоны mean/p95 между baseline и после,
тогда как `0 sweeps` и door/elevator сильно перекрываются. Это согласуется с тем, что основная
масса правок (`triangle_bounds`) как раз лежит в swept-пути.

### 5.3. Достоверность прироста

- `-31%` на `100 sweeps` — **MEASURED в рамках этого локального прогона**, согласованный по
  протоколу и непересекающимся диапазонам; это не доказательство такого же ускорения на реальном сервере.
- `-6.8%` на `0 sweeps` и p99 около нуля следует считать шумом: managed runtime, scheduler,
  Concurrent benchmark и квантованные in-process гистограммы дают разброс.
- `p95/p99` в `physics_bench` — percentile сэмплов в процессе, не `sl-metrics`-гистограммы;
  их абсолютные значения зависят от распределения сэмплов.
- Старый аудит (`docs/performance-audit/raw/measurements-2026-11-29.md`) давал
  `0 sweeps` 74.39/78.09/74.80 µs и `100 sweeps` 526.04/546.34/540.55 µs. Те цифры
  **нельзя** сравнивать напрямую с этой таблицей: другой бинарник и другая нагрузка хоста.
- Отдельный бинарник `target\opt06` исключает блокировку exe, но не устраняет конкуренцию
  за CPU с Concurrent benchmark.
- Реальные Unity-клиенты, UDP, auth и весь серверный цикл в этом бенчмарке отсутствуют;
  клиент не запускался по правилам проекта.

## 6. Риски и проверки семантики

- **Stale `body_bounds`** — самый опасный риск: пропущенный hit или лишний обход. Все три
  места изменения поз покрыты regression-тестами.
- **Консервативность AABB-prefilter** — проверено на radius `0.049`: face hit, tangential
  edge capsule и initial overlap. Для mesh padding в local space используется
  `radius * length(row(inverse))`, что консервативно ограничивает эллипсоид sweep-сферы.
- **Порядок hit'ов** — dynamic-обход идёт в прежнем порядке `bodies`/`dynamic`; `sphere_cast`
  по-прежнему берёт ближайший hit, `sphere_cast_all` сортирует final vector по instance.
- **Door/lift/OH-58D/chopper** — посещение body-ветки `set_group_progress` и
  `set_body_transform` обновляет box; regression-тест на panel progress. Отдельный прогон
  `door toggles and moving elevator carrying a pickup` не показал ухудшения (в пределах шума).
- **Collision layers/triggers/query triggers** — `active()` и `mask` вызываются внутри
  `hit_ray`/`instance_contacts` как раньше; broad phase только сужает множество кандидатов.
- **Hitboxes** — используют свои `PhysicsWorld`/BVH; изменения затронули общий `sl-physics`,
  workspace-тесты проходят, но отдельный hitreg-бенчмарк не запускался.

## 7. Конфликты и что не сделано

Конфликтов с Cargo.toml, protocol, `Session`, `World` и главным циклом нет. Наиболее вероятный
будущий merge-конфликт — `crates/sl-physics/src/lib.rs`, если параллельно меняются те же
query-функции или структура `PhysicsWorld`.

Не сделано намеренно:

- Rapier solver, `parallel` feature, CCD и настройки solver'а не трогались;
- общий scheduler, ECS, глобальные блокировки и `unsafe` не вводились;
- кэш query-результатов и per-frame hitbox/zone cache не добавлялись;
- caller-код в `sl-game` (per-player sweeps, flyby, zone fallback) не оптимизировался;
- отдельные счётчики `dynamic bodies visited`, `sphere_triangle calls` не добавлены;
- реальный клиентский smoke-test не выполнялся — только in-process тесты и бенчмарк.

## 8. Данные и Git

- `data/` — gitignored junction на `D:\SLRusted-new-main\data`; в коммит не входит.
- Master key и любые derived-from-game артефакты не коммитировались.
- Ветка: `opt/night-06-physics-queries`; push/merge/rebase не выполнялись.
- База: `7956bc30a3e548d09522faf6d81c502e75ddd92b`.
- Локальный коммит с этими изменениями создаётся в конце работы; фактический итоговый
  `HEAD` выводится в финальном отчёте (`git rev-parse HEAD`).
