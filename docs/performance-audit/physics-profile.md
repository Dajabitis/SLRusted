# SLRusted: финальный статический профиль физики

> **Обновление 2026-11-29.** Профиль работающего сервера, real-client нагрузка, ETW/WPR и GC
> по-прежнему `NOT_MEASURED`. После одобрения владельцем был собран и запущен отдельный
> `physics_bench` с feature `physics-profiler`; его тайминги приведены ниже как
> `MEASURED (this audit)`. Игровой клиент не запускался; серверные процессы не завершались вручную.
>
> `[SOURCE_ANALYSIS]` Статическая часть аудита выполнена чтением репозитория
> `D:\SLRusted-new-main` и отчётов `06-physics.md`, `01-entry-mainloop.md`, `02-session.md`,
> `03-gameplay-systems.md`, `10-dependencies.md`, `12-allocations-copies.md`. Полные raw-результаты
> практической фазы — `raw/measurements-2026-11-29.md`.

## Практические измерения 2026-11-29 (`MEASURED (this audit)`)

Отдельная сборка `cargo build --release -p sl-game --features physics-profiler --example
physics_bench`; запуски `physics_bench.exe hybrid` и `physics_bench.exe legacy`, по 1 warmup + 3
измеренных прогона. p95/p99 здесь — percentile по сэмплам бенчмарка, а не бакеты
`sl-metrics`. Окружение — `raw/env-2026-11-29.md`, полные таблицы — `raw/measurements-2026-11-29.md`
§6.

| Сценарий | hybrid mean / p95 / p99, µs (runs 1–3) | legacy mean / p95 / p99, µs (runs 1–3) |
|---|---|---|
| `queries + kinematic pose + 0 legacy sweeps` | 74.39 / 78.09 / 74.80 mean; p95 86.50–99.90; p99 117.90–124.60 | 77.95 / 74.23 / 77.33 mean; p95 85.90–101.00; p99 119.40–130.70 |
| `queries + kinematic pose + 100 legacy sweeps` | 526.04 / 546.34 / 540.55 mean; p95 573.90–634.50; p99 700.90–772.50 | 536.30 / 552.40 / 552.24 mean; p95 614.20–672.30; p99 703.30–914.90 |
| `Dynamics::advance`, 500 settled | 6.52 / 6.57 / 6.96 mean; p95 40.30–43.50; p99 54.80–58.80 | 0.02 mean; max active 0 |
| `Dynamics::advance`, 100 moving | 562.51 / 534.94 / 575.58 mean; p95 740.50–858.30; p99 893.10–1081.50 | 0.02 mean; max active 0 |
| `Dynamics::advance`, 500 moving | 2603.29 / 2362.58 / 2557.16 mean; p95 3095.40–3541.20; p99 3982.00–4529.50 | 0.02 mean; max active 0 |
| `Dynamics::advance`, 100 impulse | 239.57 / 209.80 / 227.87 mean; p95 688.80–873.90; p99 1219.80–1522.50 | 0.02 mean; max active 0 |
| `door toggles and moving elevator carrying a pickup` | 19.03 / 19.52 / 19.10 mean; p95 21.30–23.20; p99 23.20–29.50 | строка отсутствует в raw-файлах — `NOT_MEASURED` |

Facility: 7974 colliders; hybrid build CPU 0,297–0,328 s / peak RSS 138,6–139,0 MiB,
legacy build CPU 0,062 s / peak RSS 66,4–67,7 MiB. Значения `physics: ~0,02 µs` в legacy не
сравнимы с активной динамикой hybrid: во всех сценариях с телами указано `max active 0`.

---

## 1. Статус, обозначения и источники

| Метка | Значение |
|---|---|
| `SOURCE_ANALYSIS` | Утверждение прочитано напрямую в коде/манифесте; указан `file:line`. |
| `ESTIMATED` | Форма стоимости, частота или сложность выведена из структуры кода. Это не измерение. |
| `MEASURED (this audit)` | Тайминг из отдельного `physics_bench` 29.11.2026; не является профилем сервера. |
| `NOT_MEASURED` | Реальная стоимость в работающем сервере неизвестна. |

`[SOURCE_ANALYSIS]` Все `file:line` ниже относятся к состоянию `D:\SLRusted-new-main` на момент
чтения; при изменении HEAD номера строк нужно перепроверять.

`[SOURCE_ANALYSIS]` Основной источник — `06-physics.md`; перекрёстные проверки порядка тика,
потоков, read/write set и аллокаций взяты из `01-entry-mainloop.md`, `02-session.md`,
`03-gameplay-systems.md`, `10-dependencies.md`, `12-allocations-copies.md`.

