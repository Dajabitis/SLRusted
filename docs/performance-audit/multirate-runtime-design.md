# SLRusted — proposal: multirate runtime

**Статус: PROPOSAL.** Это проект организации времени и частот, а не отчёт о проделанной работе.
Репозиторий читался в режиме read-only; сборки, тесты, сервер, нагрузочные прогоны, измерения и
остановка процессов не выполнялись. Все числа ниже либо константы/значения из исходников, либо
помечены `NOT_MEASURED`. Никаких новых «оптимальных» частот не вводится.

Источники: аудиты `01-entry-mainloop.md`, `02-session.md`, `03-gameplay-systems.md`,
`04-network-mirror.md`, `06-physics.md`, `10-dependencies.md`. Пути `file:line` ниже — от корня
`D:\SLRusted-new-main`.

Обозначения достоверности:

- `SOURCE_ANALYSIS` — факт прочитан в коде, указан `file:line`.
- `ESTIMATED` — логический вывод из структуры кода, не измерение.
- `NOT_MEASURED` — фактическая частота/стоимость не измерялась.
- `VERIFY_ORACLE` / `VERIFY_CLIENT` — пункт требует сверки с дампами оригинального сервера
  (`tools/oracle-plugin`) или с реальным клиентом 14.2.9 до изменения поведения.

**255 TPS в этом документе — только исследовательская цель для планировщика.**
Это **не требование**, не цель приёмки и **не доказанная** достигаемая или полезная частота.
Предлагаемая архитектура не предполагает, что какой-либо игровой механизм работает 255 раз в секунду.

---

## 1. Текущие частоты и источники времени

`SOURCE_ANALYSIS`, все строки таблицы. «Эффективная частота» везде `NOT_MEASURED`: аудит
читал код, но не запускал сервер и не снимал профиль.

