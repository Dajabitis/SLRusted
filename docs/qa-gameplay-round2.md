# Gameplay QA, round 2 — Tesla, Decontamination, Tutorial (14.2.9)

Ветка `fix/qa-round2-gameplay`, база `19890ffdd3e12c1f46bec34824c361096a206e85`.
Локальные коммиты (без push и без merge в `main`):

| Коммит | Что |
|---|---|
| `ff96904` | код: Tesla, Decontamination, `role_trace`, детерминизация CASSIE-теста |

Отчёт, README, PLAN и уточнение первого отчёта по деконтаминации зафиксированы отдельным локальным
коммитом на этой ветке.

Источники фактов: декомпилированные DLL 14.2.9 (`D:\Temp\scpsl-14.2.9-decompiled`), клиентские
исходники Mirror 14.2.9 (`D:\SCP14\SCPSL-Unity`), `data/schema/schema.json` и `data/world`.
Игровой клиент не запускался: действия для Unity описаны ниже как чек-лист для владельца.

## Итоги

| № | Симптом из QA | Статус | Результат по коду |
|---|---|---|---|
| 1 | Tesla Gate: рассинхрон/жёсткий краш клиента после разряда | `PARTIALLY_FIXED` | Исправлены wire-формат `TeslaHitMsg`, источник урона и CASSIE-оверрайд; точную причину краша Unity подтвердить не удалось |
| 2 | LCZ-деконтаминация: cancel/restart не запускает часы | `FIXED_CODE_AND_TESTS` | Добавлен покадровый watchdog `ServersideSetup`, покрыт тестом позднего включения |
| 3 | Tutorial после `forcerole` уходит в Chaos/NTF | `NOT_REPRODUCED_WITH_DIAGNOSTICS` | Игровая логика не менялась: живой Tutorial не кандидат волн; добавлены диагностика и 11-й сценарий |
| 4 | Регрессии первого QA-раунда (CASSIE, Dummies, SCP-079) | `FIXED_CODE_AND_TESTS` | Полный workspace зелёный; нестабильный тест CASSIE сделан детерминированным |

Статус `FIXED` намеренно не используется ни для одной из пунктов: для Tesla нет crash-стека
реального клиента, для Tutorial нет `role_trace show` из Unity.

## 1. Tesla Gate — PARTIALLY_FIXED

### Причина

В 14.2.9 `TeslaHitMsgSerializers.Serialize` пишет `Gate` через
`NetworkWriterExtensions.WriteNetworkBehaviour`: `u32 netId` и `u8 componentIndex`; null-ссылка —
четыре нулевых байта (`TeslaHitMsgSerializers.cs:5-12`,
`Assets/Mirror/Core/NetworkWriterExtensions.cs:272-297`). Сервер читал только `u32` и отклонял
пятый байт как мусор; индекс компонента не проверялся вообще.

Кроме того, серверный `TeslaGate.ServerSideCode` запускает только корутину и `RpcPlayAnimation()`.
`TeslaGate.ServerSideWaitForAnimation()` (`TeslaGate.cs:116-143`) ждёт `windupTime`, уничтожает
tantrum-ы, ждёт `cooldownTime` и сбрасывает `InProgress` — но **не наносит урон игрокам**. Урон
находится в `TeslaGateController.ServerReceiveMessage` (`TeslaGateController.cs:15-48`): сервер
принимает сообщение клиента, проверяет distance ≤ `sizeOfTrigger * 2.2`, создаёт
`UniversalDamageHandler(Random.Range(200, 300), DeathTranslations.Tesla, cassieAnnouncement)` с
строкой `SUCCESSFULLY TERMINATED BY AUTOMATIC SECURITY SYSTEM` и субтитром
`SubtitleType.TerminatedBySecuritySystem`.

Порт же применял смертельный урон сам, в событии `Shocked` во время серверного windup, ещё до
валидированного клиентского хита. Так как `CassieAnnouncement` не является сериализуемым полем
`UniversalDamageHandler`, порт также терял CASSIE-оверрайд для терминации SCP. Наконец,
`update_tesla` вызывался до обновления состояний SCP-079/SCP-106, хотя оригинальный `FixedUpdate`
читает уже актуальные позиции и special-состояния ролей.

### Изменено

- `crates/slrusted/src/main.rs`: обработчик `TeslaHitMsg` передаёт сырой payload без ручного
  чтения `u32`.
- `crates/sl-game/src/session/tesla.rs`: декод `u32 netId + u8 componentIndex`, допустимая
  null-ссылка, отклонение укороченного/удлинённого кадра, урон только по валидированному hits;
  серверный windup только шлёт `RpcPlayAnimation`, `RpcInstantBurst` и уничтожает tantrum-ы после
  `windupTime`. Вызов `update_tesla` перенесён после обновления ролей в `session.rs`.
- `crates/sl-game/src/tesla.rs`: `validate_hit_message` сверяет не только net id и расстояние
  `2.2 × trigger_radius`, но и component index из сообщения.
- `crates/sl-game/src/damage.rs`: `Kind::Universal` несёт опциональный
  `CassieDeathOverride`, `universal_with_cassie`, константу `TESLA_ANNOUNCEMENT`; оверрайд
  намеренно **не** пишется в additional data.