`[SOURCE_ANALYSIS]` Ссылки на `docs/physics-benchmark.md` в этом документе упоминают только
существование синтетического бенчмарка и его методику. Данные того файла **не переносятся** сюда
как результаты текущего аудита: `docs/physics-benchmark.md:19-40`.

---

## 2. Инвентарь collision world

`[SOURCE_ANALYSIS]` В `crates/sl-physics/src/lib.rs:459-475` `PhysicsWorld` содержит четыре
разных представления геометрии: статические `instances` в TLAS `tlas: Bvh`, отдельный линейный
массив `dynamic` для коллайдеров зарегистрированных тел, `meshes` с собственными BVH и
`Option<Box<Dynamics>>` с Rapier-миром.

`[SOURCE_ANALYSIS]` TLAS строится один раз из AABB статических инстансов; порядок листьев
перекладывает `instances`, поэтому сам узел хранит только диапазон
(`crates/sl-physics/src/lib.rs:630-657`, `crates/sl-physics/src/bvh.rs:12-24`). BVH — медианное
разбиение по widest centroid axis, `LEAF_SIZE = 8`, фиксированный стек `64`
(`crates/sl-physics/src/bvh.rs:1-10,55-109,113-180`).

`[SOURCE_ANALYSIS]` Каждый `TriangleMesh` тоже строит BVH один раз в `TriangleMesh::new`; triangles
переупорядочиваются в leaf order (`crates/sl-physics/src/lib.rs:38-67`).

`[SOURCE_ANALYSIS]` AABB анимированной панели расширяется до всей траектории:
`PANEL_BOUNDS_SAMPLES = 8`, union девяти progress-образов (`0..=8`) хранится в `Instance::bounds`,
поэтому static BVH не перестраивается при движении панели
(`crates/sl-physics/src/lib.rs:92-94,524-537,1035-1040`).

`[SOURCE_ANALYSIS]` `dynamic` содержит коллайдеры всех тел: камеры вертолёта регистрируются через
`add_body_at` (`crates/sl-game/src/collision.rs:279-304`), камеры лифтов — через
`add_body_with_panels` (`crates/sl-game/src/collision.rs:305-332`), админ-игрушки — через
`add_body` + `set_body_transform` (`crates/sl-game/src/admin_toys.rs:857-866`), удаление идёт через
`remove_body` (`crates/sl-game/src/admin_toys.rs:1024-1032`).

`[SOURCE_ANALYSIS]` Массив `dynamic` пересобирается целиком в `rebuild_dynamic` при каждом
`add_body` / `remove_body`: очистка, проход по всем телам и всем их локальным коллайдерам, вызов
`make_instance` для каждого (`crates/sl-physics/src/lib.rs:700-729,784-811`). `WorldBuilder::finish`
вызывает `add_body_with_metadata` последовательно для каждого тела
(`crates/sl-physics/src/data.rs:638-648`).

`[SOURCE_ANALYSIS]` Rapier-мир создаётся выборочно: `Dynamics::from_map` обходит
`map.instances`, но берёт только `needs_map_collider(inst)` — не trigger и слой из
`map_layers`, который может контактировать с пикапами (`crates/sl-physics/src/dynamics.rs:330-362`).
Тела лифтов вставляются отдельно через `insert_chamber` (`dynamics.rs:352-354,364-406`).

`[SOURCE_ANALYSIS]` Broad phase Rapier прогревается на потоке загрузки вызовом
`world.detect_collisions(&(), &())` (`crates/sl-physics/src/dynamics.rs:355-357`). Формы мешей
кэшируются по `(mesh index, convex, квантованный scale)`; одинаковые масштабированные копии не
строят BVH заново (`crates/sl-physics/src/dynamics/geometry.rs:18-22,117-155`).

`[SOURCE_ANALYSIS]` Построение всего collision world вынесено в фоновый поток `Collision world`
(`crates/slrusted/src/main.rs:169-251`, spawn — `197-199`), а результат один раз забирается в
игровом цикле через `try_recv` (`crates/slrusted/src/main.rs:3545-3577`). Внутри игрового потока
`Session::set_physics` заменяет мир целиком, навешивает waypoints камер, админ-игрушки и позы
вертолёта (`crates/sl-game/src/session.rs:976-990`).

`[SOURCE_ANALYSIS]` Модели хитбоксов — отдельные `PhysicsWorld` без `dynamics`: `ModelHitboxes::new`
строит `ColliderFile` только из хитбоксов и вызывает `builder.build()`
(`crates/sl-game/src/hitboxes.rs:70-127`). Обычный `raycast` модели идёт через её BVH
(`crates/sl-game/src/hitboxes.rs:148-165`).