| Механизм | Что задано в коде | Evidence | Эффективная частота |
|---|---|---|---|
| Main loop wake-up | `POLL_INTERVAL = 1ms` вне idle, `IDLE_POLL_INTERVAL = 20ms` в idle; `sleep` в конце итерации, то есть нижняя граница периода, а не тикрейт | `crates/slrusted/src/main.rs:78-79`, `3503-3507`, `3854-3858` | NOT_MEASURED: зависит от длины разбора датаграмм, event drain, gameplay и send |
| Gameplay gate | `gameplay_due`: интервал `1 / network.tickrate`; дефолт `tickrate = 60`; hot-reload через `idle.set_normal_tickrate` / `session.set_tickrate` | `crates/slrusted/src/main.rs:3515`, `3518-3544`, `744`, `789`, `2199`; `crates/sl-game/src/idle.rs:166-181`; `crates/sl-config/src/lib.rs:29-30`, `202` | NOT_MEASURED: гейт проверяется только на итерации цикла; пропущенные интервалы не догоняются |
| Idle gameplay gate | `idle_mode_tickrate` по умолчанию `1`, `-1` = без гейта; сон цикла 20ms | `crates/sl-game/src/idle.rs:166-181`; `crates/sl-config/src/lib.rs:351-360`; `crates/slrusted/src/main.rs:3503-3507`, `3854-3858` | ESTIMATED: при дефолте около одного gameplay-тика в секунду по `Instant`; NOT_MEASURED |
| Simulation clock | `SimulationClock::advance` умножает wall `dt` на `0.01`, если idle активен; `simulation_dt` идёт в doors/SCP-914/map и в `update_with_doors` | `crates/sl-game/src/idle.rs:27-33`, `88-92`; `crates/slrusted/src/main.rs:3394-3400`, `3516`, `3525-3542`; `crates/sl-game/src/session.rs:4708-4722`, `4831` | NOT_MEASURED; `server_info.tps` — EMA от `1 / simulation_dt`, то есть отображает масштабированное время (`main.rs:3519-3522`) |
| Auth fixed step | `FIXED_DELTA_TIME = 0.02` → номинально 50 шагов/с; цикл `while fixed_time + 0.02 <= now` без явного лимита догоняющих шагов | `crates/sl-game/src/auth.rs:42-43`, `230-271`; `crates/slrusted/src/main.rs:3511-3514` | NOT_MEASURED: число догоняющих шагов после длинного тика не измерялось |
| Mirror send tick | `send_rate = config.network.tickrate`; интервал `1 / send_rate`, время квантуется `(now / interval).trunc() * interval`; пропущенные tick не догоняются | `crates/slrusted/src/main.rs:2137-2141`, `790`; `crates/sl-net/src/server.rs:542-551`; `crates/sl-net/src/driver.rs:117-124` | NOT_MEASURED: в idle сон 20ms ограничивает опрос сети; при `send_rate > 50` фактический send tick может быть реже конфигурации |
| Позиции игроков | `send_rate = 1 / tickrate.clamp(10, 60)`; рассылка только когда `send_cooldown >= send_rate` | `crates/sl-game/src/session.rs:3492-3495`, `4904-4943` | NOT_MEASURED: зависимость от gameplay gate и от length/event нагрузки |
| Rapier step | `Dynamics::advance(simulation_dt)` вызывается из gameplay-тика; шаг ин теграции — `fixed_step` из данных (`data.dynamics.fixed_step`), валидируется конечным и `(0, 1]`; `MAX_STEPS_PER_UPDATE = 4`, есть early-out | `crates/sl-game/src/session.rs:4831`, `1150-1168`; `crates/sl-physics/src/dynamics.rs:237`, `246-284`, `1070-1096`; `crates/sl-physics/src/data.rs:127` | NOT_MEASURED: фактическое число шагов за gameplay-тик и вклад в кадр не замерены |
| Round timer | `next_tick = now + 1.0`, события только при изменении | `crates/sl-game/src/round.rs:74-125`, `80-84` | NOT_MEASURED: проверяется на gameplay-тике |
| Config watcher | `fs::metadata` для TOML-файлов на каждой итерации цикла, debounce 400ms | `crates/slrusted/src/main.rs:2480-2485`; `crates/sl-config/src/reload.rs:22-24`, `207-245` | NOT_MEASURED |

Ключевое наблюдение (`SOURCE_ANALYSIS`, аудит 01 §4): в коде сосуществуют сетевой monotonic
(`NetDriver::now`), транспортный `Instant`, масштабируемое время симуляции и UTC для логов/банов.
Они не должны «усредняться»: транспорт, дедлайны и симуляция читают разные часы.

---

## 2. Предлагаемая модель: одна монотонная шкала, независимые частоты систем

### 2.1 Шкала и часы

Предлагается ввести **единый монотонный порядок работы** (scheduler epoch / sequence), не новый
физический источник времени. Назначение — упорядочить фазы и сделать частоты систем явными.
Семантика `dt` у каждой системы сохраняется:

- `T` — монотонные сетевые/стенные часы: `NetDriver::now()` и `Instant::now()` в транспорте;
  используются commands, rate-limit, transport timers, `restart_at`, Mirror `now`.
- `Σ` — время симуляции: `SimulationClock`, масштабируется `0.01` в idle; используется motors,
  эффектами и накопителем Rapier.
- UTC остаётся только для логов и банов.

Правило: `sleep` — подсказка планировщику, а не частота системы. Частота системы определяется её
интервалом/дедлайном/событием, а не числом итераций основного цикла.

### 2.2 Фазы фиксированного порядка

Метки `P0..P6` — порядковые фазы, не частоты. Порядок повторяет существующий barrel
(`10-dependencies.md` §2, §5) и не меняет read/write-барьеры.

1. `P0 — command/permission gate`: key updates, console/query, config reload, отложенные команды.
   Всё до `poll_receive`, как сейчас (`main.rs:2381-2551`).
2. `P1 — receive + event drain`: `poll_receive`, затем полный `mirror.poll_event()`; plugin/ SLForge
   game API только в существующих окнах (`main.rs:2577-3374`, `2623-2642`).
