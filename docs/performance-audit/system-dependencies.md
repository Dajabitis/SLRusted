# SLRusted: зависимости систем и порядок внутри тика (итоговый статический аудит)

## 0. Метод и границы

- **SOURCE_ANALYSIS** — утверждение прямо следует из кода; ссылка дана как `file:line` от корня репозитория. Ключевые ссылки проверены повторно против исходников при подготовке этого документа.
- **ESTIMATED** — вывод о риске или возможности при распараллеливании/реентерации. Готового механизма, который гарантировал бы безопасность, в коде нет.
- **NOT_MEASURED** — длительности фаз, задержки, пропускная способность, частота конфликтов и выигрыш от параллелизма не измерялись. Сборки, тесты, сервер, нагрузочные прогоны и oracle-дампы в рамках задания не использовались; числа, которых нет в исходнике, ниже не приводятся.
- **SOURCE_ANALYSIS**: одна итерация `loop` последовательно удерживает `&mut session`, `&mut world`, `&mut driver.mirror` и передаёт их по цепочке (`crates/slrusted/src/main.rs:2379`, `crates/slrusted/src/main.rs:3518-3645`).
- **SOURCE_ANALYSIS**: в gameplay-пути нет `thread::spawn`, `std::thread::scope` или `par_iter`; найденные вызовы относятся только к тестовому коду (`crates/litenet/tests/interop.rs:56`, `crates/slforge-inprocess/src/production.rs:496`, `crates/slforge-inprocess/src/lib.rs:369`).

## 1. Timeline одной итерации

**SOURCE_ANALYSIS** (все строки таблицы; порядок — по `crates/slrusted/src/main.rs`):

| # | Фаза | Read set | Write set | Барьер / синхронизация | Evidence |
|---:|---|---|---|---|---|
| 1 | Console / query / config hot reload | `console.poll_commands()`, `query.poll()`, config mtimes, `deferred_commands` | `config`, `game_settings`, `session`, `doors`, `world`, `driver.mirror`, `auth`, `preauth`, `players` | Жёстко до `poll_receive`; SLForge-команды открывают game API на время вызова (`enter_game_api`/`exit_game_api`) | `main.rs:2391-2432`, `2450-2476`, `2480-2551`, `2398-2406` |
| 2 | `idle.simulation_time` + `poll_receive` | UDP `host.poll_event()`, `View` (`peers`, `slots`, `online`), состояние rate limiter | `mirror.events` (FIFO), connection state (`remote_timestamp`, `last_message_time`, `ready`), `disconnects` | События только складываются в FIFO; разбор — фазой 3. `ServerEvent::EntityState` в дренаже игнорируется, поэтому `world.objects` на этой фазе не пишется | `main.rs:2553-2572`, `sl-net/src/driver.rs:87-114`, `sl-net/src/server.rs:348-371`, `399-470`, `main.rs:3314` |
| 3 | Разбор `mirror.poll_event()` | `ServerEvent` FIFO, `players`, `roles`, `auth`, `session`, `world` | `session.*`, `world`, `doors`, outbox `mirror`, plugin events | Полная сериализация входящих сообщений; `false` из handler → `disconnect`; plugin dispatch внутри handler | `main.rs:2577-3374`, `2751-2758`, `2633-2642`, `sl-net/src/server.rs:231-241` |
| 4 | `poll_send` | dirty-состояние `World.objects`, outbox `mirror`, `now` | сетевые batch, dirty bits (через `serialize_server`), `tick_cache` | **Барьер репликации**: отправка выполняется до gameplay-мутаций этой итерации | `main.rs:3376-3379`, `sl-net/src/driver.rs:117-124`, `sl-net/src/world.rs:310-347`, `mirror-proto/src/component.rs:304-345` |
| 5 | Idle / timer / `simulation_dt` | `Instant`, `join_order`, `players.dummies()` | `server_info.tps`, `simulation_now`, `last_gameplay_simulation_time` | `simulation_dt` вычисляется до gameplay | `main.rs:3394-3516` |
| 6 | Auth fixed substeps | auth players, `players`, `world`, `server.is_ready` | auth timers, disconnect queue, auth RPC | `FIXED_DELTA_TIME = 0.02`; все подшаги до gameplay | `main.rs:3511-3514`, `sl-game/src/auth.rs:42-45`, `230-270` |
| 7 | Prepare-map gameplay (`gameplay_due`) | `world`, `doors`, SCP-914 state, map | `players` objects, door animation/locks, map doors | Door animations обновляются до прихода collision world | `main.rs:3518-3544`, `sl-game/src/doors.rs:2338-2416` |
| 8 | Collision world arrival | `collisions.try_recv()`, `world`, door states, chopper file | `session.physics`, chamber/locker/chopper poses, group flags, fog doors | **Барьер**: `PhysicsWorld` заменяется целиком; все последующие запросы видят новый экземпляр | `main.rs:3545-3577`, `sl-game/src/session.rs:976-990`, `1040-1071` |
| 9 | Door changed, pass 0/1 | `doors.take_changed(&world)`, `world`, mapgen/schema/templates | `session.door_states`, spawned structures/pickups, logs | `for pass in 0..2`; `update_with_doors` и `flush_door_ops_with` только в pass 0 | `main.rs:3578-3645`, `sl-game/src/doors.rs:2006-2023` |
| 10 | `session.update_with_doors` | почти всё состояние `Session`, `World`, `MirrorServer` | health, roles, motors, effects, pickups, outbox, `pending_door_ops` | Жёсткий внутренний порядок, см. §3 и §4 | `main.rs:3625-3636`, `sl-game/src/session.rs:4708-4718`, `4724-4899` |
| 11 | `flush_door_ops_with` | `pending_door_ops`, `rooms`, `physics`, warhead state | `doors`, world SyncVars, SCP-079 RPC | Door ops из firearms/hitreg/abilities применяются после полного update сессии | `main.rs:3637-3643`, `sl-game/src/session/facility.rs:184-209`, `247-263` |
| 12 | Post-tick triggers | friendly-fire / toy / request queues | admin actions, auth console, logs | После gameplay и flush | `main.rs:3650-3657` |