`[SOURCE_ANALYSIS]` Лог загрузки уже печатает счётчики `instances().len()`, `triangle_count()`,
`dynamics.collider_count()`, `shared_mesh_count()`, `pickup_prefab_count()` и
`skipped_shape_count()` (`crates/slrusted/src/main.rs:229-245`), но значения этих счётчиков в
данном аудите не снимались.

`[ESTIMATED]` Инвентарь распадается на: (а) статический TLAS, (б) линейный dynamic-массив,
(в) Rapier-копию подмножества статики + dynamic-тела, (г) per-model hitbox world. Рост стоимости
запросов зависит в первую очередь от (б) и (г), а не от размера TLAS.

`[NOT_MEASURED]` Реальные размеры всех четырёх представлений в матче, а также доля памяти и
времени, которую они занимают, не измерены.

---

## 3. Rapier 0.36.1 без `parallel`

`[SOURCE_ANALYSIS]` Зависимость объявлена как `rapier3d = "0.36.1"`
(`crates/sl-physics/Cargo.toml:14`); единственная объявленная фича —
`physics-profiler = ["rapier3d/profiler"]` (`crates/sl-physics/Cargo.toml:16-17`). `parallel`
не перечислен ни в зависимостях, ни в фичах.

`[SOURCE_ANALYSIS]` `Cargo.lock` фиксирует `rapier3d 0.36.1`, `parry3d 0.31.1`,
`nalgebra 0.35.0` (`Cargo.lock:1553-1557`, `1308-1312`, `1110-1114`).

`[SOURCE_ANALYSIS]` В локально установленном манифесте rapier3d default features — `dim3`,
`f32`, `std` (`C:\Users\Finor\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\rapier3d-0.36.1\Cargo.toml:66-70`),
а `parallel` подключает `dep:rayon`, `std` и `parry3d/parallel`
(там же, `79-83`). Следовательно, rayon-параллелизма в текущей конфигурации нет.

`[SOURCE_ANALYSIS]` В документации проекта прямо сказано: «Rapier runs on one thread»
(`docs/physics-benchmark.md:24`). Команды бенчмарка включают `physics-profiler` только для
`--example physics_bench` (`docs/physics-benchmark.md:26-29`,
`crates/sl-game/Cargo.toml:35-36`).

`[SOURCE_ANALYSIS]` Методы `enable_profiling` и `last_step_costs` есть
(`crates/sl-physics/src/dynamics.rs:1209-1219`), но вызываются только в example
(`crates/sl-game/examples/physics_bench.rs:358,401`). Серверный бинарник их не вызывает.

`[SOURCE_ANALYSIS]` CCD включается только для брошенных гранат: `spawn_thrown_projectile`
передаёт `ccd = true` (`crates/sl-physics/src/dynamics.rs:759-776`), а затем поле попадает в
`.ccd_enabled(ccd)` (`dynamics.rs:819-830`). Обычные пикапы CCD не получают.

`[SOURCE_ANALYSIS]` Контактные хуки включаются выборочно: при отличном от базового статическом
трении, отскоке или legacy patch friction (`crates/sl-physics/src/dynamics/geometry.rs:160-183`);
реализация обходит solver contacts (`crates/sl-physics/src/dynamics/contacts.rs:11-30`).

`[ESTIMATED]` Один шаг Rapier в текущей конфигурации выполняется на gameplay-потоке внутри
`update_pickup_dynamics`; распараллеливания шага по ядрам нет.

`[NOT_MEASURED]` Выгода от `parallel`, влияние CCD и стоимость contact hooks не проверялись.
`[ESTIMATED]` Включение `parallel` меняет порядок решения и детерминизм, поэтому требует повторной
валидации против PhysX-референса.

---

## 4. Тактность игрового цикла и лимит шагов Rapier

`[SOURCE_ANALYSIS]` Главный цикл спит `POLL_INTERVAL = 1 ms` в активном режиме и
`IDLE_POLL_INTERVAL = 20 ms` в idle (`crates/slrusted/src/main.rs:78-79,3503-3507,3854-3858`).
Это нижняя граница периода итерации, а не гарантия тикрейта.

`[SOURCE_ANALYSIS]` Gameplay-тик гейтится `IdleMode::gameplay_due`: вне idle интервал
`1 / server_tickrate`, в idle — `1 / idle_mode_tickrate`, значение `-1` означает «каждый вызов»
(`crates/sl-game/src/idle.rs:166-181`). Конфиг по умолчанию: `tickrate = 60`
(`crates/sl-config/src/lib.rs:29-30,192,202`), `idle_mode_tickrate = 1`
(`crates/sl-config/src/lib.rs:107-108,351,360`).