- `crates/sl-game/src/session.rs`: SCP/flamingo-терминация использует CASSIE-оверрайд из
  хендлера. Остальные паттерны `Kind::Universal` обновлены в `session/cola.rs`,
  `session/scp079.rs`, `session/scp1853.rs`, `session/scp330.rs` и `tests/scp096.rs`.

### Тесты

- `native_tesla_hit_payload_is_five_bytes_and_a_null_is_four` — точные 5/4 байта и отказ старого
  четырёхбайтового не-null кадра.
- `inactive_gate_does_not_idle_or_trigger_and_hit_validation_uses_22_radius` — component-aware
  валидация и прежний радиус `2.2`.
- `tesla_cassie_override_is_server_side_only` — байты хендлера остаются
  `03 00 00 00 00 00 00 0d`, строка CASSIE в проводе отсутствует.
- Существующие `trigger_windup_burst_and_cooldown_are_distinct_events`,
  `scp106_sinkhole_and_079_never_shock_but_079_exposes_burst_hook`,
  `scp079_idles_a_gate_from_the_same_grid_cell` продолжают проходить.

### Ограничения

Жёсткий краш Unity не воспроизведён на стороне сервера: в smoke-тесте нет panic, но это не
доказывает отсутствие клиентского краша. `Player.log`/crash stack владельца нет, поэтому статус
остаётся `PARTIALLY_FIXED`. Заморозка `InactiveTime` для SCP-079 и полные ability-пайплайны 079/106 не
трогались (см. PLAN.md). CASSIE-терминация по-прежнему воспроизводится только для SCP (кроме
zombie) и последнего flamingo — как в `CassieScpTerminationAnnouncement.AnnounceScpTermination`.

### Что проверить в Unity

1. Пройти через работающие решётки несколько раз разными игроками; проверить анимацию, урон
   `200..299` и отсутствие краша/зависания после разряда.
2. Убить SCP-жертву решёткой: CASSIE `SUCCESSFULLY TERMINATED BY AUTOMATIC SECURITY SYSTEM` и
   субтитр `TerminatedBySecuritySystem` должны прийти однажды, без повтора у late join.
3. Проверить, что игрок вне летальных box'ов, SCP-079 в камере и SCP-106 в sinkhole не получают
   урон; урон не должен приходить до начала клиентской анимации разряда.
4. Если краш повторится, прислать `Player.log` и crash stack, версию клиента, время от включения
   решётки до краша и момент смерти (до/после искр).

## 2. Decontamination — FIXED_CODE_AND_TESTS

### Причина

Порт запускал часы только один раз в момент старта раунда. Если контроллер был отключён в лобби
(`Override = Disabled`) и включён уже после старта, `RoundStartTime` оставался нулевым и отсчёт не
возобновлялся. В оригинале `DecontaminationController.Update`
(`LightContainmentZoneDecontamination/DecontaminationController.cs:370-392`) каждый кадр вызывает
`ServersideSetup()`, пока `_stopUpdating == false`, и только затем `UpdateTime()`:
`if (Override == None && RoundStartTime == 0.0 && RoundStart.singleton.Timer == -1) NetworkRoundStartTime = NetworkTime.time`.
То есть включение после старта подхватывается на следующем же кадре.

### Изменено

- `crates/sl-game/src/decontamination.rs`: добавлен `ensure_started(schema, world, now,
  round_started)`; `start()` теперь его обёртка. Условия original сохранены: раунд начат,
  `stop_updating == false`, статус `None`, часы ещё не установлены.
- `crates/sl-game/src/session/decontamination.rs`: watchdog вызывается каждый кадр до
  `update`/`update_with_delta`.
- `docs/qa-network-round1.md`: уточнено, что `return` при `Override != None` есть только в
  серверной ветке `UpdateTime()`; на клиенте отсчёт останавливает hook SyncVar.

### Тесты

`lcz_is_evacuated_locked_and_decontaminated` (`crates/sl-game/tests/decontamination.rs`) теперь
отключает контроллер в лобби, стартует раунд, убеждается, что времени ещё нет, включает
контроллер и проверяет появление `RoundStartTime` на следующем кадре. Прежние проверки фаз
Idle → Countdown → Cancelled → Forced и повторного запуска остались в том же тесте.

### Ограничения

Проверка чисто серверная. Звук фаз, позиция дверей/лифтов и приветствие late join требуют
реального клиента. Экстракторы не менялись, `data/world` перегенерировать не нужно.

### Что проверить в Unity

1. В лобби отключить деконтаминацию, начать раунд, включить её снова: отсчёт должен пойти с
   корректного времени, а не с нуля и не с момента включения как с нового раунда.
2. Отменить отсчёт (`Disabled`) и принудительно завершить (`Forced`) — клиент должен остановить и
   затем возобновить свой отсчёт по SyncVar, без «залипшего» времени.
3. Подключить игрока во время отсчёта: он должен увидеть ту же фазу и услышать только актуальные
   объявления.