3. `P2 — replication barrier`: `poll_send` и `entity_states` по коммитированному snapshot
   (`main.rs:3377-3379`, `sl-net/src/world.rs:312-347`). После этого gameplay текущей итерации
   уходит только в следующий send tick.
4. `P3 — fixed/auth`: auth fixed substeps, с явной политикой догоняющих шагов как *предмет
   отдельного изменения*; по умолчанию сохранить текущую семантику `0.02` (`main.rs:3511-3514`).
5. `P4 — prepare`: `players.update`, `doors.update`, `update_scp914`, `update_map_with_simulation`,
   затем arrival collision world — жёсткий барьер (`main.rs:3518-3577`).
6. `P5 — gameplay step` с внутренним порядком `Session::update_with_doors`
   (`session.rs:4708-4900`): ранние системы (facility, эффекты, таймеры, поиски, генераторы) →
   `Dynamics::advance` → door/locker/chopper physics → firearms/hitreg → movement →
   `update_hitbox_motion` → late abilities/round/waves/CASSIE.
7. `P6 — post-tick`: `flush_door_ops_with`, второй проход door changed, FF/toy/request queues,
   админ-решения, логи (`main.rs:3578-3684`).

### 2.3 Подписки систем на шкалу

- `TM` — обработка по входящему сообщению/команде.
- `WF` — фиксированный gameplay step по существующему `1 / network.tickrate` (в idle — по
  `idle_mode_tickrate`).
- `FA` — auth fixed step `0.02`.
- `FP` — Rapier step из `data.dynamics.fixed_step` с текущим накопителем и лимитом 4.
- `SS` — Mirror send tick из `config.network.tickrate` с текущим квантованием.
- `D` — дедлайн из уже существующих полей (`effects.expires/ticks`, `Round.next_tick`,
  `Cassie.finish_time/next_time`, wave clocks, `Searches.active`, `Generators.last_update`,
  фазы decontamination/warhead).
- `C` — dirty/change-driven (SyncVar dirty bits, `sent`-дельты, `reserve_last_sent`,
  `door_states`, генераторы, radio/armor snapshots).

Ни одна подписка по умолчанию не указывает на `W_loop` напрямую: частота пробуждения цикла не
должна становиться частотой игры.

### 2.4 Команды в разрешённых фазах

- Валидация (`function_hash`, владелец `net_id`, length/range/finite, token bucket) остаётся в `P1`;
  `false` из handler по-прежнему означает disconnect (`server.rs:399-470`, `main.rs:3004-3313`).
- Мутации авторитетного состояния — только в `P0` (админ/конфиг до receive), `P5` (игровые
  действия) и `P6` (отложенные эффекты команд/flush).
- Запрещено применять команду во время сериализации snapshot в `P2`, во время `BeforeDamage`
  dispatch и в SLForge game API окне: raw pointers в `GameApiContext` и плоский
  `REENTRANT_EVENT_ONLY` не защищают от вложенного изменения (`02-session.md` §4.3, §6;
  `10-dependencies.md` §6.1). `VERIFY_ORACLE` для изменений семантики плагинов.

### 2.5 Event-driven и дедлайны

- Ввод (FPC, autosync/subroutine, voice, search request, interactions) обрабатывается в `P1`, затем
  кладётся в очереди с сохранением порядка прибытия; разрешение — в следующей разрешённой фазе.
- Дедлайны хранятся в одной структуре, ключ — уже существующее время соответствующей системы. Порядок
  тиков эффектов обязан остаться `sort_by_key(conn, count)` (`effects.rs:1158-1175`), потому что он
  влияет на урон/исцеление в одном кадре.
- Одноразовые действия (`SCP-079 action`, `pending_actions`, `take_finished()` CASSIE,
  `take_marshmallow_holsters`)running остаются event-driven; непрерывные процессы — фиксированными
  шагами.

### 2.6 Dirty tracking

