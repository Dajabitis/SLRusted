# SLRusted: дорожная карта оптимизации

**Статус:** проект. Ни одна из оптимизаций не применена к production-коду. Реализация начинается
только после утверждения результатов аудита владельцем. Эффекты описаны качественно; все числа
должны быть получены измерениями по протоколу `benchmark-baseline.md`.

Снимок: `integration/qa-round2-slforge` @ `5681b75e` (статический анализ выполнялся на `7b7b7ac`;
Rust-код между ними не менялся).

---

## Принципы приоритизации

1. Приоритет определяется измеренными данными; сейчас их нет, поэтому ниже — **логический**
   порядок на основе `SOURCE_ANALYSIS` и `ESTIMATED`, который обязан быть пересмотрен после фазы 0.
2. Сначала убрать бесполезную работу, потом распараллеливать. Параллелизм не заменяет сокращение
   общего объёма вычислений.
3. Любое изменение частоты/порядка проходит oracle-сравнение с 14.2.9 и проверку клиентом.
4. Не трогать wire-протокол, PhysX/Unity-совместимость, SLForge-контракт и порядок зависимых операций.
5. Каждая фаза имеет отдельный коммит(ы) и отдельный критерий приёмки.

---

## Фаза 0 — Instrumentation и воспроизводимый baseline

**Цель:** получить цифры, не изменив игровую семантику.

| Задача | Код/точка | Потенциальный эффект | Как измерить |
|---|---|---|---|
| Включить существующие `Probe` метрики в тестовом конфиге | `crates/slrusted/src/main.rs:2573, 3376, 3379, 3455, 3648`; `sl-metrics` | Нет на gameplay; накладные расходы отдельно | CPU sampling + comparison с `metrics.enabled=false` |
| Включить `physics-profiler` в отдельной сборке | `crates/sl-physics/Cargo.toml:17` | Нет на gameplay | Время шага/запросов Rapier |
| Добавить scopes в `update_with_doors`, `entity_states`, `deal_damage`, `poll_receive` (отключаемо) | `session.rs:4708-4900`, `world.rs:310-347`, `session.rs:6495-6751`, `driver.rs:87-115` | Нет на gameplay | ETW/WPR или tracing-спаны |
| Per-plugin/per-phase тайминги SLForge и alloc-счётчики CLR | `production.rs:295-329`, `PluginManager.cs:146-165`, `EntryPoint.cs:278-286` | Нет на gameplay | dotnet-trace/EventPipe, GC counters |
| Зафиксировать окружение и HEAD | `benchmark-baseline.md` | — | Протокол прогонов |

**Критерии приёмки:** минимум 3 прогретых прогона на каждом сценарии; разница между
`instrumentation on/off` задокументирована; ни одного изменения в игровом поведении; raw-данные
в `docs/performance-audit/raw/` (крупные дампы не коммитить).

---

## Фаза 1 — Устранение бесполезной работы (на месте, без concurrency)

**Цель:** сократить общий объём работы до распараллеливания.

| # | Изменение | Точки кода | Потенциальный эффект (ESTIMATED) | Измерение | Риск совместимости |
|---:|---|---|---|---|---|
| 1.1 | Dirty/observer-set кэш для `entity_states`: не обходить чистые объекты и не клонить payload для каждого conn | `sl-net/src/world.rs:310-347` | Меньше сериализации и копий при большом числе объектов/игроков | метрика `NetSend`, bytes/sec, alloc | Высокий: dirty bit и порядок SyncVar; oracle-дампы |
| 1.2 | Переиспользование `components_mut()` и writer-ов, убрать `Vec<&mut dyn Component>` на тик | `world.rs:56-61`, `315-323` | Меньше аллокаций | alloc/sec, heap snapshot | Средний |
| 1.3 | Инкрементальные `firearm_contexts` вместо полной пересборки | `session.rs:4800-4806` | Меньше CPU/alloc за тик | `GameTick` scope | Средний: порядок контекстов |
| 1.4 | Не сортировать игроков/не строить `serde_json` без изменений | `session/movement.rs:313-317, 371-394` | Меньше CPU/alloc | `GameTick` scope | Высокий: формат SSS/InvSyncVar |
| 1.5 | Вынести `fs::metadata` конфигов из hot path на таймер/watcher | `main.rs:624-637, 2480-2485` | Меньше syscalls | syscalls/tick | Низкий: сохранить debounce 400 мс |
| 1.6 | locations `Vec` в `viewers()`/`targets()`, door-sync sort/dedup только при изменении | `session.rs:5728-5768`, `1225-1227` | Меньше alloc/CPU | alloc/sec | Средний |
| 1.7 | Быстрый путь для пустого `EventBus` в `deal_damage` | `sl-plugin-api/src/lib.rs:150-158`, `session.rs:6643-6649` | Меньше lookup на урон | `GameTick`/damage scope | Низкий: event-порядок не меняется |
| 1.8 | Кэш зон с инвалидацией по teleport/door/room change вместо raycast-фолбэков | `zones.rs:162-229`, `session/decontamination.rs:166-181` | Меньше запросов | query count | Высокий: zone-логика 14.2.9 |
| 1.9 | Deadline scheduler для таймеров вместо опроса каждого тика | `session.rs:4765-4782`, `main.rs:3515-3514` | Меньше пустых проверок | timer callbacks/tick | Средний: порядок истечений |

