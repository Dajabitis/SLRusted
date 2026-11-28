# QA, сетевой раунд 1: SCP-018, Spectator stats, Decontamination

Клон: `D:\SLRusted-qa-network`, ветка `fix/qa-network-spectator-scp018`, база
`2b0d15adb3f6d139703e8e20e2350825ca0fcbf5`. Ветка `fix/client-qa-round1-20261128` ни локально,
ни на remote не найдена, дублирования работы не было.

Источник истины — декомпилированный `Assembly-CSharp.dll` игры 14.2.9 во временной папке
(в репозиторий не копировался) и извлечённые `schema.json`/`identities.json`. Игровой клиент не
запускался: все сетевые утверждения проверены на уровне сгенерированных Mirror-сообщений,
SyncVar и состояния сервера. `data/` в клоне — junction на основной репозиторий только для тестов,
в git не добавлялась.

## 1. SCP-018: сервер продолжал обычную интеграцию после активации

### Причина

В оригинале (`Scp018Projectile.ProcessCollision`/`RegisterBounce`, `Scp018Physics.Position`)
после жёсткого столкновения снаряд переходит на собственный predicted-queue. Позиция берётся из
заранее посчитанных точек отскока, а не из обычного движения Rigidbody. Первая точка считается в
конструкторе и **не** отправляется RPC; последующие точки отправляются `SendPhysicsModuleRpc` с
`RpcSize = 19` (`double Time`, `RelativePosition`, `float VerticalSpeed`). Звук отскока использует
до-ударную скорость, а физический модуль получает уже после-ударную.

Сервер SLRusted после активации продолжал вызывать `simulate()` и применял `BounceTrajectory` к
текущему `last_velocity`, из-за чего первый и последующие отскоки расходились с клиентом:
клиентская позиция по RPC и позиция урона/shot-line расходились, а `RpcPlayBounce` мог дублировать
импульс.

### Исправление

- `crates/sl-game/src/grenades/scp018.rs`: добавлен `Prediction` с `prev`/`next`/`buffer`,
  `position()`, `advance()`, `precompute_next()` и `bounce_velocity()`; `ProjectileState`
  получил `flyby_position`/`flyby_time`.
- `crates/sl-game/src/grenades/mod.rs`: после активации позиция, flyby-урон и RPC идут через
  `Prediction::position()`; обычный `simulate()` прерывается сразу после активации; базовый
  `PHYSICS_RPC` не шлётся после кастомного модуля.
- Активация больше не задаёт `last_velocity` и не применяет мгновенный `BounceTrajectory`,
  как в оригинале.

Wire-факты, зафиксированные в тесте: `RpcPlayBounce` hash `57336`, `SendPhysicsModuleRpc` hash
`25953`, `RpcSize = 19`. Внутренние константы оригинала: `PRECALC_TIME = 0.2`,
`PREDICTION_STEP = 0.1`, `CAST_MARGIN = 0.04`.

### Тесты

`crates/sl-game/src/grenades/scp018.rs`:

- `client_rpc_hashes_and_payloads_match_the_14_2_9_schema`;
- `a_hard_bounce_activates_the_ball_and_starts_the_fuse`;
- `the_first_predicted_point_is_local_and_later_points_register_one_bounce`;
- `repeated_bounces_advance_the_queue_one_point_at_a_time`;
- `a_missing_server_frame_does_not_duplicate_or_rewind_predicted_positions`;
- `the_first_bounce_uses_one_reflection_and_the_sphere_cast_geometry`.

`crates/sl-game/tests/scp_throwables.rs`:

- `scp018_spawn_uses_the_extracted_full_throw_velocity_and_no_custom_physics` (initial spawn и
  полный бросок со скоростью `[0, 3, 15]`);
- `scp018_activates_on_a_hard_bounce_and_detonates_after_its_fuse`;
- `scp018_sends_the_bounce_sound_and_the_predicted_physics_rpcs` (в том числе проверка, что
  `RpcPlayBounce` не шлётся после custom physics);
- `scp018_flyby_damages_a_player_in_the_predicted_path`;
- `scp018_custom_rpcs_reach_a_late_joining_client`;
- `scp018_despawn_stops_the_predicted_module_and_keeps_the_explosion`.

## 2. Spectator: неверная политика получения HP/AHP и отсутствие полного среза

### Причина

Оригинальный `SyncedStatBase.CanReceive` для `PrivateAndSpectators` проверяет не выбранную цель,
а роль получателя: её владелец или **любой** мёртвый/spectator hub. Server SLRusted использовал
`can_receive_for_target(..., self.spectating.is_spectating(receiver, net_id))`. Из-за этого:

- spectator, смотрящий на другого игрока, не получал обновления HP/AHP выбранной цели;
- живой игрок, случайно ставший «наблюдателем» через target id, мог получить чужие приватные
  статы.