Использовать уже существующие механизмы, не изобретать новую сериализацию:

- `SyncVars::set` выставляет бит только при реальном изменении байт
  (`mirror-proto/src/component.rs:59-67`, `87-104`);
- `ComponentState::is_dirty` требует и маски, и `sync_interval` (`component.rs:227-246`);
- `sent` / `position_entries` переиспользуются для дельт позиций (`session.rs:4904-4943`);
- `reserve_last_sent`, `door_states`, generator `sync_time`, wave `dirty` — change-only.
- Правило ellipse: dirty очищается только после успешной сериализации для всех ожидающих
  наблюдателей; нельзя терять дельты при `add_observer` (`world.rs:202-212`) и initial spawn
  (`component.rs:327-348`).

### 2.7 Управляемые sync points

| Барьер | Что фиксируется | Evidence |
|---|---|---|
| `B0` collision arrival | новый `PhysicsWorld` до любых запросов | `main.rs:3545-3577`, `session.rs:976-990` |
| `B1` chamber/poses | `pose_chambers` до sweeps | `session.rs:1040-1071`, `1068-1071` |
| `B2` zone snapshot | decontamination/warhead читают позиции **до** movement | `session.rs:4781-4783` vs `4853`; `session/decontamination.rs:166-181` |
| `B3` door/locker/chopper physics | панели твёрдые до movement/hitreg sweeps | `session.rs:4837-4853` |
| `B4` movement → hitbox motion → abilities | hitbox pose для выстрелов и способностей | `session.rs:4853-4854`, `4873-4882`, `session/hitreg.rs:105-140` |
| `B5` door ops flush | урон двери из firearms применяется после `update_with_doors`, в следующем collision snapshot | `session/hitreg.rs:671-679`, `main.rs:3637-3643`, `session/facility.rs:188-265` |
| `B6` effects advance → ticks | порядок expiry/holster/tick | `session.rs:4765-4782` |
| `B7` replication | snapshot для `poll_send` коммитируется до gameplay-мутаций | `main.rs:3377-3379`, `world.rs:312-347` |

---

## 3. Матрица систем

«Нужная частота» описана качественно (свежесть), без выдуманных чисел. `Риск` — качественный
риск рассинхрона с ванилью, не измеренная вероятность.

