> **Historical reference — not current acceptance.** Kept at this path because source code or tooling refers to it. Version-specific claims and measurements apply only to the original recorded run. See [current status](../STATUS.md) and [documentation index](HISTORY.md).

# QA: физика и коллизии, раунд 2

Дата: 28.11.2026. Ветка: `fix/qa-round2-physics`, база `19890ff`, клон
`D:\SLRusted-qa-physics-round2`. Push и merge не выполнялись, SLForge не трогался, игровой клиент
не запускался. Отчёт описывает только server-side расследование; зелёные Rust-тесты не доказывают
визуальную приёмку клиентом.

## Кратко

| Жалоба QA | Что доказано | Что изменено |
|---|---|---|
| `sphere_cast` расходится для `radius < 0.05` | Сервер принудительно заменял sphere cast лучом; у клиента `Physics.SphereCast` работает при любом положительном радиусе. | Порог заменён на `radius <= 0.0`; регрессионный тест на 0.049 м. Вызовы с `.max(0.05)` и `_lastSafeOrigin` остаются отдельным пунктом. |
| Предсказание движения / телепорты | В wire-сообщении нет sequence/tick/input-history; сервер следует за принятой позой через `follow`, пороги отката и задержки не менялись. Никакого нового серверного доказательства «prediction» нет. | Расширена `SLRUSTED_MOTOR_TRACE`: добавлены yaw, rotH/rotV, принятый/полученный waypoint и покомпонентный `delta`. Пороги и сглаживание не тронуты. |
| Поворот у стены / в углу | `rotH` кодируется относительно `Motor.ReceivedPosition.WaypointId`, а сервер брал кадр уже принятой позы. У стены эти waypoint-ы различаются. | `view_yaw()` использует waypoint из последнего пакета; тесты полных оборотов в обе стороны, медленно/быстро, с наклоном и приседом. |
| Дамадж-хитбоксы и анимированные кости | Сеть не несёт матрицы костей/позу Animator; `FpcSyncData` содержит только состояние, позицию и два угла. Damage-хитбоксы живут в отдельном query-мире и не участвуют в движении. | Явного серверного бага не доказано. Хитбоксы продолжают использовать извлечённые позы, теперь в правильном кадре yaw; инвариант изоляции сохранён. Точное совпадение IK/поворота модели требует клиента. |
| Вертолёт | Капсулы OH-58D не имеют Rigidbody, двигаются корневым Transform и отключаются через `Colliders/m_IsActive`; сервер пекал их в статическую геометрию. | Капсулы стали одним динамическим телом с анимированной позой и группой `CHOPPER_GROUP`; кривые извлечены в `chopper.json`, коллайдеры помечены `animated: "chopper"`. |

## 1. Малый радиус `sphere_cast`

**Unity-источники:** `PlayerRoles.PlayableScps.Scp173.Scp173MovementModule.cs` (`RaycastPilotRadius
= 0.025f`, `Physics.SphereCast(position, 0.025f, ...)`),
`InventorySystem.Items.ThrowableProjectiles.Scp018Physics.cs` (`TrySphereCast` →
`Physics.SphereCast(origin, _radius, ...)`, `_radius` из префаба ≈ 0.0467 м, есть
`Physics.CheckSphere` + `_lastSafeOrigin`).

**Причина:** в `sl_physics::PhysicsWorld::sphere_cast` было `if radius < 0.05 { raycast }`. Это
давало задержку контакта до радиуса, теряло боковые касания и не совпадало с
`Physics.SphereCast`/`sphere_cast_all()`.

**Исправление:** `crates/sl-physics/src/lib.rs` — sweep при любом `radius > 0.0`, raycast только
для `radius <= 0.0`. Тест `sphere_cast_sweeps_radii_below_005_meters` проверяет и фронтальный
контакт (0.049 м даёт 0.011 м вместо 0.06 м у луча), и внеосевой контакт с колонной. До исправления
тест падал: `0.049 m sphere hit at 0.05999985, expected 0.011`.

**Осталось открытым:** в SCP-018 радиус всё ещё округляется вызывающим кодом до 0.05 м и нет
`_lastSafeOrigin`; это отдельная механика, сюда не смешивалась.

**Проверка клиентом:** SCP-173 blink/пилот у узкого косяка двери; SCP-018 на низкой скорости у
угла и у края дверной рамы. Сравнить точку контакта/отскока с официальным сервером, особенно что
малый снаряд не проваливается внутрь стены.

## 2. Предсказание движения и трассировка

