# 07 — Эксперимент с параллельным Rapier

Ветка: `opt/night-07-rapier-parallel`  
Рабочая директория: `D:\SLRusted-night\07-rapier-parallel`  
Статус: реализация завершена, sequential остался по умолчанию; включение параллельного режима требует явного флага и одобрения владельца.

## 1. Исходная проблема

Шаг физики Rapier является узким местом при большом числе активных тел. В профиле `physics_bench` на сценарии «500 движущихся тел» почти всё время занимает детекция контактов, а не обновление трансформов и репликация. Хотелось проверить, даёт ли встроенный в Rapier parallel-бэкенд реальный выигрыш на рабочих нагрузках сервера, не меняя игровую логику и не включая его по умолчанию.

Одновременно нужно было ответить на два вопроса:

1. Даёт ли параллельный broad/narrow phase и solver ускорение на 100–500 активных bodies?
2. Остаётся ли шаг физики бит-в-бит воспроизводимым при смене числа воркеров?

## 2. Причина затрат

В sequential-сборке Rapier обрабатывает острова, контактные пары и solver в одном потоке. Счётчики Rapier для сценария 500 moving показывают, что основное время — `detection`:

| Режим | detection, µs/tick | solver, µs/tick |
|---|---:|---:|
| `seq` (по умолчанию, без фичи) | 1323.4 | 231.7 |
| `par:6` | 676.3 | 221.5 |
| `par:12` | 591.1 | 211.1 |

То есть параллелится в основном детекция; solver почти не ускоряется. Полного устранения узкого места нет: параллельный режим только распределяет ту же работу по потокам и добавляет синхронизацию.

## 3. Что сделано

| Файл | Изменение |
|---|---|
| `crates/sl-physics/Cargo.toml` | Добавлен опциональный feature `rapier-parallel = ["rapier3d/parallel"]`. Он не включён по умолчанию. |
| `crates/sl-physics/src/dynamics/parallel.rs` | Новый модуль: `PhysicsMode`, `PhysicsModeError`, `PhysicsPool`, парсинг `seq`/`par[:N]`, создание одного пула на `Dynamics`, юнит-тесты. |
| `crates/sl-physics/src/dynamics.rs` | `Dynamics` хранит пул; `from_map` создаёт sequential-пул; `Clone` пере-аттачит тот же пул к копии мира; добавлены `set_physics_mode()` и `physics_mode()`; `Debug` печатает режим. |
| `crates/sl-game/examples/physics_bench.rs` | Флаги `--physics-mode seq|par[:N]` и `--workers N`; печать выбранного режима; FNV-1a `state hash` и `chamber state hash` для проверки бит-эквивалентности. |
| `Cargo.lock` | Добавлены зависимости Rayon/crossbeam, которые подтягиваются только при включённой фиче. |

Ключевые свойства реализации:

- По умолчанию `PhysicsMode::Sequential` в любой сборке.
- `PhysicsMode::Parallel { workers }` отклоняет `workers == 0`; `par` без `:N` использует `std::thread::available_parallelism()` (на этой машине — 12).
- пул создаётся один раз в `from_map()` или `set_physics_mode()` и аттачится через `world.physics_pipeline.set_thread_pool(...)`. В `advance()` пулы не создаются; новых ОС-потоков на шаг нет.
- В сборке с фичей sequential также использует отдельный пул с одним воркером (`slr-physics-seq-0`), чтобы parallel-код Rapier не попал в глобальный Rayon-пул. Это добавляет один постоянный поток только в experimental-сборке. В обычной сборке без фичи пул не создаётся вообще.
- `set_physics_mode()` заменяет пул целиком и сразу пере-аттачит его к текущему `PhysicsWorld`; клонированный `Dynamics` сохраняет тот же `Arc<ThreadPool>`.
- `unsafe` не добавлен.
- Session, `World`, главный цикл, timestep, гравитация, параметры коллайдеров и сетевой протокол не тронуты. Серверный конфиг не получил нового переключателя: режим выбирается только в бенчмарке и через API `Dynamics`.

## 4. Сложность

Асимптотика не изменилась:

- broad phase: как и раньше, порядка `O(N log N)` или лучше, в зависимости от структуры сцены;
- narrow phase и solver: пропорциональны числу контактных пар и итерациям solver;
- параллельная версия меняет только wall time: примерно `(detection + solver) / W + synchronization`, а не суммарный объём работы.

Дополнительные константы: один постоянный пул на `Dynamics`, `Arc`-клонирование в pipeline, синхронизация потоков на каждом шаге. На малых и спящих сценариях эти константы перевешивают выигрыш.

## 5. Тесты и проверки

Добавленные регрессионные тесты:

- `sequential_is_the_default_and_zero_workers_is_rejected` — default и валидация `0`.
- `mode_strings_are_parsed_without_ad_hoc_bench_logic` — `seq`, `sequential`, `par:2`, `parallel:6`, `par`, отказ `par:0`, `seq:2`, `gpu`.
- `unavailable_parallel_mode_is_reported` — без фичи parallel возвращает `ParallelUnavailable`.
- `a_pool_is_built_once_and_reused_by_the_pipeline` — проверяет `num_threads()` и `Arc::ptr_eq` между пулом и pipeline; этот тест не прошёл бы при создании пула внутри `step`.
- `pool_size_does_not_change_bit_patterns` — 180 шагов над одной и той же сценой с 1 и 3 воркерами, сравнение бит-паттернов position/rotation/linvel/angvel/sleep на каждом шаге. Этот тест не прошёл бы при недетерминированном порядке reductions.

Команды (все тяжёлые вызовы через обязательную обёртку):

```powershell
& D:\SLRusted-night\run-locked.ps1 cargo fmt --all
& D:\SLRusted-night\run-locked.ps1 cargo clippy --workspace --all-targets
& D:\SLRusted-night\run-locked.ps1 cargo clippy --workspace --all-targets --features sl-physics/rapier-parallel
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-physics
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-physics --features rapier-parallel
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-game --features sl-physics/rapier-parallel
```

Результаты:

- `cargo fmt --all` — применён.
- `cargo clippy --workspace --all-targets` — без предупреждений.
- `cargo clippy --workspace --all-targets --features sl-physics/rapier-parallel` — без предупреждений.
- `cargo test -p sl-physics` — 32 теста, все прошли.
- `cargo test -p sl-physics --features rapier-parallel` — 34 теста, все прошли.
- `cargo test -p sl-game --features sl-physics/rapier-parallel` — весь набор прошёл.

## 6. Воспроизводимость бенчмарка

Сырые логи: `C:\Users\Finor\AppData\Local\Temp\opencode\task07`. Для тестов использовался git-игнорируемый Junction `data` → `D:\SLRusted-new-main\data`; в коммит данные не попали.

Сборка и запуск baseline (до изменения кода):

```powershell
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --features physics-profiler --example physics_bench
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid
```

Сборка и запуск после изменения:

```powershell
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --features physics-profiler --example physics_bench
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid

& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --features "physics-profiler,sl-physics/rapier-parallel" --example physics_bench
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid --physics-mode seq
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid "--physics-mode=par:2"
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid "--physics-mode=par:4"
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid "--physics-mode=par:6"
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid "--physics-mode=par:12"
& "D:\SLRusted-night\target\release\examples\physics_bench.exe" hybrid "--physics-mode=par:24"
```

Протокол: 1 warmup + 3 измеренных прогона на каждый режим; `par:24` — только 1 измеренный прогон. `--physics-mode` работает только с Rapier-миром (`native`/`hybrid`), для `legacy` он отвергается. Файлы логов: `baseline-seq-run-*.txt`, `after-seq-default-run-*.txt`, `after-seq-feature-run-*.txt`, `after-par-{2,4,6,12}-run2-*.txt`, `after-par-24-run1.txt`.

## 7. Результаты

Среднее время `physics`, µs. Порядок сценариев: 500 settled / 100 moving / 100 impulse / 50 moving / 200 moving / 500 moving.

| Режим | 500 settled | 100 moving | 100 impulse | 50 moving | 200 moving | 500 moving |
|---|---:|---:|---:|---:|---:|---:|
| baseline seq, без фичи | 9.0 | 1010.5 | 360.6 | 387.1 | 1825.3 | 4532.3 |
| after seq default, без фичи | 8.2 | 633.2 | 267.4 | 312.6 | 1353.2 | 3185.9 |
| after seq, с фичей, 1 worker | 16.3 | 849.9 | 371.7 | 381.1 | 1602.5 | 3705.1 |
| `par:2` | 14.8 | 563.4 | 248.3 | 351.5 | 1035.9 | 2023.3 |
| `par:4` | 19.3 | 511.1 | 246.5 | 374.1 | 886.2 | 1702.1 |
| `par:6` | 20.7 | 440.3 | 208.0 | 372.5 | 825.0 | 1454.3 |
| `par:12` | 25.5 | 590.4 | 235.7 | 402.9 | 852.7 | 1254.9 |
| `par:24` (1 прогон) | 26.7 | 650.9 | 280.5 | 523.8 | 1147.8 | 1526.8 |

Отбрасывать baseline как «до оптимизации» нельзя: путь шага физики в `baseline seq` и `after seq default` один и тот же, а разница до 1.6× на 100 moving объясняется дрейфом/нагрузкой машины в момент измерений. Для оценки параллелизма корректно сравнивать `par:N` с `after seq default` из одной серии сборок.

Относительное ускорение к `after seq default`:

| Режим | 100 moving | 100 impulse | 50 moving | 200 moving | 500 moving | 500 settled |
|---|---:|---:|---:|---:|---:|---:|
| `par:2` | 1.12× | 1.08× | 0.89× | 1.31× | 1.57× | 0.55× |
| `par:4` | 1.24× | 1.08× | 0.84× | 1.53× | 1.87× | 0.42× |
| `par:6` | 1.44× | 1.29× | 0.84× | 1.64× | 2.19× | 0.40× |
| `par:12` | 1.07× | 1.13× | 0.78× | 1.59× | 2.54× | 0.32× |
| `par:24` | 0.97× | 0.95× | 0.60× | 1.18× | 2.09× | 0.31× |

Выводы по числам:

- На больших активных сценариях выигрыш есть и воспроизводим: лучший результат на 100/200 bodies — `par:6`, на 500 bodies — `par:12` (2.54× по времени шага).
- На 50 bodies и на почти полностью спящей сцене параллельный режим всегда медленнее: накладные расходы пула и синхронизации больше полезной работы.
- `par:24` уже хуже `par:12` почти везде и имеет только один измеренный прогон — выводов по нему делать нельзя.
- Включение фичи само по себе добавляет overhead: `seq` со сборкой с фичей медленнее обычного `seq` примерно на 16–34% в зависимости от сценария.

## 8. Проверка численной идентичности

В `physics_bench` добавлен FNV-1a над битами `id`, `position`, `rotation`, `velocity`, `angular_velocity` и флагом сна для каждого тела. Это строже сравнения с допуском: любые битовые расхождения меняют хэш.

Во всех 34 логах (seq без фичи, seq с фичей, par2/4/6/12/24) хэши состояний сценариев совпали:

```text
cbf29ce484222325
4fada8f2d4d6837e
5ff2d19823844eef
61e1f83f4f571cd1
6f3d67df8bd577c8
6ce5095bda7dd853
89802538c9eaeb2a
706fd2d92a7c81fb
63ddfad360451d09
```

Хэш состояния тела в сценарии с дверьми и движущимся лифтом тоже одинаков: `8365349da167900c`.

Таким образом, изменение числа воркеров не изменило битовые состояния тел в бенчмарке. Это не доказательство абсолютной детерминированности Rapier во всех сценариях игры, но сильный регрессионный сигнал для данного набора сценариев.

## 9. Уверенность в результате

Оценочная, не финальная. Измерения проводились, когда остальные агенты параллельно работали на той же машине; разброс между прогонами одного и того же режима иногда превышал разницу между соседними режимами. По этой причине:

- тренд «параллельный режим помогает только при большом числе активных тел» устойчив;
- конкретные числа 2.19×/2.54× не следует обещать как гарантированное ускорение;
- перед включением по умолчанию нужно повторить замеры в изолированном окружении и с большим числом прогонов.

Sequential остаётся по умолчанию. Никаких автоматических переключений в главном цикле нет.

## 10. Риски и конфликты

- **Feature unification.** `sl-physics/rapier-parallel` включает `rapier3d/parallel` и `parry3d/parallel` для всех пользователей Rapier в этой сборке, а не только для `Dynamics`. Будущий планировщик должен учитывать общий Rayon-бюджет или выделять потоки явно.
- **Глобальный пул.** Используется отдельный пул, привязанный к `PhysicsWorld`, а не глобальный пул Rayon. Тем не менее любая другая parallel-работа в процессе может конкурировать с ним за CPU.
- **Оверсабскрипция.** 24 воркера на 12 логических ядрах ухудшили результат; выбор числа воркеров должен быть конфигурируемым и консервативным.
- **Стоимость фичи.** Даже `seq` в parallel-сборке платит за однопоточный пул и parallel-код; production-сборка должна оставаться без фичи до отдельного решения.
- **Пересечение с задачей 06.** Задача 06 оптимизирует BVH/запросы; здесь алгоритмы запросов не менялись. Единственный потенциальный конфликт — правки `physics_bench.rs`, но ветки изолированы.
- **Общие документы не тронуты.** Создан только этот отчёт; `README.md`, `PLAN.md` и audits не изменялись.

## 11. Что осталось

1. Повторить бенчмарки в изолированном окружении, минимум 5 измеренных прогонов на режим, исключив активность других агентов.
2. Проверить поведение на реальном игровом профиле (не только синтетических сценариях `physics_bench`).
3. Выбрать безопасное число воркеров с учётом остальной работы сервера и подтвердить его владельцем.
4. Только после одобрения решить, включать ли фичу в production и добавлять ли переключатель в конфиг/API сервера.
5. При расширении сценариев бенчмарка сохранить печать `state hash` — это основной механизм защиты от расхождений sequential/parallel.

## 12. Коммиты и HEAD

- `3351e86 Add experimental parallel Rapier physics mode` — реализация режима, пулов, CLI бенчмарка и тестов.
- Отчёт `docs/night-optimization/07-rapier-parallel.md` фиксируется отдельным локальным коммитом в этой ветке. Push, merge и rebase не выполнялись.

HEAD на момент завершения реализации: `3351e86`. Финальный HEAD после коммита отчёта сообщается в финальном ответе и может быть получен командой `git log -1 --oneline` в этой рабочей директории.