**NOT_MEASURED**: длительность любой из фаз и доля тика. Вызовы `metrics.record(Probe::NetPoll | NetSend | Events | GameTick | RoundBuild)` есть в коде (`main.rs:2573`, `3379`, `3376`, `3648`, `3455`), но метрики не запускались и значения не собирались. Фазы 7, 9–11 условны на `gameplay_due` (`main.rs:3515-3518`, `3578`).

## 2. Граф read/write зависимостей и барьеры

**SOURCE_ANALYSIS** для сплошных рёбер; **ESTIMATED** только для пунктирных. Барьеры (`{{...}}`) — точки, где запись предыдущей фазы обязательно должна стать видимой следующей.

```mermaid
flowchart TD
    subgraph LOOP["Одна итерация loop — SOURCE_ANALYSIS"]
        P01["1 Console/query/config<br/>R: console, query, mtimes<br/>W: config, session, world, doors, auth"]
        P02["2 idle + poll_receive<br/>R: UDP events, View<br/>W: mirror.events, connection state"]
        P03["3 poll_event drain<br/>R: ServerEvent FIFO, players, roles<br/>W: session, world, doors, outbox"]
        P04["4 poll_send<br/>R: dirty world, outbox, now<br/>W: network batches, dirty bits"]
        P05["5 idle/timer/simulation_dt<br/>R: Instant, join_order<br/>W: tps, simulation_now"]
        P06["6 auth.fixed_update<br/>R: players, world, is_ready<br/>W: auth timers, disconnect, RPC"]
        P07["7 Prepare-map gameplay<br/>R/W: world, doors, session, map"]
        P08["8 collision arrival<br/>R: collisions, world, doors<br/>W: session.physics, group poses"]
        P09["9 doors.take_changed pass 0/1<br/>R: changed, world<br/>W: door_states, spawns"]
        P10["10a Session::update_with_doors, ранняя и боевая части<br/>R/W: Session, World, MirrorServer"]
        P10B["10b movement → hitbox_motion → abilities<br/>внутри того же вызова update_with_doors"]
        P11["11 flush_door_ops_with<br/>R: pending_door_ops, rooms, warhead<br/>W: doors, world, SCP079 RPC"]
        P12["12 Post-tick triggers<br/>R: FF/toy/request queues<br/>W: admin, auth, logs"]
        PJ["Plugin events / SLForge<br/>R/W: event fields, game state"]
    end
    B1{{"БАРЬЕР 1: команды и hot reload до receive"}}
    B2{{"БАРЬЕР 2: event drain до poll_send"}}
    B3{{"БАРЬЕР 3: poll_send до gameplay-мутаций"}}
    B4{{"БАРЬЕР 4: collision world до всех запросов"}}
    B5{{"БАРЬЕР 5: door/locker/chopper sync до sweeps"}}
    B6{{"БАРЬЕР 6: gameplay до door ops flush"}}
    B7{{"БАРЬЕР 7: pass 0 до pass 1 door changed"}}
    C1["ESTIMATED: connection-local auth timers"]
    C2["ESTIMATED: read-only zone/room cache"]
    C3["ESTIMATED: immutable snapshot для cosmetic sends"]

    P01 -->|"W: config/session/world до приёма"| B1 --> P02
    P02 -->|"W: event FIFO; R на фазе 3"| P03
    P03 -->|"dispatch: R/W event"| PJ
    PJ -->|"return: game-state gate во вложенном event"| P03
    P03 -->|"W: outbox handler-ов"| B2 --> P04
    P04 -->|"R: dirty state этой итерации уходит в сеть"| B3 --> P05
    P05 -->|"W: simulation_dt до gameplay"| P06
    P06 -->|"W: auth/disconnect до players.update"| P07
    P07 -->|"W: door animations до physics"| P08
    P08 -->|"W: новый PhysicsWorld"| B4 --> P09
    P09 -->|"R: changed; W: door_states"| P10
    P10 -->|"W: hitbox, pending_door_ops, health"| B5 --> P10B
    P10B -->|"W: pending_door_ops, roles, world"| B6 --> P11
    P11 -->|"W: changed set для pass 1"| B7 --> P09
    P11 -->|"W: triggers"| P12

    P06 -.-> C1
    P08 -.->|"read-only queries"| C2
    P04 -.->|"cosmetic sends"| C3
```