`[SOURCE_ANALYSIS]` `simulation_dt` берётся из масштабируемых часов симуляции
(`crates/slrusted/src/main.rs:3515-3523`, `crates/sl-game/src/idle.rs:11-38`); в idle время
симуляции домножается на `0.01`. Моторы и физика получают именно `simulation_dt`
(`crates/sl-game/src/session.rs:4831-4853`).

`[SOURCE_ANALYSIS]` Auth FixedUpdate — отдельный контур: `FIXED_DELTA_TIME = 0.02`
(`crates/sl-game/src/auth.rs:43`) и догоняющий `while` без лимита шагов
(`crates/slrusted/src/main.rs:3511-3514`). Он работает на каждой итерации цикла, независимо от
`gameplay_due` и idle.

`[SOURCE_ANALYSIS]` Rapier использует `fixed_step` из извлечённых данных: в
`data/world/colliders.json` записано `0.0199999929138322`; `Dynamics::from_map` валидирует его и
класт в `integration_parameters.dt` (`crates/sl-physics/src/dynamics.rs:246-259,284`).

`[SOURCE_ANALYSIS]` `MAX_STEPS_PER_UPDATE = 4` (`crates/sl-physics/src/dynamics.rs:236-237`).
`advance` делает early-out, если нет пикапов или нет грязных сущностей и активных dynamic-тел
(`dynamics.rs:1068-1076`), ограничивает `frame_dt` сверху `fixed_step * 4` (`1077-1081`) и число
шагов (`1082-1083`). При `steps == 0` обновляются позы камер и пересылаются транспортированные
тела (`1084-1095`). После шагов сбрасывается `dirty`, пересчитываются target-позы камер и
собираются awake-тела и переходы в sleep (`1143-1163`).

`[SOURCE_ANALYSIS]` Вызов `advance` живёт в `Session::update_pickup_dynamics`: синхронизация тел,
шаг, sampling камер, рассылка motion и удаление bodies (`crates/sl-game/src/session.rs:1150-1168`,
вызов — `4831`).

`[ESTIMATED]` При активном тикрейте 60 и `fixed_step ≈ 0.02` на каждый gameplay-тик приходится
порядка одного fixed step; лимит в 4 шага — защита от spiral of death после просадки. Число
фактических шагов на тик, их гистограмма и доля early-out'ов не измерены.

`[NOT_MEASURED]` Поведение под реальными просадками, в idle и при большом числе активных пикапов
не замерено; догоняющий auth-цикл и физический лимит шагов не сравнивались по стоимости.

---

## 5. Реализации запросов

| Путь | Что делает по коду | Метка |
|---|---|---|
| `raycast` / `linecast` → `walk_ray` | TLAS `tlas.ray` по статическим инстансам, затем полный перебор `self.dynamic`; перед точным teстом `active` и AABB `inst.bounds.ray`. | `[SOURCE_ANALYSIS]` `crates/sl-physics/src/lib.rs:1226-1261,1263-1309,1199-1224` |
| `check_sphere` / `overlap_sphere` → `sphere_contacts` | TLAS `overlap` по AABB запроса, затем полный перебор `dynamic`; `check_sphere` прерывается через callback, `overlap_sphere` собирает `Vec<Overlap>` и сортирует по `instance`. | `[SOURCE_ANALYSIS]` `lib.rs:1311-1354,1455-1508` |
| `sphere_cast` / `sphere_cast_all` → `walk_sphere` | TLAS `ray_padded` с `pad = [radius; 3]`, затем полный перебор `dynamic`; `sphere_cast_all` собирает `Vec<Hit>` и сортирует по `(distance, instance)`. | `[SOURCE_ANALYSIS]` `lib.rs:1678-1783` |
| `sphere_instance` / `sphere_triangle` | Для mesh — BVH меша с padding, затем `sphere_triangle` на каждой грани; внутри — сдвинутая грань и три edge capsule. Для box — 12 треугольников. | `[SOURCE_ANALYSIS]` `lib.rs:394-455,1510-1561,1563-1597` |
| Hitbox-лучи | `ModelHitboxes::raycast*` через BVH модели; `raycast_in_pose*` перебирает **все** коллайдеры модели вручную. | `[SOURCE_ANALYSIS]` `crates/sl-game/src/hitboxes.rs:148-207` |
| Hitbox-overlap | `overlap_sphere` перебирает все коллайдеры модели, сортирует и дедуплицирует `Vec<u8>`; `overlap_capsule` вызывает его на каждом sample. | `[SOURCE_ANALYSIS]` `hitboxes.rs:245-297` |
| Rapier-запросы | `Dynamics::overlap_sphere` использует `world.intersect_shape`, затем вручную обходит все части тела через `shape.project_point`; `item_intersects_box` вызывает parry `intersection_test` напрямую для каждой части. | `[SOURCE_ANALYSIS]` `crates/sl-physics/src/dynamics.rs:938-962,1017-1063` |