Кроме того, `SyncedStatMessages.OnRoleChanged` при входе в `SpectatorRole` отправляет новому
наблюдателю текущие и максимальные значения всех stat'ов (`mode != Private`) **всех живых
игроков**, а не только выбранной цели. `OverwatchRole` наследует `SpectatorRole`.

### Исправление

- `crates/sl-game/src/stats.rs`: удалён `can_receive_for_target`; оставлен original-подобный
  `can_receive(mode, receiver_is_owner, receiver_role)`.
- `crates/sl-game/src/session.rs`: `send_stat`/`send_stats` используют роль получателя; вынесен
  общий `stat_values_for(conn)`; добавлен `send_all_stats_to_spectator()` — аналог
  `SyncedStatMessages.OnRoleChanged`. Срез отправляется при каждом переходе в
  `SPECTATOR | OVERWATCH`, всем живым игрокам, current+max для всех `mode != Private`.
  `HOST_CONNECTION` по-прежнему пропускается: локальный игрок не получает этот срез.

Секретное состояние по-прежнему не рассылается всем: `Private` доступен только владельцу, а
`PrivateAndSpectators` — владельцу и мёртвым. Изменение только возвращает оригинальную политику,
не расширяя её до живых игроков.

### Тесты

- `crates/sl-game/src/stats.rs::every_dead_receiver_can_get_private_and_spectator_stats` —
  spectator и overwatch получают статы, живой CLASS_D — нет.
- `crates/sl-game/tests/spectating.rs::session_sends_private_stats_to_owner_and_every_spectator`
  — оба spectators получают HP, включая наблюдателя другой цели; живой владелец другой цели — нет.
- `crates/sl-game/tests/spectating.rs::entering_spectator_refreshes_every_living_players_stats`
  — полный срез при входе в spectator, повторный вход и Overwatch; проверены current и max для
  HP и публичного `AdminFlagsStat`.

## 3. Decontamination: расхождения не найдено, зафиксированы переходы и рестарт

Отдельного cancel-RPC в игре нет. Единственный сигнал остановки клиентского отсчёта — SyncVar
`_decontaminationOverride` (dirty bit `4`). На сервере `UpdateTime()` возвращается при
`Override != None`; на клиенте этого `return` нет (`NetworkServer.active == false`), а отсчёт
останавливается hook'ом SyncVar. Статусы: `None = 0` (idle/countdown), `Disabled = 1`
(cancelled), `Forced = 2` (finish).

Проверено против `DecontaminationController.cs`:

- `Start()` не ставит `RoundStartTime`, если override уже `Disabled` (вариант conformance с
  `disable_decontamination`);
- `UpdateTime()` не запускает фазы при `Forced` и `Disabled`;
- `FinishDecontamination()` каждый раз выставляет `Forced`, но `auto_decon_broadcast` и
  `_decontaminationBegun` сохраняются между рестартами — как в оригинале;
- `ServerDisableDecontamination()` снимает блокировки лифтов/дверей и эффект
  `Decontaminating` для живых игроков в LCZ;
- `KillPlayers` после cancel останавливается из-за условия `Override == Forced`, а при повторном
  `Forced` запускается заново. Остаточный `begun` в оригинале тоже сохраняется, поэтому его
  сброс не вносился.

Production-код `decontamination.rs` не менялся: найденных расхождений с клиентом нет. В
`crates/sl-game/tests/decontamination.rs` добавлены проверки:

- исходный `_decontaminationOverride == 0`;
- финальная фаза пишет `2` и включает `killing()`;
- `Status::None` и `Status::Disabled` пишут `0`/`1`, снимают `killing()`, двери и эффект;
- повторный `Forced` не даёт двойного тика: первый tick после перезапуска наносит 10,
  второй 15 (формула `max / 10 + 5 * ticks`), игрок вне LCZ не страдает;
- health и эффект не меняются после отмены.

## Ограничения и что проверить владельцу на реальном клиенте

- Клиент не запускался. Нужна визуальная проверка: траектория и звук отскоков SCP-018, отсутствие
  двойного рывка мяча, flyby-урон при late join и despawn; HUD HP/AHP у двух spectators с
  разными целями и у Overwatch; отсутствие таймера LCZ после `decontamination disable` и
  корректный рестарт.
- `sl_physics::sphere_cast` по-прежнему отличается от Unity для radius `< 0.05`: делает raycast,
  игнорирует начальный overlap и не имеет `_lastSafeOrigin`/random-direction recovery;
  `CONTACT_MARGIN = 0.003` не равен смещению на radius. Physical collision solver намеренно не
  трогался (согласование с агентом 1, отдельная область).
- Tutorial wave selection и команды Dummies не трогались.
- Исходные игровые данные в репозиторий не добавлялись; декомпиляция хранится только во временной
  папке.

## Проверки

Выполнено в клоне на ветке `fix/qa-network-spectator-scp018`:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo build --release -p slrusted
```

Все четыре команды завершились успешно, предупреждений clippy нет. Изолированные smoke-тесты
`slrusted` используют собственные ephemeral ports и не запускают игровой клиент.