**SOURCE_ANALYSIS**: `P10 -> B5 -> P10B` — не повтор всего update, а внутренний порядок внутри одного вызова: `sync_door_physics` стоит после firearms и до movement (`session.rs:4833`, `4837-4854`). **ESTIMATED**: пунктирные рёбра требуют выделения снимков и отдельных outbox-очередей; сегодня такого разделения нет.

## 3. Внутренний граф `Session::update_with_doors`

**SOURCE_ANALYSIS**: `crates/sl-game/src/session.rs:4708-4718` (подпись, `&mut self`), вызовы в `4724-4899`. Порядок не является произвольным: каждый последующий узел читает результаты предыдущего.

```mermaid
flowchart LR
    PP["P: pending_pack + pending_firearm_sync<br/>R: очереди, players<br/>W: mirror sends, radio/armor snapshots<br/>4724-4739"]
    FA["F: facility, intercom, workstations, disarming,<br/>generators, Searches::update, admin toys, SSS<br/>R: roles, inventories, world<br/>W: world, searches, server<br/>4740-4763"]
    EA["E0: effects.advance + marshmallow holsters + stamina clamp<br/>R: simulation_now, effects, motors<br/>W: effects, motors<br/>4765-4780"]
    ET["E1: decontamination, effect ticks, warhead,<br/>medicines, SCP-1576/268/330, cola, pocket dimension<br/>R: health snapshot, rooms, effects, positions<br/>W: effects, health, damage, kills, sends<br/>4781-4822"]
    DY["D: update_pickup_dynamics<br/>R: Searches, PhysicsWorld.dynamics<br/>W: physics_updates, pickup transforms<br/>4831, 1150-1168"]
    GU["G: update_grenades + process_firearms + stats<br/>R: physics, hitbox poses, effects, health<br/>W: damage, ragdolls, pending_door_ops, outbox<br/>4832-4836"]
    SY["S: sync_door_physics + lockers + chopper<br/>R: door/locker animation state<br/>W: PhysicsWorld enabled/trigger/progress/body poses<br/>4837-4845, 1221-1257"]
    MO["M: update_movement + update_hitbox_motion<br/>R: motors, effects, inventory mobility, physics<br/>W: roles.position, hitbox_motion<br/>4850-4854"]
    AC["A: pending actions, tick-gated abilities, SCP-079, Tesla,<br/>round/waves/CASSIE<br/>R: обновлённые позиции и hitbox_motion<br/>W: kills, roles, round, sends<br/>4863-4899"]

    PP -->|"R/W: game state до эффектов"| FA
    FA -->|"R: objective/collected queues"| EA
    EA -->|"БАРЬЕР: TimeLeft уменьшен до ticks"| ET
    ET -->|"R: финальные эффекты/health"| DY
    DY -->|"W: синхронизированные bodies"| GU
    GU -->|"БАРЬЕР: панели дверей следуют анимации до sweeps"| SY
    SY -->|"W: твёрдые панели и bodies"| MO
    MO -->|"R: hitbox_motion после movement"| AC
```