`[SOURCE_ANALYSIS]` AABB-отсечение внутри `hit_ray` / `hit_sphere` есть, но оно не заменяет
broad phase: каждый dynamic-инстанс всё равно посещается циклом
(`crates/sl-physics/src/lib.rs:1199-1214,1641-1666`).

`[SOURCE_ANALYSIS]` `walk_ray` и `walk_sphere` сужают `max` после каждого hit, поэтому TLAS
обходит меньше листьев; dynamic-цикл при этом остаётся полным
(`crates/sl-physics/src/lib.rs:1239-1260,1695-1727`).

`[SOURCE_ANALYSIS]` `sphere_cast` при `radius <= 0` деградирует в `raycast`, `sphere_cast_all` —
в `raycast_all` (`crates/sl-physics/src/lib.rs:1742-1745,1768-1771`).

`[ESTIMATED]` Стоимость статического запроса растёт как `O(N_static_visited + N_dynamic)`, а не
как `O(log N + k)`. Для swept-запроса дополнительный множитель — число посещённых треугольников
и работа `sphere_triangle`.

`[ESTIMATED]` Hitbox-путь с анимированными позами растёт как `O(hitbox_colliders)` на кандидата,
а flyby — как `O(players × samples × hitbox_colliders)` на событие; sample-шаг задан как
`radius * 0.5` с минимумом `0.02` (`crates/sl-game/src/hitboxes.rs:248-266`; вызов —
`crates/sl-game/src/session/flyby.rs:29-67`).

`[NOT_MEASURED]` Число посещённых dynamic-инстансов, треугольников, hitbox-коллайдеров и время
каждого запроса в реальном матче не измерены.

Рекомендация `[NOT_MEASURED]`: сначала посчитать `N_dynamic`, число посещённых static leaves и число вызовов
`sphere_triangle` на кадр; только затем решать, нужен ли отдельный broad phase для `dynamic`
и callback-варианты `overlap_sphere` / `sphere_cast_all`.

---

## 6. Движущаяся геометрия и sync points

`[SOURCE_ANALYSIS]` Порядок внутри gameplay-тика фиксирован: `update_pickup_dynamics` →
grenades → firearms → `sync_door_physics` → lockers → `sync_chopper_physics` →
`update_movement` → `update_hitbox_motion` (`crates/sl-game/src/session.rs:4831-4854`). Это
гарантирует, что sweeps видят актуальные позы панелей (`10-dependencies.md:121,132-134`).

`[SOURCE_ANALYSIS]` Двери: `sync_door_physics` каждый кадр собирает `object_ids()`, сортирует и
дедуплицирует, затем для каждой двери читает `physics_state`; при неизменном состоянии выход,
иначе вызывает `set_group_enabled`, `set_group_trigger`, `set_group_progress`
(`crates/sl-game/src/session.rs:1218-1257`).

`[SOURCE_ANALYSIS]` Локеры: `sync_locker_physics` проходит `lockers.physics_states()` и меняет
прогресс только при изменении (`crates/sl-game/src/session.rs:1188-1207`).

`[SOURCE_ANALYSIS]` Камеры лифтов: `pose_chambers` применяет relocations, позы камер и прогресс
внутренних створок, затем sample'ит motion в waypoints
(`crates/sl-game/src/session.rs:1039-1071`). В Rapier chamber-тела двигаются интерполяцией между
`previous` и `target` на каждом fixed step (`crates/sl-physics/src/dynamics.rs:1104-1129`);
смена waypoint'а переносит пассажиров и помечает их `transported`
(`dynamics.rs:575-609`).

`[SOURCE_ANALYSIS]` Вертолёт: `sync_chopper_physics` получает `Vec` поз из `Chopper::tick`,
вызывает `set_body_pose` для каждого тела и переключает `CHOPPER_GROUP` через `set_group_enabled`
(`crates/sl-game/src/session.rs:1004-1036`; animator — `crates/sl-game/src/chopper.rs:335-367,376-392`).
`set_body_transform` имеет ранний выход, если поза и scale не изменились
(`crates/sl-physics/src/lib.rs:834-847`).

`[SOURCE_ANALYSIS]` Query-мир и Rapier обновляются вместе: `set_group_progress` меняет инстансы и
вызывает `set_group_panel_poses` / `set_body_panel_poses`
(`crates/sl-physics/src/lib.rs:969-1074`), а те, в свою очередь, переставляют matching colliders и
будят спящие тела через contact pairs (`crates/sl-physics/src/dynamics.rs:648-711`). Аналогичный
wake-up есть в `set_group_enabled` (`dynamics.rs:612-635`) и `remove_chamber`
(`dynamics.rs:408-435`). Импульсы и velocity change тоже помечают тело `dirty`
(`dynamics.rs:977-1007`).

