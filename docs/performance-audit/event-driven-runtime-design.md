# Event-driven runtime for SLRusted — PROPOSAL

**Статус:** PROPOSAL. Документ описывает возможное направление работ, а не произведённое изменение.
Репозиторий `D:\SLRusted-new-main` читался в режиме "read only": не делались правки, сборки,
тесты, запуск сервера, нагрузочные прогоны, замеры и завершение процессов. Источники — reports
`02, 03, 04, 06, 08, 10, 12` из `C:\Users\Finor\AppData\Local\Temp\opencode\perf-audit\` и напрямую
прочитанные исходники. Русский текст, английские идентификаторы.

**Обозначения достоверности:**

- `SOURCE_ANALYSIS` — факт прочитан в коде; в §1 указан полный `file:line` от корня репозитория,
  в остальных разделах — путь файла с номером строки при однозначности.
- `ESTIMATED` — вывод о порядке работы/стоимости из прочитанных циклов; не измерение.
- `PROPOSAL` — предлагаемое решение или правило; в коде его нет.
- `NOT_MEASURED` — времени, байтов, частот, CPU, RSS и выигрыша нет. Никаких чисел "на глаз" здесь нет.

Главная идея (`PROPOSAL`): перейти от "каждый тик пересчитать всё и потом посмотреть, изменилось ли"
к "изменилось → пометить → обработать только зависимое". Переход должен сохранить **порядок
сериализации, момент отправки и порядок дедлайнов**, потому что проект обязан совпадать с ванильным
клиентом 14.2.9. Любая оптимизация, меняющая wire-байты или момент применения урона, не принимается.

---

## 1. Инвентарь работы, которая делается каждый тик без реальной необходимости

Все строки ниже — `SOURCE_ANALYSIS` по указанным `file:line`; сложность/частота — `ESTIMATED`;
реальная стоимость — `NOT_MEASURED`.

### 1.1 Путь репликации

| Место | Что происходит | Почему это лишняя работа | Метка |
|---|---|---|---|
| `crates/sl-net/src/world.rs:313-325` | `World::entity_states` при каждом новом `now` очищает `tick_cache` и вызывает `serialize_server` **для каждого объекта с непустыми наблюдателями**, даже если все компоненты чисты. Внутри `serialize_server` всё равно создаются два `NetworkWriter` (`crates/mirror-proto/src/component.rs:320`) и `Vec<&mut dyn Component>` (`crates/sl-net/src/world.rs:56-61`). | Обход всех объектов и аллокации есть независимо от того, есть ли дельты. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-net/src/world.rs:326-345` | Для каждого соединения делается полный проход по всем объектам и `observers.contains(&conn)`; каждый непустой payload клонируется в `Message::EntityState { payload: payload.clone() }`. | `objects × observers` проверок и по копии payload на получателя; кэш ключируется только `(now, net_id)`, но не набором наблюдателей. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/mirror-proto/src/component.rs:227-239`, `crates/mirror-proto/src/component.rs:249-265` | `is_dirty` и `on_serialize` дважды считают `list_dirty_bits()` (linear scan по `lists`) на грязном компоненте. | Дублированный обход маски внутри одного send tick. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/objects.rs:38-60`, `crates/sl-game/src/session/tesla.rs:82-84,214-233`, `crates/sl-game/src/pickups.rs:1253-1262` | `set_sync_var` сначала кодирует JSON в новый `NetworkWriter`/`Vec<u8>`, и только потом `SyncVars::set` сравнивает байты; Tesla вызывает это для каждого ворота каждый тик; `Searches::update` вызывает `vars.set` для radio-полей всех пикапов. | Сравнение дешёвое, кодирование и аллокация происходят даже при неизменённом значении. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/session/movement.rs:366-395` | 4 × `serde_json::json!(...)` + 4 × `factory.set` на каждого гуманоидного игрока каждый тик для `_syncStaminaModifier`, `_syncMovementMultiplier`, `_syncMovementLimiter`, `_syncSprintMultiplier`. | Значения часто неизменны, но JSON и запись SyncVar выполняются всегда. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |

### 1.2 Игровой тик

| Место | Что происходит | Почему это лишняя работа | Метка |
|---|---|---|---|
| `crates/sl-game/src/session.rs:4708-4900` | `Session::update_with_doors` зовёт ~40 подсистем без собственного частотного гейта; только радио-позиции, способности, SCP-0492/096/106/939, тантрумы и побеги находятся за `if tick` (`4873-4882`). Остальные (эффекты, деконтаминация, волна, CASSIE, Tesla) работают на каждом gameplay tick. | Нет разделения "есть событие/состояние" и "ничего не изменилось". | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/session.rs:4800-4806`, `crates/sl-game/src/session/firearms.rs:17-53` | Каждый тик собирается новый `HashMap<ConnectionId, OwnerContext>`; `firearm_owner_context` внутри зовёт `sampled_velocity`, `effects.active`, `workstations.any_online_near` (обход станций). | Контекст нужен только владельцам firearms и только при изменённых входах (роль, FPC, эффекты, позиция). | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/inventory.rs:2749-2758`, `crates/sl-game/src/inventory.rs:2777-2784`, `crates/sl-game/src/inventory.rs:2794-2813` | Для каждого радио и каждого serial делается вложенный поиск `players × items`; `update_held` пересобирается полным сканом. | `O(players × items)` за тик, хотя владелец serial меняется только при pickup/drop/передаче. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/session.rs:1225-1227` (и `crates/slrusted/src/main.rs:3565-3567`) | `sync_door_physics` каждый кадр собирает `Vec<u32>` всех net id дверей, `sort_unstable()` и `dedup()`; затем `doors.physics_state` для каждой двери, хотя физический мир меняется только при изменении состояния (`1231-1236`). | Сортировка/дедупликация неизменного множества дверей. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/doors.rs:2339-2415` | `Doors::update` ежекадрово собирает `anim_keys: Vec` и проходит все двери, blast doors, checkpoints, airlocks; scheduled unlocks проверяются `retain` по всей карте. | Большинство дверей в неподвижном состоянии; таймеры можно будить по дедлайну. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/generators.rs:389-432`, `crates/sl-game/src/session/objectives.rs:102-118` | `Generators::update_inner` проходит все записи каждый тик; `update_generators` дополнительно сканирует все роли ради `scp079_alive` даже когда событий нет. | Прогресс меняется не у всех генераторов; проверку наличия SCP-079 можно инвалидировать сменой роли. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/effects.rs:1158-1175`, `crates/sl-game/src/effects.rs:1229-1256`, `crates/sl-game/src/pickups.rs:1264-1272`, `crates/sl-game/src/session.rs:3566-3579` | `take_ticks` сканирует все `ticks` и сортирует `due`; `advance` проходит все `expires`; `Searches::update` копирует все активные поиски; CASSIE собирает `owners` SCP-127 **до** проверки `finished.is_empty()`. | Дедлайны есть, но готовые элементы ищутся полным проходом; пустое событие всё равно вызывает обход. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/slrusted/src/main.rs:623-637`, `crates/slrusted/src/main.rs:2480-2485` | На каждой итерации цикла `config_file_mtimes` клонирует `PathBuf` и делает `std::fs::metadata` для каждого watched-файла; затем ещё один `Vec<PathBuf>` для `watch_files`. | Syscall и аллокации даже при отсутствии изменений конфигурации. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/slrusted/src/main.rs:3862-3887` | При включённых метриках `refresh_gauges` вызывается в конце каждого цикла и читает RSS (`process_resident_bytes`, `3889-3901`) — системный вызов/чтение файла на итерацию. | Gauge нужен периоду отчёта, а не каждому кадру. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/session.rs:6644-6645`, `crates/sl-plugin-api/src/lib.rs:149-158` | `deal_damage` всегда создаёт `BeforeDamage` и вызывает `dispatch`; при пустом `handlers` `dispatch` сразу возвращает `0`. | Конструктор события и попытка dispatch есть даже без подписчиков. Не путать с семантикой "вызвать все обработчики после cancel" — она должна сохраниться. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/slrusted/src/main.rs:3609-3624` | Каждый gameplay tick строит `Vec<(ConnectionId, String)>` с `to_owned()`/`format!` и `HashMap` прав из `join_order`. | Идентификаторы меняются только на connect/disconnect. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |
| `crates/sl-game/src/zones.rs:162-230`, `crates/sl-game/src/session/decontamination.rs:166-181` | `room_at`/`zone_at` сначала ищут ячейку в grid, при промахе делают до двух `raycast` вверх/вниз; `update_decontamination` вызывает `rooms.track` для всех живых каждый тик. Другие вызывающие: `session/facility.rs:72-76`, `session/scp079.rs:29,262-267,360,480,673,725,1246`, `session/scp106.rs:140,185`, `pickups/scp244.rs:166` (по report 06). | Один и тот же игрок/позиция опрашивается несколько раз за кадр разными подсистемами, часто с raycast-fallback. | `SOURCE_ANALYSIS / ESTIMATED / NOT_MEASURED` |

**Итог (`ESTIMATED`, не измерено):** одна итерация цикла платит за полный обход source of truth
(`Session`, `World`, `Doors`, конфиг) даже в состояниях, где никакое наблюдаемое состояние не
изменилось. Стоимость каждого отдельного пункта **NOT_MEASURED**; расставлять их по приоритету без
профилировки нельзя.

---

## 2. Что уже есть — и чего нет

### 2.1 Механизмы, которые уже присутствуют

| Механизм | Что делает | Доказательство | Метка |
|---|---|---|---|
| `SyncVars::set` по байтам | Сравнивает уже закодированное значение и выставляет dirty bit только при реальном изменении. | `crates/mirror-proto/src/component.rs:59-67`; вызов через `set_sync_var` — `crates/sl-game/src/objects.rs:38-60` | `SOURCE_ANALYSIS` |
| `SyncList::reset_bytes` | Заменяет snapshot `SyncList<byte>`, переиспользуя уже выделенные item-буферы и очищая `changes`. | `crates/mirror-proto/src/component.rs:150-160` | `SOURCE_ANALYSIS` |
| `World::tick_cache` | Переиспользует `HashMap` и буферы между send tick'ами, очищая их при смене `now`. | `crates/sl-net/src/world.rs:72-75`, `crates/sl-net/src/world.rs:313-325` | `SOURCE_ANALYSIS` |
| Sleep/wake тел Rapier | `Dynamics::advance` делает early-out, когда нет pickup'ов/грязных сущностей/активных dynamic-тел; при исчезновении или движении панели спящие тела будятся точечно. | `crates/sl-physics/src/dynamics.rs:1066-1096`, `crates/sl-physics/src/dynamics.rs:434`, `crates/sl-physics/src/dynamics.rs:616-635`, `crates/sl-physics/src/dynamics.rs:688-709` | `SOURCE_ANALYSIS` |
| Idle mode gating | Сеть продолжает опрос 1 мс в active и 20 мс в idle; gameplay вызывается через `idle.gameplay_due`, в idle можно `-1` (без ограничения). | `crates/slrusted/src/main.rs:3503-3507`, `crates/slrusted/src/main.rs:3515`, `crates/slrusted/src/main.rs:3518`, `crates/sl-game/src/idle.rs:166-181`, `crates/sl-config/src/lib.rs:29-30,100-108` (report 03) | `SOURCE_ANALYSIS` |
| Generation counters для players | `GameApiContext` хранит `player_generations`/`object_generations`, инкрементирует generation на `note_player_removed` и проверяет его в FFI-хендлах. | `crates/slrusted/src/slforge.rs:32-33,81-88,122-127,540-545` | `SOURCE_ANALYSIS` |
| Change sets от `Doors` | `Doors.changed` накапливает net id изменённых дверей; `take_changed` забирает set и возвращает `(net_id, open)`; основной цикл использует его в двух проходах. | `crates/sl-game/src/doors.rs:477-478,1144-1145,1218-1219,2006-2023`, `crates/slrusted/src/main.rs:3578-3607` | `SOURCE_ANALYSIS` |
| Change-only sync у генераторов и ammo | `Generators::sync` только если `flags`/`sync_time` изменились; `reserve_last_sent` фильтрует отправку патронов. | `crates/sl-game/src/generators.rs:430-432`, `crates/sl-game/src/session/firearms.rs:223-263` (report 03) | `SOURCE_ANALYSIS` |
| Дедлайны вместо постоянного счётчика | Есть `Round.next_tick` (1 Гц), `Effects.ticks/expires`, `Cassie.finish_time`, `Workstation.elapsed`, `Wave` часы. | `crates/sl-game/src/round.rs:80-84,120-123`, `crates/sl-game/src/effects.rs:1158-1175`, `crates/sl-game/src/cassie.rs:310-374`, `crates/sl-game/src/workstations.rs:13-73` (report 03) | `SOURCE_ANALYSIS` |
| Дешёвая instrumentation по умолчанию | `Metrics::default()` → `enabled=false`, `record()` — один relaxed-load; трассировки защищены `OnceLock` и env. | `crates/sl-metrics/src/lib.rs:70-80,256-260`, `crates/slrusted/src/main.rs:623-637` используется только в hot path конфига (report 08) | `SOURCE_ANALYSIS` |

### 2.2 Чего **НЕТ** (важно для оценки объёма работы)

Все пункты — `SOURCE_ANALYSIS` по прочитанному коду; `ESTIMATED` только там, где описано
следствие для дизайна.

1. **Нет агрегированного dirty/generation на entity/NetObject.** грязность есть только внутри
   `SyncVars`/`SyncList`/`ComponentState` (`component.rs:28-33,117-122,204-216`); `World` не хранит
   "этот объект не менялся" и не может пропустить `serialize_server` (`world.rs:68-76,313-325`).
2. **Нет общего active entity set.** Локальные множества есть (`Searches::active`,
   `Effects.ticks`, `Doors.changed`, `physics_updates`), но тик `Session::update_with_doors` и
   репликация не используют единый список активных сущностей (`session.rs:4708-4900`,
   `world.rs:312-347`).
3. **Нет инкрементального replication cache по observer set.** `tick_cache` ключируется `(now, net_id)`
   и хранит два payload на объект; общая часть для всех получателей копируется в каждый
   `Message::EntityState` (`world.rs:331-343`).
4. **Нет deadline wheel / heap.** Поиск `BinaryHeap|TimerWheel|timer_wheel|wheel` по `crates/`
   не дал совпадений; готовые таймеры находятся полным сканом с последующей сортировкой
   (`effects.rs:1158-1175`, `doors.rs:2340-2355`). `ESTIMATED`: замена на wheel должна сохранить
   порядок выдачи.
5. **Нет пространственной инвалидации на основе комнат/BVH зон.** `Rooms` хранит grid, `last_known`
   и fallback-raycast (`zones.rs:39-58,162-268`), но нет привязки кэша к `physics generation`,
   teleport/door/role изменению или удалению коллайдера.
6. **Нет неизменяемого per-tick snapshot.** Есть кэш ассетов на старте/рестарте (`main.rs:2094-2095,
   2167-2169,3443` по report 08) и локальные snapshot'ы (роль в `kill_with_drops`, `sent` для
   позиций), но нет единого `SnapshotEpoch` для одновременного чтения ролей, позиций и физики.
   Plugin bridge держит raw pointers (`slforge.rs:24-38,55-79`), что показывает отсутствие
   владельца snapshot'а.
7. **Нет общего empty-tick fast path.** Есть ранний `continue` цикла в idle без игроков
   (`main.rs:3498-3509`) и early-out в Rapier (`dynamics.rs:1070-1076`), но `entity_states`
   всё равно сериализует все объекты с наблюдателями при смене `now`, а gameplay конвейер не
   имеет "ничего грязного → ничего не делать" (`world.rs:313-325`, `session.rs:4708-4900`).
8. **Generation counters из п. 2.1 существуют только в plugin FFI**, не в gameplay/replication;
   `World::clear_scene` сохраняет монотонный `next_net_id`, но не хранит generation сущностей
   (`world.rs:83-89`).
9. **Change set `Doors.changed` покрывает смену target/open**, но не полный прогресс анимации
   панелей: `sync_door_physics` всё равно опрашивает все id (`session.rs:1225-1236`).

---

## 3. Предложение: event-driven runtime

Всё в этом разделе — `PROPOSAL` / `ESTIMATED`; ничего из этого не измерено и не реализовано.
Компоненты предлагается вводить постепенно, каждый за отдельным feature-флагом внутри кода и с
сохранением старого пути как fallback для oracle-сравнения.

### 3.1 Dirty flags и generation counters на компонент/сущность

- `PROPOSAL`: добавить `epoch: u64` в `ComponentState` и `entity_generation: u64` в `NetObject`;
  инкрементировать при каждом `SyncVars::set`, вернувшем `true` (`component.rs:59-67`),
  при `SyncList::apply` (`component.rs:129-141`), при изменении transform/owner/observers.
- `PROPOSAL`: ввести `DirtyIndex` — aggregated bitmask на entity: `vars | lists | transform |
  observers | physics`. Он используется только как **подсказка**; формат wire и существующие dirty-маски
  (`serialize_server`, `component.rs:304-350`) остаются источником истины.
- `PROPOSAL`: gameplay-подсистемы, которые сегодня пересобирают контексты, уже читают
  `generation` вместо сравнения всех входов: `firearm_contexts` (`session.rs:4800-4806`),
  serial→owner (`inventory.rs:2755-2758,2780-2784`), SSS-права (`main.rs:3619-3624`).
- `ESTIMATED`: это убирает повторную работу, но **не меняет контракт**: dirty bit по-прежнему
  выставляется в момент изменения, а не в момент опроса.

### 3.2 Active entity sets

- `PROPOSAL`: держать `ActiveSet` в `Session`: `active_players`, `active_pickups`,
  `active_doors`, `active_gates`. Источники уже есть: `order` (`session.rs:394`),
  `Searches::active` (`pickups.rs:1264`), `Doors.changed` (`doors.rs:477-478`),
  `physics_updates` (`session.rs:1161-1167`), `Effects.ticks` (`effects.rs:1158`).
- `PROPOSAL`: `update_with_doors` обходит `ActiveSet`, а не `order`/все/script'ы map; order
  берётся из уже отсортированных структур (`movement.rs:313-315` сегодня делает `collect+sort`
  каждый тик), чтобы сохранить детерминированность.
- `PROPOSAL`: все scratch-контейнеры (`Vec`, `HashSet`, `HashMap`) живут в `Session` и очищаются
  через `clear()`/`mem::take`, как уже сделано для `position_entries/writer/packet`
  (`session.rs:4919,4935-4938`) и `update_serials/update_held` (`inventory.rs:2776,2794`).

### 3.3 Инкрементальный replication cache с ключом по набору наблюдателей

- `PROPOSAL`: заменить `TickSerialization = HashMap<u32,(Vec<u8>,Vec<u8>)>` (`world.rs:64-65`)
  на `HashMap<ReplicationKey, Arc<[u8]>>`, где
  `ReplicationKey { net_id, observer_epoch, component_epoch, owner_epoch }`.
- `PROPOSAL`: `observer_epoch` увеличивается в `World::add_observer`/`on_disconnected`
  (`world.rs:195-213,256-270`); `component_epoch` — из п. 3.1; `owner_epoch` — при смене owner.
  При неизменном ключе `entity_states` не вызывает `serialize_server`, а сразу отдаёт готовый
  `Arc<[u8]>` в `Message::EntityState`.
- `PROPOSAL`: убрать `payload.clone()` на получателя (`world.rs:340-343`), передавая заимствованный
  буфер в `send_packed`/`Message::encode` или сразу в `Batcher`. Конечная копия в batch
  (`batch.rs:30-46`) остаётся — это отдельная задача (report 04, C5/C6).
- `ESTIMATED`: кэш должен хранить **два** варианта (owner/observers) и уважать `sync_interval`
  (`component.rs:235-246`), иначе можно потерять отложенную дельту. Первый observer чистого
  объекта сейчас очищает dirty bits (`world.rs:206-211`) — ключ обязан это отражать.

### 3.4 Deadline/timer wheel вместо опроса

- `PROPOSAL`: `DeadlineWheel` с ведрами по времени `simulation_now`/`now`. В него переносятся:
  scheduled unlocks и airlocks (`doors.rs:2340-2355,2388-2415`), `Effects.ticks` и `expires`
  (`effects.rs:1158-1175,1229-1256`), `Searches.finish` (`pickups.rs:1264-1272`), CASSIE окна
  (`session.rs:3560-3579`), generator lever delay (`generators.rs:400-426`), Tesla `inactive`
  (`tesla.rs:241-244`).
- `PROPOSAL`: колесо не заменяет сортировку как контракт: готовые элементы складываются в тот же
  `due`-буфер, который сортируется по `(conn, count)` для эффектов (`effects.rs:1174`) и по net id
  для дверей (`doors.rs:2351`). Порядок применения урона/исцеления в кадре не меняется.
- `ESTIMATED`: требования к dual clock — часть систем идёт по `simulation_dt`, часть по wall time
  (`session.rs:4719-4722,4823-4830,4846-4850`); колесо должно хранить оба времени или явно
  объявлять владельца каждого таймера.

### 3.5 Spatial invalidation через rooms/BVH зоны

- `PROPOSAL`: кэш `room_at/zone_at` на `(player_id, waypoint, physics_generation)` с явной
  инвалидацией на `teleport` (`session.rs:1647-1665`), смену роли (`session.rs:5033-5158`),
  смену состояния двери (`doors.rs:1144-1145,2447-2448`), приход нового `PhysicsWorld`
  (`main.rs:3545-3557`, `session.rs:976-990`).
- `PROPOSAL`: fallback-raycast (`zones.rs:162-230`) вызывается один раз на уникальную позицию за
  кадр и переиспользуется деконтаминацией (`session/decontamination.rs:166-181`), warhead,
  SCP-079/106 и `facility.rs` (список вызывающих — report 06, §2.8).
- `PROPOSAL`: физические кэши не считаются валидными дольше одного `set_physics`/
  `sync_door_physics` цикла: invalidation по `physics_generation`, а не по таймеру.

### 3.6 Кэшируемые неизменяемые snapshot'ы

- `PROPOSAL`: ввести `SnapshotEpoch`: иммутабельный срез `roles`, `fpc`, `effects`,
  `physics_generation`, `ready_clients` на момент чтения. Назначение — читать одновременно
  нескольким подсистемам без `remove/insert` трюков (`session.rs:5823-5829` и др.).
- `PROPOSAL`: `ready_clients` и offline-строки кэшировать на connect/disconnect вместо
  `to_owned()` на тик (`main.rs:3609-3617`); `Params` хранить как `Arc` вместо `params.clone()`
  в ~9 `update_*` (report 02, §5 п.8); `serde_json` в `update_motor` заменить сравнением предыдущего
  значения до `factory.set` (`movement.rs:366-395`), сохранив семантику `SyncVars::set`.
- `PROPOSAL`: snapshot **не**
  должен жить через `deal_damage`/plugin dispatch (`session.rs:6644-6649`) — после dispatch
  значение `handler.damage` может измениться, поэтому epoch инвалидируется на входе в damage.

### 3.7 Быстрый путь для пустого тика

- `PROPOSAL`: в начале gameplay тика проверять `DirtyIndex == 0 && no due deadlines &&
  no observer changes && no physics updates`. Если всё пусто — пропустить gameplay sweeps и
  `serialize_server`, но оставить обязательную сетевую поддержку: `TimeSnapshot`, `Ping`
  (`crates/sl-net/src/server.rs:552-585`), idle-логику и auth fixed steps (`main.rs:3511-3514`).
- `PROPOSAL`: гейт считает не "игра пуста", а "наблюдаемое состояние пусто"; при первом же
  входящем сообщении/изменении epoch повышается и fast path выключается в этом же кадре.
- `ESTIMATED`: самый безопасный путь — сначала применить гейт только к `entity_states`, затем
  к подсистемам с уже существующими change-only проверками (генераторы, ammo, door_states),
  и только потом к общему конвейеру.

---

## 4. Правила корректности (обязательные)

1. **Никогда не использовать устаревшие коллайдеры/хитбоксы.** `SOURCE_ANALYSIS`:
   `PhysicsWorld` заменяется через `try_recv`/`set_physics` (`main.rs:3545-3557`,
   `session.rs:976-990`); панели дверей/локеров/вертолёта применяются до movement sweeps
   (`session.rs:4837-4853`, `10.md §5.2-5.3`); `update_hitbox_motion` идёт сразу после movement
   (`session.rs:4853-4854`); урон двери из hitreg только ставится в очередь и применяется после
   `update_with_doors` (`session/hitreg.rs:671-679`, `main.rs:3637-3643`,
   `session/facility.rs:203-209`). `PROPOSAL`: любой кэш позиций/зон/хитбоксов обязан быть привязан к
   `physics_generation` и пересчитываться после барьера, а не до него.
2. **Порядок flush относительно урона.** `SOURCE_ANALYSIS`: `deal_damage` читает `health` копией,
   вызывает `BeforeDamage` (`session.rs:6644-6649`) и только потом пишет `health`
   (`session.rs:6737/6743`); `EventBus::dispatch` вызывает все обработчики после cancel
   (`sl-plugin-api/src/lib.rs:149-158`). `PROPOSAL`: dirty/invalidation выставлять после
   финальной записи; кэш, прочитанный до dispatch, считается устаревшим.
3. **Порядок flush относительно replication.** `SOURCE_ANALYSIS`: `poll_send` выполняется **до**
   gameplay (`main.rs:3377-3379`), `World::entity_states` чистит dirty bits (`world.rs:313-325`),
   поэтому изменения текущей итерации уходят в следующую (`10.md §5.7`).
   `PROPOSAL`: новый кэш не должен переносить мутации назад через этот барьер и не должен
   очищать dirty bits раньше `serialize_server`.
4. **Явная инвалидация на role change / teleport / door state.** `SOURCE_ANALYSIS` точки:
   `set_role*` (`session.rs:5033-5158`), `teleport` (`session.rs:1647-1665`),
   `Doors.changed` (`doors.rs:1144-1145,1218-1219,2447-2448`), смена observers
   (`world.rs:195-213,256-270`), `clear_scene` (`world.rs:83-89`), приход физики
   (`main.rs:3545-3557`). `PROPOSAL`: каждая из этих точек вызывает `bump()` соответствующего
   generation/`SpatialInvalidator`; молчаливое "кэш сам устареет" запрещено.
5. **Детерминированный порядок.** `SOURCE_ANALYSIS`: рассылка по `BTreeMap` соединений
   (`server.rs:552-585`), observers в `BTreeSet` (`world.rs:29,327-330`), `take_ticks` сортирует
   `due` (`effects.rs:1174`), двери сортируют id (`session.rs:1226`). `PROPOSAL`: генерации и
   кэши не меняют порядок обхода; новый контейнер обязан давать тот же порядок, что старый.
6. **Реентерабельность plugin bridge.** `SOURCE_ANALYSIS`: `GameApiContext` держит raw pointers и
   `unsafe impl Send/Sync` (`slforge.rs:24-38`), защита — `REENTRANT_EVENT_ONLY`
   (`production.rs:295-334`, report 02/10). `PROPOSAL`: не кэшировать state, который плагин может
   изменить через FFI, без bump generation; при добавлении FFI-метода, зовущего `deal_damage`,
   пересмотреть depth counter.
7. **Валидация входа.** `SOURCE_ANALYSIS`: `dispatch` требует `false` → disconnect
   (`server.rs:363-370`); `PROPOSAL`: кэши не ослабляют проверки длины/диапазона/владения serial
   и net id; ключ кэша строится только из проверенных данных.

---

## 5. Ожидаемый эффект по механизмам и как измерять позже

Ничего в этой таблице не измерено: `ESTIMATED` — только качественное направление; `NOT_MEASURED`
— фактическая величина. Эффект формулируется как "должно исчезнуть/уменьшиться", без процентов.

| Механизм (`PROPOSAL`) | Ожидаемый качественный эффект (`ESTIMATED`, `NOT_MEASURED`) | Как измерить позже |
|---|---|---|
| Dirty flags + generation (`3.1`) | Перестать пересчитывать контексты и serial→owner там, где входы не менялись; меньше временных `HashMap`/`Vec` в тике. | Счётчики "bumps", "ctx rebuilds", "serial scans" рядом с `Probe::GameTick` (`main.rs:3648`); сравнить A/B на одинаковом seed/сценарии; посмотреть p95/p99 гистограммы, помня что это верхние границы корзин (report 08). |
| Active entity sets (`3.2`) | Обход только заинтересованных сущностей; исчезнут `collect+sort` и пустые проходы по всем игрокам/пикапам. | Счётчик размера active set и числа посещённых сущностей за тик; flamegraph `Session::update_with_doors`; проверить, что порядок и результат sends совпадают с baseline. |
| Replication cache keyed by observer (`3.3`) | Меньше вызовов `serialize_server` и `components_mut`, меньше `payload.clone()`; стабильный размер кэша. | Счётчики serialized objects, cache hits/misses, cloned payload bytes рядом с `Probe::NetSend` (`main.rs:3379`); сравнить wire-байты дампом/bot, проверить owner/observer разделение и `sync_interval`. |
| Deadline wheel (`3.4`) | Исчезнут полные сканы таймеров и лишние сортировки в пустых кадрах. | Счётчики scanned vs popped deadlines, длина `due`, момент события относительно тика; oracle-сравнение порядка тиков эффектов и дверей. |
| Spatial invalidation (`3.5`) | Меньше `room_at/zone_at` и raycast-fallback на одного игрока за кадр. | Счётчики `zone lookups`, `raycast fallback`, `invalidations` по причинам; проверить equal zone/damage в сценариях teleport, role change, door damage и при смене `PhysicsWorld`. |
| Immutable snapshots (`3.6`) | Меньше JSON-аллокаций и `params.clone()`; исчезнут временные snapshot'ы в циклах. | Allocation profiler (`dhat`/`jemalloc`/massif-эквивалент) на `session_bench`/`physics_bench` из report 12; счётчик `factory.set` с неизменённым значением; проверить, что клиент видит те же значения. |
| Empty-tick fast path (`3.7`) | В спокойном состоянии исчезает большая часть работы без изменения wire-содержимого. | Счётчик empty ticks / skipped subsystems; сравнить p50/p95/p99 `GameTick` и `NetSend` в idle/active; сравнить с текущими `MEASURED` stress/soak из report 08 как контекст, но не как цель. |

**План измерений (`PROPOSAL`, технически не выполнялся):** добавить временные счётчики к уже
существующим probes `NetPoll`, `Events`, `NetSend`, `GameTick`, `RoundBuild`
(`main.rs:2573,3376,3379,3648,3455`), затем прогнать `sl-bot load --profile smoke|stress`
и сценарии `join-and-role`, `late-join-reconnect`, `repeated-restart`, `door-damage-restart`,
`pickup-drop` (`docs/sl-bot-scenarios.md`, цитата в report 08). Сравнивать одинаковые seed и
набор сценариев, фиксировать байты/порядок сообщений, а не только время. Профилировщик Rapier
в проде сейчас не включён (`06.md §2.10`); для физических частей нужно отдельно включать counters
в `Dynamics::advance`. Метрики по умолчанию выключены (`sl-metrics/src/lib.rs:70-80`), поэтому
замеры потребуют явного включения и будут отдельной правкой.

---

## 6. Риски, альтернативы, критерии приёмки

### 6.1 Риски

- **Wire-совместимость (`ESTIMATED`, HIGH).** Пропуск `serialize_server` или изменение момента
  очистки dirty bits может потерять дельту/initial tail или изменить `sync_interval`. Требуется
  oracle/bot-сравнение байтов и порядка для owner/observer.
- **Устаревшая физика/зоны (`ESTIMATED`, HIGH).** Кэш, не привязанный к `physics_generation`,
  даст выстрелы через закрывающуюся дверь или урон не тем игрокам (report 10, §6.3–6.5).
- **Порядок урона и тиков (`ESTIMATED`, HIGH).** `take_ticks` сортирует `due`
  (`effects.rs:1174`); колёсо с другой выдачей меняет порядок damage/heal в кадре.
- **Plugin reentrancy (`ESTIMATED`, MEDIUM/HIGH).** Raw pointers и плоский
  `REENTRANT_EVENT_ONLY` (`slforge.rs:24-38`, `production.rs:295-334`) не защищают вложенный
  dispatch; snapshot через dispatch может стать stale.
- **Late join / observer churn (`ESTIMATED`, MEDIUM).** `add_observer` очищает dirty bits первого
  наблюдателя (`world.rs:206-211`); ключ кэша обязан включать observer epoch.
- **Рост памяти (`ESTIMATED`, MEDIUM).** Кэш по observer set может раздуться при частой смене
  наблюдателей; нужен bounded cache/LRU или откат к `tick_cache`.
- **Реентерабельность владения (`SOURCE_ANALYSIS`).** `&mut Session` почти везде; split на потоки
  пока невозможен (report 02, §6). Предложение не требует параллелизма.
- **Отсутствие измерений (`NOT_MEASURED`).** Приоритет пунктов из §§1–5 предварителен; после
  снятия счётчиков часть оптимистичных допущений может быть отброшена.

### 6.2 Альтернативы

| Вместо (`PROPOSAL`) | Альтернатива | Почему может быть достаточно |
|---|---|---|
| Generation counters на entity | Переиспользовать только существующие change-only guard'ы: `reserve_last_sent`, `door_states`, `Generators::sync`, `SyncVars::set` | Меньше риска и объёма работ; закрывает часть §1 без изменения архитектуры. |
| Replication cache по observer set | `Arc<[u8]>`/`Cow` для уже посчитанного payload без нового ключа | Убирает `payload.clone()` на получателя, но оставляет обход всех объектов (report 04, §8.1). |
| Deadline wheel | Заменить `sort_by_key` в `take_ticks` на `BinaryHeap` с тем же компаратором | Локальная правка, сохраняет текущий порядок; не убирает полный скан. |
| Spatial invalidation | Кэш `room_at/zone_at` на кадр по уникальной позиции (report 06, §2.8) | Дешевле и безопаснее; инвалидация по teleport всё равно нужна. |
| Immutable snapshots | Scratch-буферы в `Session` и `&Params` вместо клонов (report 02, §7 п.5–8) | Убирает аллокации без введения epoch и без изменения владения. |
| Empty-tick fast path | Частотные гейты для отдельных подсистем (как уже есть у `distribute_positions`) | Меньше риска для wire; эффект хуже, но предсказуемее. |

### 6.3 Критерии приёмки (каждое изменение отдельно)

1. `cargo fmt --all`, `cargo clippy --workspace --all-targets` без предупреждений, `cargo test --workspace`
   зелёный (выполняются только при реализации, не в этом аудите). Тесты на данные `data/` пропускаются,
   если файлов нет.
2. Есть test, который **провалился бы до исправления**: счётчик/assert, что при неизменённом
   состоянии нет повторной сериализации/скана/raycast/JSON-set, и что инвалидация на role change,
   teleport, door change и observer change происходит.
3. Oracle/bot-прогон с тем же seed: последовательность и payload-ы Mirror-сообщений, порядок `BeforeDamage`,
   порядок effect ticks и door ops совпадают с baseline; клиент не получает больше/меньше дельт.
4. Проверены граничные случаи: пустой объект, первый observer, `sync_interval`, owner ≠ observer,
   reconnect/restart, приход `PhysicsWorld` в середине кадра, вложенный plugin event.
5. Счётчики подтверждают исчезновение целевой работы, а p95/p99 `GameTick`/`NetSend` не ухудшаются
   в доступных сценариях; иначе изменение откатывается. Все фактические числа фиксируются как
   `MEASURED` только после реального прогона.
6. README/PLAN обновлены в той же правке, если поведение или поддерживаемые сценарии меняются.

---

### Краткая методологическая справка

Этот документ — это всего лишь предложение. Все утверждения о текущем коде помечены `SOURCE_ANALYSIS` и
имеют `file:line`; все предложения — `PROPOSAL`/`ESTIMATED`; никакие тайминги, байты, проценты CPU,
частоты и размеры сообщений здесь не приведены и не выводятся. `NOT_MEASURED` применяется ко всем
утверждениям о реальной стоимости и эффекте.