**ESTIMATED**: `Searches::update` (`pickups.rs:1243-1262`) пишет только radio SyncVar pickups внутри общего `&mut Session`; выделение её в отдельный worker требует неизменяемого снимка `Inventories` и отдельного outbox.

## 4. Таблица жёстких ordering-ограничений

Механизм каждой строки — **SOURCE_ANALYSIS**; столбец риска — **ESTIMATED**; измерений нет (**NOT_MEASURED**).

| Ограничение | Механизм в коде (evidence) | Риск при нарушении / параллелизации |
|---|---|---|
| Collision arrival → door sync → movement → hitbox motion | `try_recv` → `set_physics` (`main.rs:3545-3549`, `session.rs:976-990`), `pose_chambers` применяет body poses до movement с прямым комментарием (`session.rs:1040-1071`, особенно `1053-1055`); `sync_door_physics`/locker/chopper стоят между firearms и movement (`session.rs:4837-4854`, `1221-1257`); `update_hitbox_motion` сразу после movement (`session.rs:4854`, `session/hitreg.rs:105-140`) | Воркер, стартовавший до барьера, увидит старый/отсутствующий `PhysicsWorld`; sweeps пройдут через ещё не синхронизированные панели; hitreg будет использовать pose предыдущего кадра |
| `effects.advance` → ticks/holsters | Комментарий в `session.rs:4765-4767`, вызовы `4768-4782`; `update_effect_ticks` вызывает `deal_damage` (`session.rs:4533-4665`) | Истёкший marshmallow запросит holster, эффекты дадут тик после отключения; порядок damage/decontamination/warhead изменится |
| Movement → hitbox motion → abilities | `update_movement` (`session.rs:4853`) → `update_hitbox_motion` (`4854`) → tick-gated abilities (`4873-4882`); Tesla явно читает обновлённые роли/состояния (`4884-4886`) | Abilities и Tesla решают по устаревшим позициям; hitbox pose не совпадает с принятым движением и с тем, что видит клиент |
| Firearms → door ops flush → следующий collision snapshot | `process_firearms` (`session.rs:4833`) может поставить `DoorOp::DamageByNetId` (`session/hitreg.rs:671-679`); flush только в `main.rs:3637-3643`, применяет `doors.damage_by_net_id` (`session/facility.rs:203-209`); `sync_door_physics` внутри update (`session.rs:4839`) выполняется **до** flush | Выстрел идёт по physics до изменения двери; параллельный flush/анимация даст выстрел через закрывающуюся или уже открытую дверь и рассинхрон с клиентом |
| Replication barrier: `poll_send` до gameplay | `main.rs:3376-3379`; `World::entity_states` кэширует сериализацию по `now` (`sl-net/src/world.rs:310-347`) и `serialize_server` очищает dirty bits (`mirror-proto/src/component.rs:304-345`) | Мутации текущей итерации уйдут в следующую; параллельный send с gameplay может отправить полуобновлённый момент или потерять dirty-флаг |
| Door changed: два прохода | `for pass in 0..2` (`main.rs:3579`), `doors.take_changed` забирает накопленное (`doors.rs:2006-2023`); `update_with_doors` и flush только в pass 0 (`main.rs:3608-3644`); pass 1 разбирает opened от flush | Потеря событий открытия, повторный spawn/damage, неверный `door_states`; параллельный pass 1 увидит изменения, не сброшенные flush’ом |