| Система | Сейчас | Нужная свежесть | Предлагаемая частота | Зависимости данных | Протокол | Event-driven? | Риск | Sync points |
|---|---|---|---|---|---|---|---|---|
| Movement | `WF`, `update_motor` на игрока (`session.rs:4853`, `session/movement.rs:305-318`) | ввод — в следующей разрешённой фазе; интеграция — на фиксированном step; позиции — на `SS` | `WF` + FPC как `TM`; `update_hitbox_motion` в том же step | motors, effects, inventory mobility, `physics` после `B3` | дельты `sent`, `send_rate = 1/clamp(10,60)`, 4 Inventory SyncVar на человека; `VERIFY_CLIENT` | ввод/teleport/scale — да, интеграция — нет | High | `B3`, `B4`, `B7` |
| Shooting / hitreg | `WF` через `process_firearms`, `Session::fire` на `Effect::Shot`; ввод `TM` (`session.rs:4833`, `firearms.rs:97-221`, `hitreg.rs:223-580`) | выстрел обрабатывается в боевой фазе с актуальными poses/physics | очередь выстрелов в `P1`, обработка один раз за gameplay step в исходном порядке | roles, `order`, `recent_bounds`, hitbox poses, physics, effects, health | damage indicator/autosync, token bucket, `BeforeDamage` dispatch; `VERIFY_ORACLE`, `VERIFY_CLIENT` | только постановка в очередь, не обработка | High | `B0`, `B3`, `B4`, `B5` |
| Physics (Rapier) | `WF` → `update_pickup_dynamics` → `Dynamics::advance(simulation_dt)`; `FP`, early-out (`session.rs:4831`, `1150-1168`; `dynamics.rs:1070-1096`) | стабильный шаг в течение раунда; накопление масштабированного `dt` | сохранить `data.dynamics.fixed_step` и текущий накопитель; без изменения шага/лимита 4 | chambers, door/locker/chopper poses, pickups, grenades | PhysX-эквивалентный step/damping; смена шага меняет движение; `VERIFY_ORACLE` | dirty early-out уже есть; сам step — нет | High | `B0`, `B1`, `B3` |
| Hitboxes | `WF`, `update_hitbox_motion` (`session.rs:4854`, `hitreg.rs:105-140`); flyby по событию | pose не старше боевой фазы того же step | ленивое обновление из замороженного movement snapshot, кэш по `(fpc, locomotion pose, simulation epoch)` | `fpc`, motors, `simulation_now`, коллайдеры модели | бэктрекинг, клиентские locomotion poses; `VERIFY_CLIENT` | flyby overlap — да, pose — на каждом step | High | `B4` |
| Replication | `poll_send` каждый `W_loop`, broadcast гейтится `SS`; `entity_states` на conn (`server.rs:542-551`, `world.rs:312-347`) | клиент видит состояние на send tick, без пропущенных dirty | сохранить `SS` из `config.network.tickrate` и квантование; snapshot в `P2`; сериализация по dirty | `World.objects`, components, observers, `now` | message id/hash, каналы, `max_packet_size`/`max_message_size`, `sync_interval`, initial spawn; `VERIFY_CLIENT` | RPC/spawn — да, entity states — нет | High | `B7`, `add_observer` dirty clear |
| Generators | `WF`, `update_generators`, sync только по изменению (`session.rs:4745`, `session/objectives.rs:102`, `generators.rs:382-435`) | прогресс актуален на момент действия/синхронизации | `WF` с текущим `last_update`; SyncVar только при изменении; альтернатива `D` — только после oracle | generator params, team activation, simulation time | `flags`/`sync_time` в wire; `VERIFY_ORACLE` | активация/деактивация — да, прогресс — по дедлайнам | Medium | ранняя фаза `P5` до effect ticks |
| Timers / decontamination | `WF`: decontamination, warhead, Tesla, CASSIE; Round 1 Гц; волны/CASSIE — дедлайны (`session.rs:4781-4783`, `4886`, `4895-4898`; `round.rs:80-84`) | срабатывание в свой deadline, зона — по позициям до movement | единая очередь `D` по существующим дедлайнам; проверка зон на том же месте с замороженными позициями | позиции до movement, `rooms/zones`, physics, effects | `Round.next_tick`, CASSIE queue, время урона; `VERIFY_ORACLE` | да | High | `B2`, `P6` |
| Effects | `WF`, `effects.advance` + `take_ticks`, урон из тиков (`session.rs:4768-4782`, `4533-4666`; `effects.rs:1158-1175`) | тик ровно в `expires/tick`, в исходном порядке | `Σ` + `D`, сохранить `sort_by_key(conn,count)`; не тикать на wake-up | `expires/intensities/ticks`, `fpc`, motors, health, `simulation_now` | порядок тиков задаёт урон/лечение; `VERIFY_ORACLE` | да (deadlines) | High | `B6`, ранняя фаза `P5` |
| Voice | `TM`, `Session::on_voice`, rate limit/mute, кэш pack на канал (`main.rs:2714-2722`, `session.rs:2972-3105`) | только на прибытии пакета | оставить `TM` в `P1`; канал менять только после проверки клиентом | speaker/channel, roles/visibility, mute/overwatch | `Frame::read` limits; RELIABLE сейчас против комментария unreliable; `VERIFY_CLIENT` | полностью | High | `P1`, без новых барьеров |
| Admin | старт цикла: console/query/hot-reload; RA/SLForge `TM` (`main.rs:2391-2476`, `2623-2642`) | команда исполняется в разрешённой фазе, без гонки с damage | разбор в `P0`, опасные мутации откладываются в `P5/P6`; plugin окна не расширять | roles/permissions, config sources, SLForge raw pointers | RA/SLForge семантика, порядок ответов; `VERIFY_CLIENT` | да | High | `P0`, `P6`, `BeforeDamage` окно |
| Pickups | `WF`: `Searches::update`, `update_pickup_dynamics` с `FP`; `on_search` `TM` (`session.rs:4747-4756`, `4831`; `pickups.rs:1243-1310`) | поиск по deadline, тела — на physics step | search `D`, bodies `FP`; два `sync_bodies` сохранить до oracle-проверки лифтов; визуальные поля по изменению | inventories, physics, searches, world objects, chamber poses | один активный поиск на target, elevator-bound drop, dirty bits; `VERIFY_ORACLE` | начало/завершение — да, движение — нет | High | ранняя фаза `P5`, `Dynamics::advance` перед firearms |
| Doors / elevators | `WF`: `doors.update` до collision arrival, `take_changed` два прохода, `sync_door_physics`; elevators в `update_map_inner`; flush после сессии (`main.rs:3525`, `3578-3645`, `3637-3643`) | анимация на step, открытие — событие, урон двери — только flush | прогрессирование на `WF`, обработку changed — на двух проходах, урон двери — в `P6` | door states, chamber poses, physics groups, SCP-079 state | SCP079 RPC/ops, door SyncVars, клиентский аниматор; `VERIFY_ORACLE`, `VERIFY_CLIENT` | открытие/взаимодействие — да, прогрессирование — нет | High | `B0`, `B1`, `B3`, `B5`, pass 1 |
| SCP abilities | `WF` в поздней tick-ветке (`if tick`, зависящем от `distribute_positions`), 914 ранее; `viewers()` на владельца (`session.rs:4873-4886`, `5728-5768`, `main.rs:3526-3535`) | способности видят свежие позиции и hitbox pose | оставить в поздней фазе gameplay step; one-shot через `pending_actions`; кэш `viewers` на epoch с сохранением порядка | roles, `order`, `recent_bounds`, camera, effects, physics, zones | боты читают бэктрекинг/индикаторы, гейт зависит от рассылки позиций; `VERIFY_ORACLE`, `VERIFY_CLIENT` | one-shot — да, непрерывные — нет | High | `B4`, `B5`, `B7` |