**Критерии приёмки:** p50/p95/p99 тика не хуже baseline; oracle-дампы совпадают; клиентские тесты
(проверяемые владельцем) не выявляют новых расхождений; ни один wire-байт не изменился без нужды.

---

## Фаза 2 — Разделение состояния и snapshot

**Цель:** подготовить данные к параллелизму, не вводя его.

| Изменение | Точки кода | Эффект | Измерение | Риск |
|---|---|---|---|---|
| Per-system outbox вместо прямых мутаций `MirrorServer` | `sl-net/src/server.rs:140-166`, `session.rs:6643-6664` | Снимает `&mut server` с dispatch | lock/contention counters | Низкий при сохранении порядка flush |
| Immutable snapshot/bindings игрового состояния на фазу | `session.rs:338-656`, `sl-net/src/world.rs` | Основа для read-only задач | copy volume | Высокий: избыточные копии могут съесть выигрыш |
| Вынести `EventBus` из `MirrorServer` в отдельного владельца | `sl-net/src/server.rs:150, 197-199` | Позволяет dispatch без `&mut server` | — | Средний: совместимость API |
| Ввести epoch-счётчики для PhysicsWorld и net_id | `session.rs:976-990`, `slforge.rs:272-276` | Безопасные read-only queries | stale-read counter | Средний |

**Критерии приёмки:** детерминированные результаты при том же вводе; отсутствие лишних копий
в profiler; все тесты порядка проходят.

---

## Фаза 3 — Worker pool + adaptive scheduler

**Цель:** использовать доступные ядра без закрепления подсистем.

| Шаг | Детали | Как измерить | Критерии |
|---|---|---|---|
| Постоянный pool от `available_parallelism` | учесть quota/SMT/hybrid; запас для сети/CLR | thread count, CPU time суммы потоков | нет thread churn за тик |
| Work-stealing + DAG по read/writeset | только P1-задачи из `system-dependencies.md` | queue depth, task duration, critical path | no starvation/deadlock |
| Адаптивный контроллер | EMA, hysteresis, cooldown, режимы Auto/Manual/SingleThread |switch count, p99 | режимы не колеблются |
| Защита от oversubscription | лимит worker'ов, приоритет обязательных задач | CPU utilization, total CPU time | optional work урезается первым |

**Критерии приёмки:** p99 тика не хуже SingleThread на том же сценарии; 1/10/20 игроков —
детерминированный результат; total CPU time не вырос из-за sync-overnhead; CLR и сеть не голодают.

---

## Фаза 4 — Multi-Rate runtime

**Цель:** разные частоты при одной временной шкале.

- Сначала **только** то, что не влияет на физику/hitreg: таймеры, cosmetics, метрики, voice,
  генераторы (см. `multirate-runtime-design.md`).
- Затем — осторожное повышение частоты movement/shooting с сохранением barriers и oracle-сравнением.
- 255 TPS остаётся исследовательской целью; не внедрять как обязательный режим.

**Критерии приёмки:** фиксированный timestep физики в раунде не меняется; нет stale colliders;
все wire-сообщения валидны для 14.2.9; p95/p99 не ухудшаются.

---

## Фаза 5 — SLForge threading contract

**Цель:** безопасный Parallel/Background без ломки Sequential.

- Thread checks на всех путях CLR→Rust (`Services.cs`, `Game.cs`, `production.rs`).
- `EventContext` prepare/dispatch/commit для BeforeDamage; proposals вместо прямой мутации.
- depth counter, epoch unload, bump object generation, исправить retry `status == 3`.
- Обновить README.md: убрать обещание таймаута `BeforeDamage`.

**Критерии приёмки:** фоновый плагин не может изменить игровой мир вне safe point; вложенные
events не создают stale health/role; все существующие SLForge-тесты проходят.

---

## Фаза 6 — Production validation

- Soak-прогоны 1/10/20/50 игроков с SLForge on/off, с метриками и без.
- Сравнение с Unity 14.2.9 только при сопоставимом окружении и нагрузке.
- Документирование фактического HEAD и всех чисел.

**Критерии приёмки:** отсутствие роста RSS/очередей, стабильный p99, воспроизводимые команды
и raw-данные; превосходство над Unity заявляется только при наличии сопоставимых измерений.

---

## Что делать НЕ надо

- Не создавать ECS без обоснования и отдельную копию мира для worker'ов.
- Не ставить `Mutex<Session>` и не обходить заимствования через unsafe.
- Не закреплять системы за конкретными ядрами.
- Не начинать перенос AnacondaFullRP и других крупных плагинов в рамках audits.
- Не смешивать эту работу с ветками `main` и `integration/qa-round2-slforge`.