## 5. Матрица conflict-hazard

Механизм сегодня — **SOURCE_ANALYSIS**; риск — **ESTIMATED**; вероятности и стоимость — **NOT_MEASURED**.

| Конфликт | Текущая сериализация (evidence) | Риск при параллелизации |
|---|---|---|
| Simultaneous damage to one target | Один `&mut Session`; `deal_damage` клонирует `health` (`session.rs:6509`), читает роли/эффекты/броню (`6512-6642`), dispatch `BeforeDamage` (`6643-6649`),, пишет `health` в `6737` или `6743`. Источники — effect ticks (`4533-4665`) и warhead (`session/warhead.rs:214-241`) идут в одном вызове | Два воркера читают одну копию `health`: last-writer-wins, потерянный kill/friendly-fire objective, дублированный `BeforeDamage` и рассинхрон HP у клиента |
| Shot vs closing door | Hitreg строит mask и cast’ы по `self.physics` (`session/hitreg.rs:300-305`, `363-368`, `606-614`); урон двери только в очередь (`671-679`); `sync_door_physics` после firearms (`session.rs:4839`), flush после update (`main.rs:3637-3643`, `session/facility.rs:203-209`) | Выстрел по другим group flags, чем у клиента; дверь открыта/закрыта в physics и в game state в разные моменты тика |
| Two players picking one item | Один `Searches` внутри `&mut Session`; `start_search` отклоняет второй активный search того же target (`pickups.rs:1218-1223`), `valid()` перепроверяет role/world/pickup/дистанцию (`1045-1093`), completion по snapshot `active` (`1264-1382`) с `world.destroy` (`1306`, `1318`, `1367`) | Двойной pickup и двойной destroy, неверный `busy`-флаг; `world.get(...).unwrap()` (`1294`, `1320`) может получить отсутствующий объект |
| Entity removal during query | `World::destroy` удаляет объект из `objects` и `players` под `&mut World` (`sl-net/src/world.rs:243-252`); completion защищён `valid()` перед `unwrap()` (`pickups.rs:1264-1266`, `1293-1294`); `entity_states` итерирует `objects` под `&mut World` (`sl-net/src/world.rs:310-347`) | Dangling net id, panic на `unwrap`, stale `tick_cache` и `ObjectDestroy`/`EntityState` в неверном порядке; запрос видит удалённую сущность |
| Role switch during damage | `kill_with_drops` кэширует `state.role` до ragdoll/drops (`session.rs:6021-6030`, `6086-6099`) и вызывает `set_role_with_context(..., SPECTATOR, ...)` после (`6174-6184`); `deal_damage` вызывает `kill` внутри своей ветки (`6740-6744`) | Ragdoll/drop/objective и CASSIE строятся по старой роли после смены; возможен double kill или несогласованный death screen |
| Nested plugin events | `EventRegistry::dispatch` вызывает **все** обработчики, даже после cancel (`sl-plugin-api/src/lib.rs:149-158`); `Host::damage` ставит плоский `REENTRANT_EVENT_ONLY` и сбрасывает в `Drop` (`slforge-inprocess/src/production.rs:295-313`); `game_state_allowed` требует `REENTRANT_ALLOWED` (`331-334`); FFI `player_set_health` проверяет gate (`slrusted/src/slforge.rs:99-107`, `172-197`) | Плоский флаг не различает глубину: вложенный event может изменить health/role, пока внешний `deal_damage` держит stale-копию; при параллельном dispatch порядок cancel/damage становится неопределённым |
| Inter-zone interactions | Decontamination собирает `alive` и `rooms.track` по позициям **до** movement (`session/decontamination.rs:156-181`, `224-262`; `session.rs:4781` против `4853`); warhead фильтрует по `rooms.zone_at(...)` (`session/warhead.rs:214-226`); `zone_at`/`room_at` при промахе grid делают raycast’ы (`zones.rs:161-187`, `205-230`), `track`/`last_known_zone` кэшируют зону (`256-273`) | Разные системы получают зону разных кадров; decontamination/warhead/pocket-эффекты конфликтуют из-за `last_known`, урон применяется в неверной зоне |