`[SOURCE_ANALYSIS]` Для chamber-панелей `set_group_progress` дополнительно пересобирает все
dynamic-слоты тела через `make_instance` (`crates/sl-physics/src/lib.rs:1052-1070`). Для обычных
панелей BVH не трогается, потому что swept AABB уже покрывает весь ход
(`lib.rs:1031-1041`).

`[SOURCE_ANALYSIS]` Админ-игрушки добавляют и удаляют тела событийно, не каждый тик
(`crates/sl-game/src/admin_toys.rs:857-866,1024-1032`), но каждое такое событие вызывает
полный `rebuild_dynamic` (`crates/sl-physics/src/lib.rs:724,794,799-811`).

`[SOURCE_ANALYSIS]` Door ops из firearms/hitreg только кладутся в очередь
(`crates/sl-game/src/session/hitreg.rs:671-679`) и применяются `flush_door_ops_with` после
`update_with_doors` (`crates/sl-game/src/session/facility.rs:184-213`, вызов —
`crates/slrusted/src/main.rs:3637-3643`). Поэтому урон двери не меняет collision в том же кадре.

`[ESTIMATED]` Число `set_group_progress` / wake-up / `set_body_pose` на кадр зависит от числа
одновременно анимируемых дверей, локеров, камер и поз вертолёта; только на основе кода оно не
фиксировано.

`[NOT_MEASURED]` Стоимость двойной синхронизации, wake-up'ов и пересборки chamber-слотов не
замерена.

---

## 7. Статические hot spots (только по коду)

`[ESTIMATED]` Ранг ниже — рабочая гипотеза из исходников, не измеренный порядок.

| № | Кандидат | Почему дорого по коду | Частота | Стоимость |
|---:|---|---|---|---|
| 1 | Линейный проход `self.dynamic` в каждом запросе | Четыре пути запроса обходят все коллайдеры тел после BVH; AABB-отсечение не убирает посещение. `[SOURCE_ANALYSIS]` `crates/sl-physics/src/lib.rs:1248-1260,1340-1353,1503-1505,1713-1727` | `[SOURCE_ANALYSIS]` на каждый `raycast`/`overlap_sphere`/`sphere_cast`; `[ESTIMATED]` рост с числом тел | `[NOT_MEASURED]` |
| 2 | Per-player movement sweeps | `SLIDE_ITERATIONS = 3`, два.origin'а капсулы на итерацию, плюс вертикальный cast и crouch probe; `conns` сортируются и обходятся для каждого игрока. `[SOURCE_ANALYSIS]` `crates/sl-game/src/motor.rs:410-444`, `session/movement.rs:305-317,492-517,685-742` | `[ESTIMATED]` грубо 6–9 `sphere_cast` на игрока на gameplay-тик | `[NOT_MEASURED]` |
| 3 | Двойное представление query-BVH + Rapier | Одна геометрия живёт в `instances` и в Rapier; при каждом изменении панели переставляются оба мира и обходятся contact pairs для wake-up. `[SOURCE_ANALYSIS]` `crates/sl-physics/src/lib.rs:462-474,974-1074`, `dynamics.rs:330-351,612-711` | `[SOURCE_ANALYSIS]` на изменение двери/локера/камеры; `[ESTIMATED]` пик при массовом открытии | `[NOT_MEASURED]` |
| 4 | Анимированные hitbox-переборы | `raycast_in_pose_scaled` и `overlap_sphere` перебирают все коллайдеры модели; `overlap_capsule` умножает это на число sample'ов; `flyby` — на всех живых. `[SOURCE_ANALYSIS]` `crates/sl-game/src/hitboxes.rs:184-207,248-297`, `session/flyby.rs:29-67`, `session/hitreg.rs:370-385` | `[ESTIMATED]` `O(players × samples × hitbox_colliders)` на flyby / hitreg-кандидата | `[NOT_MEASURED]` |
| 5 | Zone/room raycast fallback | `room_at` и `zone_at` при промахе grid делают до двух `raycast` вверх/вниз; деконтаминация вызывает `rooms.track` для всех живых до movement. `[SOURCE_ANALYSIS]` `crates/sl-game/src/zones.rs:30,32,162-230`, `session/decontamination.rs:166-181`, `session/facility.rs:72-76` | `[ESTIMATED]` до 2 raycast на игрока на подсистему в шахтах/вне сетки | `[NOT_MEASURED]` |
| 6 | Per-frame sort/dedup и временные `Vec` | `sync_door_physics` собирает/сортирует/дедуплицирует id; `overlap_sphere` и `sphere_cast_all` создают `Vec` и сортируют; `set_group_progress` создаёт `moved: Vec<...>`. `[SOURCE_ANALYSIS]` `crates/sl-game/src/session.rs:1225-1227`, `crates/sl-physics/src/lib.rs:984,1506,1777-1782`, `12-allocations-copies.md:37,42` | `[SOURCE_ANALYSIS]` на gameplay-тик / на Changed group / на запрос | `[NOT_MEASURED]` |
| 7 | Стартовый `rebuild_dynamic()` | Каждый `add_body` пересобирает весь `dynamic`; `finish()` добавляет тела последовательно. `[SOURCE_ANALYSIS]` `crates/sl-physics/src/lib.rs:706-729,786-811`, `data.rs:638-648`, `crates/slrusted/src/main.rs:197-250` | `[ESTIMATED]` квадратично от числа тел на старте; в геймплее — событийно | `[NOT_MEASURED]` |
| 8 | Rapier narrow-phase мелочи | `overlap_sphere` вызывает `project_point` для каждой части тела; `item_intersects_box` идёт мимо broad phase; contact hooks и CCD гранат добавляют работу на манифолдах. `[SOURCE_ANALYSIS]` `crates/sl-physics/src/dynamics.rs:938-962,1017-1063,759-830`, `dynamics/geometry.rs:160-183`, `dynamics/contacts.rs:11-30` | `[SOURCE_ANALYSIS]` на HE/throwable/contakt; `[ESTIMATED]` рост с числом активных тел | `[NOT_MEASURED]` |
| 9 | Тяжёлый `sphere_triangle` | Для каждой посещённой грани: closest point, сдвинутая грань и три edge capsule; box — 12 треугольников. `[SOURCE_ANALYSIS]` `crates/sl-physics/src/lib.rs:378-455,1510-1597` | `[ESTIMATED]` множитель к каждой swept-запросу | `[NOT_MEASURED]` |

