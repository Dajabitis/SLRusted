# QA, сетевой раунд 2: SCP-018, частота звуков отскока

Клон: `D:\SLRusted-qa-network-round2`, ветка `fix/qa-round2-network`, база
`19890ffdd3e12c1f46bec34824c361096a206e85` (`integration/qa-round1` в
`D:\SLRusted-qa-integrated`). Отдельной дублирующей ветки работы не было.

Источник истины — декомпилированный `Assembly-CSharp.dll` игры 14.2.9 во временной папке
(в репозиторий не копировался), Unity-исходники в `D:\SCP14\SCPSL-Unity\Assets`,
извлечённые `schema.json`/`identities.json` и префаб `Scp018Projectile.prefab`. Игровой клиент не
запускался: утверждения о звуке проверены по клиентскому коду и по сгенерированным
Mirror-сообщениям. `data/` в клоне — junction на основную рабочую копию только для тестов, в git
не добавлялась.

## 1. SCP-018: шаги свободного падения отправлялись как отскоки

### Оригинальное поведение

Звук SCP-018 в оригинале создаётся клиентом, а не отдельным серверным sound-RPC после
активации:

- до активации `Scp018Projectile.ProcessCollision` вызывает базовый
  `CollisionDetectionPickup.ProcessCollision` и отправляет `RpcPlayBounce(sqrMagnitude)`. На
  выделенном сервере `MakeCollisionSound` пустой, клиентский `UserCode_RpcPlayBounce` проигрывает
  звук только при `!NetworkServer.active`;
- после жёсткого контакта (`sqrMagnitude >= _activationVelocitySqr`) вызываются
  `SetupModule()`, `ServerActivate()` и `Info.Locked = true`. Дальше `ProcessCollision` сразу
  возвращается, если `PhysicsModule is Scp018Physics`, и **никаких `RpcPlayBounce` больше нет**;
- активный мяч движется по `Scp018Physics.Position`. Когда очередь точек сдвинулась, оригинал
  один раз за кадр вызывает `RegisterBounce(distance / duration, prevPoint)`, а тот —
  `MakeCollisionSound(Mathf.Max(10f, velocity * velocity))` локально на каждой машине;
- `RegisterBounce` взводит `_bypassBounceSoundCooldown`, поэтому геттер `MinSoundCooldown`
  возвращает `Time.deltaTime` (не 0) и расходует флаг. Обычный кулдаун
  `CollisionDetectionPickup.MakeCollisionSound` — `0.1 f`; пороги тиров по **квадрату** скорости
  — `4` / `150` / `400`, клипы выбираются случайно из пяти файлов каждого тира;
- `Scp018Physics.PrecomputeNextBounce()` содержит внутренний `while (true)`: гравитационные шаги
  `0.1 f` только изменяют `lastTime`, `lastVelocity` и `lastPosition`. `BounceData` возвращается
  лишь после реального `TrySphereCast` или выхода за пределы waypoint-сети. Поэтому клиент не
  слышит звук 10 раз в секунду во время обычного полёта мяча.

Сериализованные значения префаба совпадают с извлечёнными данными: `_radius = 0.0467`,
`_maximumVelocity = 60`, `_onBounceVelocityAddition = 0.15`, `_activationVelocitySqr = 16`,
`_fuseTime = 80`.

### Причина

В SLRusted `Prediction::precompute_next()` возвращал `BounceData` после **каждого** шага
свободного падения. `Prediction::advance()` клал каждую такую точку в буфер и отправлял
`SendPhysicsModuleRpc`. Клиентская `Scp018Physics.Position` не различает «реальный отскок» и
«промежуточный шаг»: каждая пересечённая точка очереди вызывает `RegisterBounce`, а значит и
звук. В результате после активации сервер рассылал примерно 10 точек в секунду даже тогда, когда
мяч просто летел вниз, и клиент играл звук отскока без соприкосновения с поверхностью.

Это не было ни дублем `RpcPlayBounce`, ни одновременной работой серверного и клиентского звука,
ни неверным кулдауном, ни лишним импульсом. Сервер посылал корректные по формату, но семантически
неверные данные: точки, которые в оригинале не являются отскоками.

Инструментальный замер до исправления на типовом броске в тестовой сцене:

- 188 `SendPhysicsModuleRpc` за 18.175 с = 10.344 RPC/с;
- из них 175 — шаги гравитации без hit, 12 — реальные hit;
- `RpcPlayBounce` — ровно 1 на активацию;
- дубликатов `Time`, немонотонных и уже просроченных на момент отправки точек не найдено.

### Исправление

- `crates/sl-game/src/grenades/scp018.rs`: `precompute_next()` теперь повторяет шаги свободного
  падения внутри `loop`, как оригинальный `PrecomputeNextBounce`, и возвращает `BounceData` только
  после реального sphere-cast hit или выхода из waypoint-диапазона. Промежуточные шаги по-прежнему
  двигают время/скорость/позицию предсказания, поэтому траектория и урон не изменились;