**Unity-источники:** `PlayerRoles.FirstPersonControl.NetworkMessages/FpcFromClientMessage.cs`,
`FpcSyncData.cs` (`TryApply`: состояние → позиция → rotation за один вызов),
`FirstPersonMovementModule.cs` (`NetworkClient.Send(new FpcFromClientMessage(...))` каждый
`Update`), `FpcMotor.cs` (`MinMoveDiff = 0.03f`, `StepDiffMultiplier = 1.6f`,
`JumpToStepOffsetRatio = 0.35f`, `PositionOverrideAbsTolerance = 0.5f`,
`PositionOverrideCooldown = 0.4f`), `FpcStateProcessor.cs`.

Сообщение от клиента — `ReliableOrdered`, без sequence number, тика, ack или истории ввода.
Поэтому «prediction» нельзя ни доказать, ни опровергнуть одним server-side дампом: сервер видит
только последнюю принятую позицию. Мотор уже использует непрерывную pose (не 1/256 м wire-копию),
что исключает самонакопление ошибки при чтении квантованной позиции обратно. Никаких искусственных
задержек, сглаживания, переписывания мотора и перехода на Rapier не делалось.

**Изменение:** `crates/sl-game/src/session/movement.rs` — в строках `motor trace` теперь есть
`yaw`, `rotH`, `rotV`, `recv_wp`, `accepted_wp` и `delta=(server-client)` по осям. Логика
отката/порогов не изменена.

**Проверка клиентом:** включить `SLRUSTED_MOTOR_TRACE=1`, воспроизвести жалобу и прислать лог с
`conn`, временем и размеченными линиями `override`/`divergence`. Для SCP-018/119 сравнить с
`SLRUSTED_SHOT_TRACE=1` по времени. Без клиентского дампа разделение «потери пакета» и «старого
waypoint» остаётся гипотезой.

## 3. Поворот у стены и в углу

**Unity-источники:** `FpcMouseLook.cs` — `UpdateRotation`:
`CurrentHorizontal = WaypointBase.GetWorldRotation(_fpmm.Motor.ReceivedPosition.WaypointId,
Quaternion.Euler(Vector3.up * _syncHorizontal)).eulerAngles.y`; `GetSyncValues(byte waypointId, ...)`:
`GetRelativeRotation(waypointId, ...)`. `FpcSyncData.cs`: `GetSyncValues(pos.WaypointId, ...)`.

**Причина:** `Session::view_yaw()` использовал `fpc.position.waypoint` — waypoint уже принятой
сервером позы. Когда sweep удерживает капсулу у стены, а клиент уже вошёл в другой waypoint,
камера и хитбоксы поворачивались в устаревшем кадре. Порог телепорта здесь ни при чём.

**Исправление:** `crates/sl-game/src/session.rs` — `view_yaw()` берёт waypoint из
`motors[conn].received()`, с резервным переходом к принятой позе только если пакета ещё не было.
Тот же helper используется для камеры, хитбоксов и ragdoll.

**Тесты:** `synced_yaw_uses_the_received_waypoint_not_the_accepted_pose` (юнит, повёрнутый
waypoint 7: было ~90°, стало ~180°); `full_yaw_revolutions_at_wall_and_corner_are_uncorrected` в
`crates/sl-game/tests/motor_timing.rs` — 36 шагов по 10°, 36 по −10°, 6 по 60°, 6 по −60°,
минимальное смещение 4 мм, приседание и развёртка pitch у стены и в углу: ни одного override,
поза не сдвинулась. Существующий тест 60 yaw-only пакетов сохранён.

**Проверка клиентом:** упереться в стену и угол, сделать полный оборот медленно и быстро в обе
стороны, затем то же приседом и с движением мышью вверх/вниз. В логе не должно быть
`FpcPositionOverrideMessage`, камера не должна «щёлкать» при переходе waypoint. Отдельно — внутри
вращающейся кабины лифта: угол должен оставаться привязанным к кадру клиента.

## 4. Хитбоксы, кости и IK

**Unity-источники:** `CharacterModel.cs` (`OnPlayerMove`:
`SetPositionAndRotation(_ownerTr.TransformPoint(ModelPositionOffset), ModelRotationOffset *
_ownerTr.rotation)`), `IdlePoseRetainerSubcontroller.cs` (`MaxAngularDesync = 95f`,
`TurnAngle = 66f`, retention weight от `WalkLayerWeight`), `LookatSubcontroller.cs`
(`OnAnimatorIK`, `SetLookAtPosition`, `SetLookAtWeight`), `FpcSyncData.cs`.