---

## 4. Ограничения оригинального SCP:SL 14.2.9

Все строки — `SOURCE_ANALYSIS` по репозиторию; требование проверки помечено явно.

| Ограничение | Почему нельзя «просто увеличить частоту» | Evidence | Verification |
|---|---|---|---|
| Не менять physics timestep внутри раунда | `fixed_step` приходит из извлечённых данных и валидируется; он же задаёт `integration_parameters.dt` и damping. Изменение на ходу меняет траектории пикапов/гранат и несовместимо с PhysX-референсом | `crates/sl-physics/src/data.rs:127`; `dynamics.rs:246-284`, `814`, `1077-1096` | `VERIFY_ORACLE`: источник значения и факт неизменности в раунде |
| Никаких stale colliders / hitboxes | запросы читают `PhysicsWorld`, заменяемый в `set_physics`; панели/камеры обязаны быть в текущей pose до sweeps; hitbox pose — после movement | `main.rs:3545-3577`; `session.rs:976-990`, `1040-1071`, `4837-4854`; `hitreg.rs:105-140`, `300-368` | `VERIFY_ORACLE` + `VERIFY_CLIENT`: момент смены collider и момент выстрела |
| Лимиты клиентской репликации | send tick квантуется и не догоняется; позиции ограничены `clamp(10,60)`; есть размеры batch/message, каналы, `sync_interval`, dirty bits и initial spawn | `server.rs:542-585`, `63-81`, `17-28`; `session.rs:3492-3495`; `component.rs:227-246`, `327-348` | `VERIFY_CLIENT`: порядок/каналы/размеры и поведение при пропущенном tick |
| Порядок damage/role snapshot | `BeforeDamage` dispatch синхронный, `health` копируется до него; `kill_with_drops` кэширует роль до ragdoll/drop и меняет её в конце | `session.rs:6509`, `6643-6649`, `6021-6030`, `6174-6184`; `sl-plugin-api/src/lib.rs:149-158` | `VERIFY_ORACLE`; плагины отдельно `VERIFY_CLIENT` |
| Zone cache до movement | decontamination и warhead фильтруют по позициям до `update_movement`; перенос даст зону прошлого кадра | `session.rs:4781-4783` vs `4853`; `session/decontamination.rs:166-181`; `session/warhead.rs:214-226` | `VERIFY_ORACLE` |
| Отделение wall time от simulation time | idle масштабирует `dt` на `0.01`, но сеть/auth/rate-limit живут по стенному времени | `idle.rs:27-33`, `88-92`; `main.rs:3394-3400`, `3511-3516`, `3838-3841` | `VERIFY_ORACLE` / `VERIFY_CLIENT`: поведение в idle |
| Двухпроходная обработка дверей | pass 0 обновляет сессию и flush, pass 1 разбирает события открытия; слияние проходов меняет spawn/door state | `main.rs:3578-3645`; `doors.rs:2007-2023` | `VERIFY_ORACLE` |
| Порядок effect ticks | `take_ticks` сортирует `due`; порядок влияет на исход урона в кадре | `effects.rs:1158-1175`; `session.rs:4533-4666` | `VERIFY_ORACLE` |
| Канал voice | сейчас Opus идёт через RELIABLE, хотя транспортный комментарий описывает voice как unreliable | `session.rs:3099-3102`; `litenet/src/host.rs:111-114` | `VERIFY_CLIENT` до любого изменения |