## 3. Tutorial → Chaos/NTF — NOT_REPRODUCED_WITH_DIAGNOSTICS

### Причина и доказательства

`WaveSpawner.CanBeSpawned` (`Respawning.Waves/WaveSpawner.cs:176-183`) возвращает true только для
`SpectatorRole` с `ReadyToRespawn`; `CalculatePriority` (`:147-164`) тоже требует
`SpectatorRole`. Живой Tutorial в список кандидатов волны не попадает ни в порту, ни в 14.2.9.

Числовой аргумент RA — это `player_id`, а не connection id: `RAUtils.ProcessPlayerIdOrNamesList`
(`Utils/RAUtils.cs:51-63`) вызывает `ReferenceHub.TryGetHub(result, ...)`. В тестовой фикстуре
`conn:2` имеет `player_id 3`, поэтому старый сценарий мог адресовать не того игрока.

Кроме того, в `tutorial_qa01` проверялась строка `new_role=Tutorial`, но `role_trace` печатает
`old->new`. Присваивание RA выглядит как `Spectator->Tutorial`, поэтому прежняя проверка была
неверной и не могла подтвердить ни баг, ни его отсутствие. Это исправлено; игровая логика ролей
не изменена.

### Изменено

- `crates/sl-game/src/role_trace.rs`: поля `previous_wave`, `active_time`, `client_ready`,
  `spawn_reason`, `note`; в выводе больше нет двусмысленности `old->new`.
- `crates/sl-game/src/session.rs`: запись новых полей и одноразовая заметка о том, как RA
  разрешил цель.
- `crates/sl-game/src/admin/commands/shared.rs`: команда `role_trace candidates` показывает для
  каждого игрока роль, `ready`, кандидат/отклонён и причину отклонения.
- `crates/sl-game/src/admin/commands/gameplay.rs`: `forcerole` помечает цель как `player_id` или
  nickname.
- `crates/sl-game/tests/ra_commands_more.rs`: исправлен критерий `tutorial_qa01` и добавлен
  `tutorial_qa11`.

### Тесты

`tutorial_qa01..tutorial_qa10` из первого раунда и новый `tutorial_qa11`: живой Tutorial в
`role_trace candidates` помечен `rejected (living role)` и ни один `candidate` не пропадает.
`trace_reports_candidate_facts_without_secrets` проверяет формат новых полей и отсутствие
Steam id/IP/токенов в логе.

### Ограничения

Без трассировки из настоящего клиента статус остаётся `NOT_REPRODUCED_WITH_DIAGNOSTICS`. Если
 Unity покажет событие волны с живым Tutorial или `respawn_queue=false`, баг нужно переоткрыть.
Если Tutorial умер и стал Spectator с `respawn_queue=true`, волна обязана выдать Chaos/NTF — это
ожидаемое поведение original.

### Что проверить в Unity

1. В серверной консоли: `role_trace on`, `role_trace clear`; подключить двух игроков и
   сохранить вывод `players` (соответствие `player_id` и ника).
2. `forcerole <player_id> Tutorial`, затем `role_trace candidates`: живой Tutorial должен быть
   `rejected (living role)`, Ready-зрители — `candidate`.
3. `wave spawn chaos true` и `wave spawn ntf true`; `role_trace show wave` не должен содержать
   событий с этим игроком как целью. Ожидаемая строка RA: `Spectator->Tutorial ... note=ra_target_by_player_id`.
4. Прислать **полный** вывод `role_trace show` (не только строки с wave), `role_trace candidates`
   и `players`. По строке `old->new` можно однозначно отличить волну от RA и от SCP-1509.

## 4. Регрессии первого раунда

Полный прогон `cargo test --workspace --no-fail-fast --jobs 1` зелёный: тесты SCP-079 lock,
`$9` Dummies, flashlight, генераторы/CASSIE, `ammo_armor`, `loadout_commands`, soak и smoke не
регрессировали. В `crates/sl-game/src/cassie.rs` два теста CASSIE получили
`glitch_scale = 0.0`: планировщик случайно вставлял `$STUTTER_x_y_z` между словами и делал
проверку длительности нестабильной. Это только детерминизация теста, не изменение озвучки;
звук и субтитры по-прежнему требуют `NEEDS_REAL_CLIENT_QA`.

## Проверки

- `cargo fmt --all --check` — exit `0`.
- `cargo clippy --workspace --all-targets -- -D warnings` — exit `0`, без предупреждений.
- `cargo test --workspace --no-fail-fast --jobs 1` — exit `0`, 1374 успешных теста, `0 failed`.
  Параллельный прогон на этой машине может упасть из-за `LNK1102: недостаточно памяти`;
  `--jobs 1` работает стабильно.
- `cargo build --release -p slrusted` — exit `0`.
- Ручной smoke релизного бинарника: loopback-порт `51799`, `--offline`, seed `12345`,
  отдельный `-appdatapath`; сервер завершён командой `quit` с кодом `0`. Порт владельца не
  использовался, клиент не запускался, чужие процессы не завершались.

Экстракторы не менялись, `data/` не перегенерировано и в коммиты не попало. Push и merge не
выполнялись.