Сервер получает только `rot_h`/`rot_v`; матриц костей, состояния Animator и IK в протоколе нет.
`FpcBacktracker` восстанавливает позицию/камеру hub, а не Animator. Значит «расхождение анимированных
костей» нельзя устранить рассылкой костей или точным воспроизведением `IdlePoseRetainer` без
изменения протокола, что запрещено задачей. Server-side повреждения считаются по извлечённым позам
`data/world/hitbox_poses.json` (`crates/sl-game/src/hitboxes/locomotion.rs`) в приватном
`PhysicsWorld`; они не попадают в `Session::physics` и не являются телами Rapier. Тест
`hitbox_collision_isolation` проверяет, что маски `Player`/`Hitbox` не пересекаются и world-коллайдеры
не лежат на слое `Hitbox`.

**Изменение:** только кадр yaw (раздел 3) и поле `animated` в структуре коллайдера для нового
экстрактора. Новая рассылка костей, слияние хитбоксов с физикой движения и правки порогов
преднамеренно не вносились.

**Проверка клиентом:** стрелять по Class-D в idle, при повороте на месте, при ходьбе/беге,
приседе и в повёрнутом waypoint; сравнить попадания в голову/корпус/конечности и отсутствие
выталкивания игрока хитбоксами. Расхождение позы `IdlePoseRetainer`/IK остаётся **CLIENT_QA_REQUIRED**.

## 5. Вертолёт OH-58D

**Unity-источники:** `D:\SCP14\SCPSL-Unity\Assets\GameObject\Outside.prefab`
(`Chopper/OH-58D/Colliders`, три CapsuleCollider без Rigidbody),
`Assets\AnimatorController\OH-58D.controller` (default `Startup`; `Startup -> Landing` по `Play`,
blend 0.25 c; `Landing -> Landed`, exit 0.9859419; `Landed -> Startup`, exit 0.75),
`Assets\AnimationClip\Startup.anim` / `Landing.anim` / `Landed.anim`. Исходники `.anim` на сервере
недоступны: данные берутся из скомпилированных клипсов `m_StreamedClip`/`m_ConstantClip`
(`resources.assets`/`sharedassets*.assets`).

**Причина:** капсулы пекались в статическую геометрию комнаты Outside. Клиент двигает их вместе с
корнем `OH-58D` и отключает узел `Colliders` на время полёта; сервер оставлял невидимые стены в
воздухе и мешал Rapier-пикапам. Удалять коллайдеры без доказательства нельзя: в парковочном
состоянии они должны оставаться твёрдыми.

**Что извлечено:** `tools/asset-extract/chopper.py` декодирует streamed-кривые (Hermite),
для `Landed` читает `m_ConstantClip`, переводит root-позицию в дельту относительно авторской позы
(prefab-root space) и записывает `[time, coeff0, coeff1, coeff2, value]`. `chopper.json`:
`Startup = 39.7666664 c`, `Landing = 17.7833328 c`, `Landed = 1.0 c`; `Startup` выключает
`Colliders` в 6.25 c и включает в 24.8666668 c. `colliders.py` помечает капсулы полем
`animated: "chopper"`. `OH-58D.controller` даёт `m_TransitionDuration = 0.25 c` для всех трёх
переходов и exit times `0.9859419` (`Landing -> Landed`), `0.75` (`Landed -> Startup`); они тоже
попадают в `chopper.json`. CRC bindings: `Colliders = 2172794778`, `m_IsActive = 2086281974`.

**Что сделано:**

- `crates/sl-game/src/chopper.rs` — state machine `Startup → Landing → Landed → Startup`,
  сэмплирование кривых, blend/exit times из `chopper.json`, `active_at` с наследованием последнего
  записанного состояния для клипов без `m_IsActive`, композиции с позой комнаты. Никаких чисел
  траектории или параметров контроллера в Rust нет.
- `crates/sl-game/src/collision.rs`, `crates/sl-physics/src/{data,lib,dynamics}.rs` — анимированные
  коллайдеры исключаются из статического размещения и регистрируются как одно тело в
  зарезервированном диапазоне id; `CHOPPER_GROUP` включает/выключает их в query- и Rapier-мирах.
  Локальные коллайдеры остаются в пространстве корня prefab: поза применяется один раз в
  `PhysicsWorld`.
- `crates/sl-game/src/session.rs` — `set_chopper`, `sync_chopper_physics` до movement sweep,
  `SLRUSTED_CHOPPER_TRACE=1`, `trigger_wave_animation()` вызывает `chopper.play()`.
- `crates/slrusted/src/main.rs` — загружает `world/chopper.json` и передаёт его в
  `build_collisions`/`Session`. Fast restart строит новый `RoundScene` с новым аниматором
  (состояние `Startup`); late join видит текущую анимацию раунда, а сервер держит актуальную позу
  тела для query/Rapier.