---

## 5. Почему 255 TPS не означает «обновить все системы 255 раз в секунду»

1. **Разные часы.** Транспорт, rate-limit и commands живут по `T`; motors/эффекты/Rapier-накопитель —
   по `Σ`. 255 пробуждений планировщика не должны менять ни `T`, ни `Σ`.
2. **Протокол ограничивает отдачу.** Entity states уходят на `SS` из `network.tickrate`, позиции —
   в границах `clamp(10,60)`; лишние сериализации не станут «свежестью» для клиента и могут
   нарушить порядок dirty bits (`server.rs:542-551`, `session.rs:3492-3495`).
3. **Физика детерминирована фиксированным step.** Он извлечён из данных и обязан быть стабильным
   в раунде; дробление обновлений не делает модели точнее, но меняет накопление и damping
   (`dynamics.rs:246-284`, `814`).
4. **Свежесть требует барьеров, а не частоты.** Hitreg должен видеть те же colliders и poses, что и
   movement; zone cache — позиции до movement; door damage — после сессии. Частота без барьеров
   создаст stale snapshot, то есть рассинхрон (`10-dependencies.md` §5).
5. **Стоимость растет быстрее частоты.** `distribute_positions` — O(N²), `viewers()` — O(SCP × N),
   `firearm_contexts` и `ready_clients` пересобираются каждую итерацию; умножение на wake-ups
   даст только больше аллокаций (`02-session.md` §5, `03-gameplay-systems.md` §4).
6. **Уже есть защита от spiral.** auth имеет неограниченный catch-up, Rapier — лимит 4; повышение
   частоты пробуждений без явной политики догоняющих шагов ухудшит задержки, а не улучшат свежесть.
7. **Idle намеренно замедлен.** `0.01 × dt` и 20ms sleep — часть совместимости, а не баг; 255 не
   должен «отменить» idle.

Поэтому 255 TPS — только исследовательский сценарий для планировщика wake-up/измерений,
за отдельным флагом, не по умолчанию и не критерий приёмки. **Не доказано**, что он нужен или достижим.

---

## 6. Дифференциальная проверка относительно текущего поведения

Ничего из перечисленного не запускалось; это план проверки будущего изменения.