`[SOURCE_ANALYSIS]` `PhysicsWorld::clone` копирует BVH и меши, но пересоздаёт Rapier-мир через
`..Default::default()`, поэтому scratch-аллокации создаются заново (`crates/sl-physics/src/lib.rs:459-475`,
`crates/sl-physics/src/dynamics.rs:199-233`). По данным `06-physics.md:243-247`, клон используется
в тестах; в проде это не hot path.

`[SOURCE_ANALYSIS]` `check_sphere` уже написан через callback без `Vec`
(`crates/sl-physics/src/lib.rs:1455-1461`), а `Dynamics::advance` принимает caller-owned буфер и
делает `clear()` (`crates/sl-physics/src/dynamics.rs:1068-1069`) — это рабочие примеры для
будущих callback/scratch-вариантов.

---

## 8. Event-driven против fixed timestep

`[SOURCE_ANALYSIS]` Fixed-timestep в физике есть: gameplay-тик гейтится `gameplay_due`, Rapier идёт
своим `fixed_step` и лимитом в 4 шага, auth имеет собственный `FIXED_DELTA_TIME = 0.02`
(`crates/sl-game/src/idle.rs:166-181`; `crates/sl-physics/src/dynamics.rs:236-237,1068-1096`;
`crates/slrusted/src/main.rs:3511-3514`).

`[SOURCE_ANALYSIS]` Event-driven-часть уже есть внутри Rapier: `advance` выходит рано, когда нет
пикапов и грязных/активных dynamic-тел; спящие тела не перебираются в следующем кадре; wake-up
происходит через contact pairs при изменении групп, панелей, удалении камеры и импульсах
(`crates/sl-physics/src/dynamics.rs:612-635,688-709,408-435,977-1007,1068-1076,1148-1163`).

`[SOURCE_ANALYSIS]` Event-driven-часть есть и на уровне состояния: `door_states`, `locker_states`,
`chamber_states` сравниваются через `insert`, и неизмененные группы не трогают physics
(`crates/sl-game/src/session.rs:1170-1185,1191-1207,1221-1257,1055-1067`).

`[SOURCE_ANALYSIS]` При этом query-работа остаётся fixed-tick: `update_movement`, hitreg, zone
fallback, flyby и decontamination вызываются на каждом gameplay-тике или на каждое событие выстрела
внутри него (`crates/sl-game/src/session.rs:4831-4854,4781-4783`;
`crates/sl-game/src/session/hitreg.rs:363-385,606-614`).