**Триггер: связь, которую не удалось доказать, фиксируем отдельно:**
`WaveSetCommand.cs` (`UpdateMessageFlags.Trigger → PlayAnimation → WaveUpdateMessage.ServerSendUpdate`)
и `WaveAnimationBase.cs` (`OnWaveTrigger → Animator.SetTrigger("Play")`) показывают, что волновой
trigger запускает какой-то `Play`; явной привязки именно этого Animator к OH-58D в декомпиляторе
не найдено. Сервер запускает анимацию на том же `trigger_wave_animation()`, не меняя протокол.

**Тесты:** `crates/sl-game/tests/chopper_physics.rs` — на извлечённых данных: три капсулы есть
только в dynamic-теле, query/Rapier выключены в полёте и снова твёрдые после включения, поза
смещается; юниты `chopper.rs` проверяют stepped-кривую, повторный цикл, композицию с комнатой и то,
что exit time/blend берутся из файла (изменение значения в тесте меняет момент перехода).
`SLRUSTED_CHOPPER_TRACE=1` в smoke показал `state=Startup active=false` после 6.25 c и реальные
координаты тела, а не `None`.

**Проверка клиентом:** старт раунда → выполнить `wave set <wave> trigger true` (или любое штатное
срабатывание волны) → смотреть `SLRUSTED_CHOPPER_TRACE=1`: `Startup/active=true`,
`Landing/active=false`, `Landed`, возврат в `Startup/active=true`. Игрок должен проходить под летящим
вертолётом без невидимых коллайдеров и снова упираться в капсулы после посадки; то же после
late join, второй волны и fast restart. Сравнить момент исчезновения/возврата коллайдеров с
клиентом; если триггер волны не запускает анимацию на официальном сервере, это тот самый
недоказанный переход `Play`.

## Регенерация данных

`data/` не коммитится. В этом окружении каталог `SCPSL_Data` с собранными ассетами недоступен:
локальный `chopper.json` был обновлён из Unity-проектного
`Assets/AnimatorController/OH-58D.controller` (те же значения blending/exit), поэтому перед
сдачей владелец должен выполнить команды ниже на полном наборе ассетов и проверить, что выбранные
значения совпали.

```sh
SL="D:/SteamLibrary/steamapps/common/SCP Secret Laboratory Dedicated Server"
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world chopper
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world colliders
```

Без `chopper.json` вертолёт останется статичным (старое поведение); без обновлённого
`colliders.json` тест `chopper_physics.rs` упадёт с «regenerate it» — это ожидаемо.

## Проверки и результат

- `cargo fmt --all --check` — чисто.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace --no-fail-fast` — финальный прогон при низкой нагрузке: exit 0, 168
  наборов, 1379 тестов, 0 failures, 1 ignored. Более ранние прогоны на нагруженной машине давали
  два разных тайминг-теста: `client_reloads_the_facility_three_times_on_the_same_connection`
  (`scene reload ... Timeout`; отдельный повтор при той же нагрузке тоже `Timeout`) и
  `five_clients_with_reconnect_churn` (`server did not quit in 15 s`). Оба совпали с внешними
  процессами `cargo/rustc`; построение collision world в одном из прогонов заняло 6.5 с вместо
  0.5 с. Прямой связи с изменениями нет: эти тесты не используют `sphere_cast`, yaw, hitboxes или
  вертолёт, а после снятия нагрузки весь workspace прошёл чисто.
- `cargo build --release -p slrusted` — успешно.
- Smoke: `target\release\slrusted.exe --bind 127.0.0.1 --port 7797 --offline --seed 12345
  --slots 2 --tickrate 20`, `SLRUSTED_CHOPPER_TRACE=1`; UDP-слушатель подтверждён, лог загрузки
  collisions/Rapier/door panels без ошибок, trace показывает движение и `active=false`. Процесс
  smoke остановлен по завершении проверки; чужие процессы не трогались.

## Ограничения

- Клиент не запускался: все пункты «Проверка клиентом» — pending.
- Нет сетевого дампа real client; `SLRUSTED_MOTOR_TRACE` только фиксирует server-side решение.
- Точные Animator/IK-позы по сети не передаются; `IdlePoseRetainer`/`LookatSubcontroller` не
  воспроизводятся server-side и не должны заменяться рассылкой костей.
- Связь `UpdateMessageFlags.Trigger` с `Play` именно OH-58D не найдена в декомпилированном C#.
- Слои и протокол не менялись; Nuke/Cargo/Gates elevators не переписаны, их панели остаются на
  прежних группах.