## 6. Классификация по параллелизму

| Класс | Системы | Обоснование | Статус |
|---|---|---|---|
| P0 — строго последовательно | receive/event drain, config/console, `deal_damage`/`kill`, door ops flush, chamber/locker/chopper sync, movement sweeps, `poll_send` | Общий `&mut Session/World/MirrorServer`, жёсткие барьеры и stale snapshots: `main.rs:2379`, `2577-3374`, `3377-3379`, `3545-3577`, `3637-3643`; `session.rs:6495-6751`, `976-1071`, `1221-1257`, `4850-4854` | SOURCE_ANALYSIS |
| P1 — safe candidates | connection-local auth timers; read-only zone/room queries на immutable snapshot; cosmetic/stats sends; radio SyncVars в `Searches::update`; SCP-таймеры без damage | Требуют неизменяемого снимка, отдельного outbox и права записи; сегодня всё внутри одного `&mut Session` (`auth.rs:230-270`, `zones.rs:161-230`, `session.rs:4834-4836`, `pickups.rs:1253-1262`) | ESTIMATED (реальная безопасность не проверена) |
| P2 — не трогать без oracle-сравнения | hitreg, effect ticks, firearm outbox, role switch, round/waves, replication cache | Порядок напрямую задан C#-эквивалентом и подтверждён комментариями: `session/hitreg.rs:300-305`, `363-368`, `671-679`, `session.rs:4533-4665`, `6011-6199`, `4863-4899`, `sl-net/src/world.rs:310-347`, `mirror-proto/src/component.rs:304-345` | SOURCE_ANALYSIS; сравнение с oracle — NOT_MEASURED |
| Влияние на performance | — | Профилировок и load test не проводилось | NOT_MEASURED |

## 7. Что потребуется DAG-планировщику

Всё ниже — **ESTIMATED** проектное предложение; в коде ничего из этого не реализовано. **SOURCE_ANALYSIS** отправная точка: `update_with_doors(&mut self, ...)` смешивает чтение и запись почти всех полей в одном вызове (`session.rs:4708-4718`, `4724-4899`), поэтому сегодня разбить его на вершины DAG нельзя без изменения владения данными.

**Эпохи (требуется версионирование):**