1. **Гарнитура.** Один и тот же seed, конфиг и записанный поток входящих сообщений подаются в
   текущий loop и в новый timeline. Сравниваются observable outputs, а не внутренние тайминги.
2. **Golden traces.** Логировать: последовательность Mirror message id/channel/order, payload
   entity states и dirty bits на каждом send tick, `TimeSnapshot`/Ping, результат `BeforeDamage`,
   order/health/role/kill events, позиции и дельты, door/locker/chopper states, число шагов Rapier и
   его accumulated, скорость гранат/пикапов, порядок effect ticks, изменения generator sync, события CASSIE/wave/round.
3. **Инварианты.** Пропущенный send tick остаётся пропущенным; `add_observer` не теряет dirty;
   `BeforeDamage` dispatch не получает вложенного game API; hitbox pose не старше movement шага;
   zone cache вычисляется до movement; door damage не влияет на physics того же шага.
4. **Тесты, которые упали бы до исправления.** Прогон с большим числом wake-ups при неизменном
   конфиге: число/порядок entity states, шаги Rapier, порядок effect ticks и auth substeps обязаны
   совпадать с baseline; команда, прибывшая вне разрешённой фазы, не должна мутировать состояние
   немедленно.
5. **Данные.** Тесты, требующие `data/`, обязаны skip при отсутствии файлов и падать с понятным
   «regenerate items.json/physics data» при устаревших данных; произведённые из игры данные не
   коммитятся.
6. **Oracle/client.** Пункты `VERIFY_ORACLE` сверяются с дампами оригинального сервера 14.2.9,
   `VERIFY_CLIENT` — с реальным клиентом владельцем. Сервер и клиент этим proposal не запускаются.

---

## 7. Риски, альтернативы, критерии приёмки

### Риски

| Риск | Митигация |
|---|---|
| Потеря дельт при очистке dirty в новом snapshot | очищать только после успешной сериализации для всех observers; тесты `add_observer`/initial |
| Stale `PhysicsWorld` или hitbox pose в параллельном worker | только существующие `B0..B4`; не запускать read worker раньше барьера |
| Реентрация SLForge / `BeforeDamage` | сохранить game API окна и `REENTRANT_EVENT_ONLY`; не добавлять FFI, зовущий `deal_damage` |
| Spiral catch-up в auth | сделать политику явным отдельным изменением; baseline — текущий unbounded цикл |
| Изменение wire/каналов voice или replication | `VERIFY_CLIENT`; по умолчанию канал и квантование не трогать |
| Рост аллокаций при высоком wake-up | системы не подписываются на `W_loop`; кэши/scratch из отчётов 02/03 |
| Ложное впечатление, что 255 достигнуто | метрики пробуждений отдельно от gameplay/эффективных частот; все частоты помечать `NOT_MEASURED` до измерений |

### Альтернативы

- **A (рекомендуется):** минимальный рефакторинг — явные фазы `P0..P6` и подписки систем при
  **неизменных** текущих частотах. Даёт предсказуемость без риска wire/physics.
- **B:** только event-driven/deadline таймеры (эффекты, CASSIE, waves, searches, Round), без
  изменения физики и hitreg. Самый низкий риск, покрывает часть повторяющейся работы.
- **C:** исследовательский 255-wakeup harness за отдельным флагом, только для будущих измерений;
  не включается по умолчанию и не является требованием.

### Критерии приёмки будущей реализации

- Дифференциальные тесты из §6 проходят без расхождений в помеченных observable outputs.
- Physics timestep в течение раунда не меняется; нет stale colliders/hitboxes; барьеры `B0..B7`
  сохранены или их изменение подтверждено oracle.
- `send_rate`, квантование send tick и `clamp(10,60)` для позиций остаются совместимыми; все
  `VERIFY_CLIENT` пункты закрыты проверкой.
- Тесты с `data/` корректно skip без данных; `cargo fmt` и `cargo clippy --workspace --all-targets`
  без предупреждений при реализации.
- 255 TPS явно остаётся исследовательской целью и не входит в acceptance criteria.