`[SOURCE_ANALYSIS]` Некоторые системы меняются только по дедлайну/изменению: round — 1 Hz
(`crates/sl-game/src/round.rs:80-84` по `03-gameplay-systems.md:65`), generator sync — change-only,
`reserve_last_sent` в firearms фильтрует отправку (`03-gameplay-systems.md:88,104`). Это не
отменяет физические запросы, но задаёт паттерн для будущих кэшей.

`[ESTIMATED]` Наиболее безопасные event-driven-кандидаты для physics: кэш `room_at/zone_at` по
waypoint'у на кадр, отложенный `sync_door_physics` только по фактически изменённым id, инкрементальный
broad phase для `dynamic` вместо полного пересбора, scratch/callback API вместо `Vec` + sort.
Все они меняют частоту работы, но требуют сохранения порядка barrier door/locker/chopper →
movement → hitbox motion (`10-dependencies.md:121,132-134`).

`[NOT_MEASURED]` Доля работы, которую реально удаётся перенести с fixed tick на события, не
измерена. Перенос zone tracking в parallel worker без заморозки позиций/physics даст зону
предыдущего кадра (`10-dependencies.md:162-163`).

---

## 9. План измерений — только заглушки

`[NOT_MEASURED]` Ни один из placeholder'ов ниже не заполнен. Значения нужно получить в отдельном
прогоне, не в этом аудите.

| Эксперимент | Что считать (placeholder) | Для чего | Метка |
|---|---|---|---|
| Opt-in counters в `Dynamics::advance` | `<TBD: steps/tick histogram>`, `<TBD: early-out count>`, `<TBD: awake bodies>`, `<TBD: sleep transitions>`, `<TBD: collision_detection_time>`, `<TBD: solver_time>` | Отделить fixed-step work от query work; разделить detection и solver. | `[NOT_MEASURED]` |
| Instrument query path | `<TBD: raycast/tick>`, `<TBD: sphere_cast/tick>`, `<TBD: sphere_cast_all/tick>`, `<TBD: overlap_sphere/tick>`, `<TBD: dynamic instances visited/query>`, `<TBD: static leaves visited/query>`, `<TBD: sphere_triangle calls/query>` | Проверить гипотезу п. 7 №1 и №9 до введения broad phase. | `[NOT_MEASURED]` |
| Per-player movement | `<TBD: sphere_cast/player/tick>`, `<TBD: p50/p95/p99 us per sweep>`, `<TBD: players in sample>` | Проверить оценку 6–9 cast/player/tick. | `[NOT_MEASURED]` |
| Moving geometry | `<TBD: set_group_progress/tick>`, `<TBD: wake-ups/tick>`, `<TBD: set_body_pose/tick>`, `<TBD: rebuild_dynamic events/tick>`, `<TBD: door/locker ids sorted/tick>` | Проверить двойную синхронизацию и sort/dedup. | `[NOT_MEASURED]` |
| Hitboxes и зоны | `<TBD: hitbox colliders per model>`, `<TBD: flyby samples/event>`, `<TBD: overlap_sphere calls/event>`, `<TBD: zone raycasts/tick>`, `<TBD: room_at grid hits vs fallbacks>` | Решить, нужен ли poses-BVH и per-frame zone cache. | `[NOT_MEASURED]` |
| Аллокации | `<TBD: Vec allocations/tick>`, `<TBD: bytes/tick>`, `<TBD: sort calls/tick>` | Подтвердить или опровергнуть строки `12-allocations-copies.md:37,42`. | `[NOT_MEASURED]` |
| Сравнение конфигураций | `<TBD: baseline p50/p95/p99>`, `<TBD: candidate p50/p95/p99>`, `<TBD: seed>`, `<TBD: player count>`, `<TBD: pickup count>` | Один и тот же seed и сценарий до/после изменения; только после первых измерений. | `[NOT_MEASURED]` |

`[SOURCE_ANALYSIS]` Готовые точки для instrumentation уже есть: `enable_profiling` /
`last_step_costs` (`crates/sl-physics/src/dynamics.rs:1209-1219`), счётчики загрузки
(`crates/slrusted/src/main.rs:229-245`) и `Probe::GameTick` в метриках
(`crates/slrusted/src/main.rs:3647-3648`).

`[SOURCE_ANALYSIS]` Синтетический `physics_bench` описан в
`docs/physics-benchmark.md:19-40` и не моделирует реальных игроков, transport и hitreg; его
результаты нельзя подменять профиль реального матча.

`[NOT_MEASURED]` Порядок действий: сначала заполнить строку counters в `advance` и query path;
затем — moving geometry и hitboxes/зоны; только после этого обсуждать `parallel` и структурные
изменения. `[ESTIMATED]` `parallel` меняет детерминизм и требует oracle-валидации.