1. **E0 input epoch** — всё, что поступило до `poll_send`: connection state, `mirror.events` и plugin events (`main.rs:2553-2572`, `2577-3374`, `sl-net/src/server.rs:399-470`). Идентификатор эпохи — `now`/`simulation_now`, уже используемые для кэша (`sl-net/src/world.rs:310-325`).
2. **E1 snapshot epoch** — после collision arrival: immutable `PhysicsWorld`, door/locker/chopper poses и chamber states (`main.rs:3545-3577`, `session.rs:976-990`, `1040-1071`, `1221-1257`). Все cast’ы и sweeps должны читать только её.
3. **E2 gameplay epoch** — внутри `update_with_doors`: отдельные snapshot’ы `roles`/positions для zone-потребителей до movement (`session.rs:4781`, `4853`, `decontamination.rs:167-181`, `warhead.rs:214-226`) и per-target serialized damage/role ownership вместо общего clone `health` (`session.rs:6509`, `6737-6743`, `6021-6030`, `6174-6184`).
4. **E3 flush epoch** — `pending_door_ops` дренируется только барьером `flush_door_ops_with` (`main.rs:3637-3643`, `session/facility.rs:201-265`), затем публикуется changed set для pass 1 (`main.rs:3578-3645`).
5. **E4 replication epoch** — закрытие outbox и публикация dirty-состояния только на `poll_send` (`main.rs:3377-3379`, `sl-net/src/world.rs:310-347`, `mirror-proto/src/component.rs:304-345`).

**Снимки и отложенные структуры:**

- **Physics snapshot**: `Arc`-версия или копия с epoch-счётчиком; писатели (`Dynamics::advance`, `set_group_enabled/progress`, `set_body_pose` — `sl-physics/src/dynamics.rs:1065-1164`, `sl-physics/src/lib.rs:1263-1280`, `session.rs:1229-1236`) не должны перезаписывать снимок, который читают hitreg/movement.
- **Эпоха объектов `World` + отложенное удаление**: `World::destroy` (`sl-net/src/world.rs:243-252`) откладывается до конца эпохи; queries получают immutable view, чтобы `world.get(...).unwrap()` в `pickups.rs:1294`, `1320` не мог увидеть удалённый net id.
- **Per-target damage/role mailbox**: один владелец на `victim`, упорядоченная очередь `DamageHandler` вместо копии `health`; plugin `BeforeDamage` и `kill` выполняются в этом же владельце (`session.rs:6643-6649`, `6740-6744`).
- **Plugin reentrancy depth counter** вместо плоского `REENTRANT_EVENT_ONLY`, плюс наследуемый контекст эпохи для всех вложенных `dispatch` (`sl-plugin-api/src/lib.rs:149-158`, `slforge-inprocess/src/production.rs:295-334`, `slrusted/src/slforge.rs:99-107`).
- **Outbox на worker** с детерминированным merge в порядке `order`/`ready_clients` и одним общим `poll_send` (`session.rs:4863`, `4873-4882`, `sl-net/src/driver.rs:117-124`).

**Явные барьеры (все обязательны до снятия ограничений P0):**

- `commands → receive`, `event drain → poll_send`, `poll_send → gameplay` (`main.rs:2391-2551`, `2577-3379`, `3518-3645`).
- `collision arrival → все queries`, `door/locker/chopper sync → movement`, `movement → hitbox motion → tick-gated abilities` (`main.rs:3545-3577`, `session.rs:4837-4854`, `4873-4886`).
- `firearms/hitreg → flush door ops → следующий collision snapshot`, `pass 0 → pass 1 door changed`, `gameplay → post-tick triggers` (`session/hitreg.rs:671-679`, `main.rs:3637-3657`).
- `gameplay writes → replication`: никакой записи в `World`/outbox после барьера `poll_send` в той же итерации.

**NOT_MEASURED**: стоимость снимков, копий, барьеров и ожидаемый выигрыш от DAG — не оценивались; любые решения о распараллеливании требуют oracle-сравнения с официальным сервером.

## 8. Итог

**SOURCE_ANALYSIS**: тик SLRusted — один последовательный конвейер с общим мутабельным состоянием; границы порядка заданы не произвольно, а барьерами physics/replication и двухпроходной обработкой door changed. **ESTIMATED**: перечисленные риски не являются найденными багами при сегодняшнем однопоточном вызове; они становятся актуальными только при попытке распараллелить фазы без snapshots/epochs. **NOT_MEASURED**: latency, throughput, contention и выигрыш не измерялись; сборки, тесты, сервер и oracle в ходе аудита не запускались.