- добавлены счётчики для QA: `ProjectileState::diagnostics` с `physical_collisions` и
  `bounce_sound_events`, а также `Prediction::points_sent` и `Prediction::bounces_registered`.
  Они позволяют отделить физические контакты, RPC звука активации и локальные `RegisterBounce`;
- глобальный звук, произвольный server-side cooldown и изменения в `sl_physics`/solver не
  вводились. `RpcPlayBounce`, формат `BounceData`, интерполяция, урон и взрыв не тронуты.

После исправления тот же сценарий дал 9 physics-RPC примерно за 10 с вместо ~103 по старой частоте;
`RpcPlayBounce` остался одним. Регрессионный интеграционный тест проверяет верхнюю границу
`point_rpcs < 40` и ровно один `sound_rpcs`; зафиксированный замер — 9 точек.

Wire-факты, зафиксированные тестами: `RpcPlayBounce` hash `57336` и 4-байтный `float velSqr`,
`SendPhysicsModuleRpc` hash `25953`, `RpcSize = 19` (`double Time` + `RelativePosition` +
`float VerticalSpeed`) и префикс размера `u32 = 20` в Mirror. Внутренние константы оригинала:
`PRECALC_TIME = 0.2`, `PREDICTION_STEP = 0.1`, `CAST_MARGIN = 0.04`.

### Тесты

`crates/sl-game/src/grenades/scp018.rs`:

- `free_flight_steps_are_not_sent_as_predicted_bounces` — конструктор предсказывает реальный hit,
  свободное падение не создаёт RPC, а настоящий hit создаёт ровно одну точку и один
  `RegisterBounce`;
- `collisions_after_activation_are_counted_without_a_sound_rpc` — контакт после активации
  увеличивает только `physical_collisions`, но не `bounce_sound_events`;
- `a_slow_pickup_bounce_keeps_the_standard_physics` и `a_hard_bounce_activates_the_ball_and_starts_the_fuse`
  — дополнительно проверяют счётчики контактов и звуковых событий;
- `client_rpc_hashes_and_payloads_match_the_14_2_9_schema`,
  `the_first_predicted_point_is_local_and_later_points_register_one_bounce`,
  `repeated_bounces_advance_the_queue_one_point_at_a_time`,
  `a_missing_server_frame_does_not_duplicate_or_rewind_predicted_positions` — существующие проверки
  формата и очереди остаются зелёными.

`crates/sl-game/tests/scp_throwables.rs`:

- `scp018_predicted_points_are_bounces_not_gravity_steps` — после активации число
  predicted-RPC остаётся малым, а `RpcPlayBounce` отправляется только один раз;
- `scp018_sends_the_bounce_sound_and_the_predicted_physics_rpcs` — звуковой RPC не приходит после
  включения кастомного физического модуля;
- `scp018_custom_rpcs_reach_a_late_joining_client`,
  `scp018_despawn_stops_the_predicted_module_and_keeps_the_explosion` — маршрутизация точек после
  late join и после despawn.

## Ограничения и что проверить владельцу на реальном клиенте

- Клиент не запускался. **Не объявлять аудиопроблему окончательно исправленной до приёмки
  владельцем с настоящим клиентом.**
- Проверить правый (полный) бросок и слабый бросок: до активации звук должен прийти один раз на
  контакт; после активации — только в момент реального отскока, без «дождя» звуков в воздухе.
- Проверить неактивное состояние, переход в active, пол, стены, углы, длительный контакт,
  створки лифтов, нарастание скорости по `_onBounceVelocityAddition` до `_maximumVelocity`, урон и
  взрыв по фитилю.
- Проверить второго клиента и late join: дополнительные наблюдатели не должны получать лишние
  звуки, а поздно подключившийся игрок — получать те же точки предсказания.
- `sl_physics::sphere_cast` по-прежнему отличается от Unity для radius `< 0.05`: raycast fallback,
  нет `_lastSafeOrigin` и recovery из начального overlap. solver намеренно не трогался; геометрия
  отскоков остаётся отдельным открытым пунктом.
- Экстракторы не менялись: `data/world` перегенерировать не нужно. Декомпиляция и игровые ассеты
  в репозиторий не добавлялись.

## Проверки

Выполнено в клоне на ветке `fix/qa-round2-network`:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast -j 1 -- --test-threads=1
cargo build --release -p slrusted
```

Все четыре команды завершились успешно, предупреждений clippy нет. Полный тестовый прогон сделан
последовательно: параллельная сборка на этой машине упиралась в нехватку памяти (`os error 1455`),
а несвязанные `server_ops`, `doors` и `cassie` тесты при параллельном запуске фликовали;
изолированный `config_hot_reload_during_an_active_round` проходит. Smoke-тесты `slrusted`
используют собственные ephemeral ports и не запускают игровой клиент. Push и merge не выполнялись.
