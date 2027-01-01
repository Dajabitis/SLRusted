# Original-client acceptance

## Players out of sight · works in game, as reported by the owner on 31 December 2026

Two players, and a third who watches.

1. Walk away from each other and back, inside and on the surface: the other one never appears out of
   nowhere or stands frozen where they were last seen.
2. Ride an elevator from one level to the other, together and one after the other. Meet at the doors.
3. Put on SCP-268: the other one loses sight of you, and sees you again after it ends.
4. SCP-096 rages far from its target: it finds it, and does not see who is not a target.
5. SCP-049 with a zombie, and two other SCPs: teammates keep their outlines from far away.
6. A spectator, Overwatch and SCP-079 see players on every level. Radio and intercom work between levels.

## Round restart without the wait · pending (27 December 2026)

1. `roundrestart` in the lobby, during a round and after a round has ended, several times in a row:
   the loading screen ends in the lobby each time, with the new map, and nobody is disconnected.
2. The same with a second player who is slower to load.

## Built-in map editor · pending (22 December 2026)

1. `mp create Primitive` while looking at a floor, then `mp create <schematic>`: both appear there;
   colours, lights, text and mirrored parts look as in Unity; collidable blocks are solid without
   rubber-banding, others are walk-through.
2. `mp save test`, restart the round, `mp load test`: everything returns to the same places,
   including objects in turned rooms.
3. A player who joins late sees the same map. `mp unload` clears it for everyone.
4. `mp toolgun`: the HUD appears, flashlight and aiming switch its mode, reload and drop switch the
   object, the trigger creates, selects and deletes without firing.
5. Settings → Server-specific → Map editor: pick a schematic, bind undo, grab and quick edit, use them.
6. `mp create Teleport` twice, link them with `mp modify targets add <id>`, walk in. A
   `PlayerSpawnpoint` with a role spawns that role there, facing its arrow.
7. `mp objimport <model>`, then `mp create` it: the faces look outward and close without gaps, colours
   match the materials, and it is solid. Repeat with `solid`. Drag the flat one with `mp position grab`:
   its triangles stay together. A player who joins late sees it the same.
8. `mp create Door`, then `mp modify doortype` through the types: each opens with its buttons and can be
   walked through without rubber-banding. Repeat with `requiredpermissions Checkpoints`, with and
   without the card, and drag one with `mp position grab`. Also walk through an opened garage door of
   the facility.
9. `mp create Scp079Camera`: as SCP-079, find it on the map, switch to it, then have it deleted.
   `mp create Generator`: unlock, open and engage it. `mp create TeslaGate`: it idles, shocks and kills;
   repeat after moving it. All three are solid without rubber-banding.
   `mp create Prefab`, then `mp modify prefabtype` through the types: each is visible where it stands and
   solid without rubber-banding. Open the checkpoints and the airlock, call from the phone, and walk into
   the wire, the metal gate, the sinkhole, both tantrums and the cloud. Repeat after dragging one.
10. `mp create Locker`, then `mp modify lockertype` through the types: each opens, its items lie in
   place and can be taken, and its door does not push or trap players. Repeat after
   `mp modify loot add Medkit` and `mp modify chambers all permissions None`, and after dragging it.
   `mp create Workstation`: attachments can be changed there; with `isinteractable false` it stays dark.
   Owner, ab68d298 (23 December 2026): workstations and lockers work. Not reported one by one: every
   locker type, the decoration, and both inside a schematic.
11. Load a schematic with an `Interactable` that switches an animation: the block glides, players and
   shots collide with it where it is seen, and pressing again brings it back. Walk into a `Trigger`
   with a command, and press a button that needs a keycard with and without one.
11. `mp create PlayerBlocker`, `mp modify roles add ClassD`: Class-D walks through without rubber-banding,
   other roles stop smoothly, and changing role while playing switches it. Shots and grenades pass, and
   stop with `bulletsallowed false` / `itemsallowed false`.
12. Large schematic: frame rate against the previous build. Then move it with `mp position add` and
   `mp position grab`: it glides, ends exactly where it should, and players who join meanwhile agree.
13. Load a schematic with a `CullingZone` and a `CullingParent`: blocks of the zone appear on entering and
   go a minute after leaving, also for a spectator and SCP-079. Blocks of the parent never vanish while in
   view. Repeat after `mp position grab`.

## LabAPI plugins · pending (24 December 2026)

1. `SpectatorList`, with custom DisplayKit elements allowed in the client: a watched player sees the
   list in the right place, and it goes when nobody watches.
2. `ScpSwap`: `.scpswap list`, a swap by request between two SCPs, and one to an SCP nobody plays.
3. `slforge reload slforge.labapi` during a round: texts and commands come back once, not twice.
4. `RemoteKeycard`: doors, lockers, generators and the warhead button open with the card in the bag;
   without one the door buzzes; a surface pass works once; no noticeable delay.
5. `DamageNumbers`: shoot someone; the number is right, in the right place and color, and fades.
6. `CuffedEscapeSwap`: a disarmed guard or MTF escapes as Chaos and the other way round.
7. `Stats` with its database: kills, deaths, escapes and rounds are counted once; a player with Do Not
   Track is not stored.
8. `EffectKeeper`: drink SCP-207, change role or escape: the effect goes on, on screen too, and health
   still drops; dying ends it.
9. `ScpItemBuffs`: SCP-207 hurts less than usual, and SCP-500 also ends the plugin's effects.
10. `BetterCoin`: flip coins, or use `bettercoin trigger <effect> <player>`. Look at `LiveGrenade`,
   `TrollFlash`, `PrimedVase`, `ShitPants`, `LightsOut`, `CoinRain`, `PinkCandy`, `UpsideDownScale` (also
   shoot that player) and `ScpCabinetAccess`.
11. `Disguise` with a second player: they see the other body, name color and unit, also after dying and
    coming back; it ends after a minute, on death and on a role change. No doubled body stays.
12. Health 1111 from the Remote Admin panel and with `sethp` in the console: the bar shows it.
13. `UsefulHints`, with custom DisplayKit elements allowed in the client: the cards at the bottom look
    right, slide in and out and count down (Jailbird, SCP-207, SCP-268, SCP-1576, SCP-2176); looking at
    SCP-096, hitting a teammate and killing show theirs; the texts of the other plugins still look right.
14. With the usual plugins: shooting, reloading, unloading, throwing, dropping, cuffing, candies, Tesla
    gates, SCP-106's attack, SCP-914, the warhead, a wave and the end of the round work as before.
15. `BetterCoin`'s `CoinRain`: the coins fall fast and spin. A plugin that changes a gun's attachments,
    ammo or flashlight: the gun in hand, on another player and on the ground looks and counts right.
16. With a plugin that logs events: pick up and drop ammo, armor and candies, switch the radio and its range,
   a flashlight and a weapon light, change attachments, fire an empty gun, use an elevator, a generator, the
   warhead lever and SCP-914. Each is told once, and nothing changes on screen when it is refused.
17. The same for abilities of SCP-049, 079, 096, 106, 173, 939 and 3114: a refused one starts no cooldown
   and leaves no effect on screen.
18. AdminTools: `/ghost` hides a player from another one and from the spectator list, `/model` and `/size` look right.

## Reports of players · pending (26 December 2026)

1. Report a player to the server's staff: the console answers in green, and someone with admin chat reads it.
2. With a webhook in `config_gameplay.txt`: the message arrives on Discord with names, IDs and the reason.
3. Report a cheater: the console says that the server is not verified.

## Player actions of plugins · pending (23 December 2026)

With two players: a fake role shows the other player that model with working movement and goes back on
reset; a ghost is invisible, silent nearby, missing from the spectator list and unhurt, and returns with
the same role, items and health; an explosion is seen and heard, and the death screen shows its text.

## Soft restart · partly accepted (23 December 2026)

PASS (owner, one player, 59423cef): after `sr` the client returned by itself. Pending: the same with two
players, and `stopnextround <port>` moving players to another server.

## Alpha 5 PB1 · follow-up to 604e4f70 (17 December 2026)

The owner reported 26 PASS, 2 FAIL and 4 SKIP; the private archive is
`D:/SLRusted-QA-Logs-604e4f70`. The individual rows are unavailable. These
follow-ups are NOT TESTED and do not replace the accepted cases. Record the
candidate SHA, matching PB1 build, seed, role, position, exact time, and both
attacker and observer audio/video. Compare disputed sounds with the original
PB1 server under the same conditions.

- SCP-1509: separate a hit on one player, a miss and a wall hit. Record whether
  each sound is heard by the attacker, victim and another observer. The PB1
  implementation sends a hitmarker and a flesh-hit RPC and also predicts the
  local attack animation; hearing multiple sounds alone does not identify a
  duplicate server event. Include a protected target and two targets if possible.
- Facility alarm: separately record a shot without a kill, an enemy-caused
  death, a Foundation/Scientist-caused death and an explosion, including the
  room and attacker role. Record whether the sound starts, persists, stops and
  is heard after role change or late join. PB1's death alarm and explosion
  alarm are distinct from the warhead countdown.
- Warhead: start, cancel above the inevitable-time threshold, record the
  cooldown and attempt rearming both during and after it. Record sound and
  countdown separately for an existing player and a late joiner; repeat after
  a role change. Preserve the first divergence from PB1 and exact timing.
- Gate B: record each panel's location, floor and whether it moves the cabin;
  compare with PB1 before classifying a panel as extra. At both stops, observe
  the closed and open cabin and floor doors from both sides, including the
  collision and a late observer. Record the first divergence. The archived
  motor trace contains repeated `Bridge_safety` contacts near the cabin exit;
  that observation alone does not establish the correct collider state.
- AudioLog: use a known working log on both servers. Record initial playback,
  an interaction during playback, another during the three-second cooldown,
  and a replay after cooldown. Join a second client during playback and record
  the position and continuity of audio on both clients. Check interaction out
  of reach and after a round restart; note missing fixtures as NOT TESTED.

Rust SDK modules in this revision are statically linked; the managed plugin
load/reload/unload commands do not establish native hot-reload support. A Rust
fixture must first be built and verified with the matching candidate before
claiming lifecycle, isolation or ABI evidence.

### SCP-1509 sound isolation · pending

Owner-operated only, with the same PB1 client, roles, positions and volume on
the SLRusted candidate and the matching Dedicated server. Record each client
separately, with synchronized system audio and a visible time cue. Use an
attacker A, a stationary target B and an observer C; if unavailable, mark the
missing viewpoint NOT TESTED. Keep recordings and logs private.

1. For the SLRusted run, set `SLRUSTED_SCP1509_TRACE=1` in the server process
   environment before launch. The candidate must include the trace change.
   Preserve stderr and the complete server build SHA. The trace is off by
   default and does not change item events. Dedicated has no equivalent trace.
2. With A holding SCP-1509, make individually separated swings into empty
   space, a wall and B. Use one target, no protection or other nearby sounds;
   repeat each case and record whether B survives. Repeat a lethal hit separately.
3. Capture A's first-person audio and view, C's remote view of A, and B's audio.
   Repeat with a spectator following A if a fourth client is available. Label
   the visible attack start, contact, hitmarker and every audible onset. Compare
   the same scenario and viewpoint with Dedicated, including relative timing.
4. On SLRusted correlate each swing with `scp1509 trace`: record `now`, owner,
   serial, `result`, `flesh_audio` and `direct_hitmarkers`. One line records one
   completed server swing; `flesh_audio` is the flesh RPC's bool, and
   `direct_hitmarkers` counts that handler's direct sends to A. These fields do
   not measure sounds rendered by the client or recipient packet delivery.
5. Compare the miss/wall reference with the hit: local predicted viewmodel
   sound occurs on A; the remote third-person swing belongs to C's view; a
   hitmarker and a positional flesh RPC are additional possible hit sounds.
   Do not identify a source from timing alone if waveforms overlap. A repeated
   trace line for one input, extra hitmarker/RPC in a decoded authorized local
   capture, or a reproducible A-versus-Dedicated sound difference is a separate
   finding. Preserve ambiguous cases as NOT TESTED, not PASS.

### Gate B safety collider · pending

Native pose capture required before accepting the Animator's fixed-update and
transition sampling. Owner only: use a separate offline PB1 Dedicated profile
with no Central connection; install the matching `SLOracle.dll` in that profile's
LabAPI plugin directory. Set `SLORACLE_GATE_B_ANIM=1` and `SLORACLE_OUT` to an
empty private output directory before starting the server; clear `SLORACLE_QUIT`
unless the owner wants the existing automatic shutdown behaviour. The probe
waits for map generation, then drives two Gate B trips and records late-frame
samples of the chamber, platform, safety axis, barrier, Animator state, clip
weights and fixed clock to `gate-b-animation-v1.json`. Do not run it on a live
or production server: it moves the elevator. Preserve the full output privately,
including any error if the cabin is not ready. Record the server DLL hash,
probe DLL hash, seed and tick rate. Original-client rendering and Gate A remain
separate checks.

For a candidate that actually implements the animator, capture synchronized
client video and server stderr with `SLRUSTED_ELEVATOR_TRACE=1`; record the
candidate SHA, PB1 data revision, seed, tick rate and chamber net ID. Repeat
the same observations on matching PB1 and retain the separate native evidence.
Start at each floor in turn. Record the platform and safety barrier at rest,
through departure, the shaft transfer and arrival, including the first moment
the barrier no longer blocks the exit. From both sides, check closed and open
floor-door collision; use an observer and a late joiner during a trip. Check
that the cabin floor still supports passengers. Repeat the previously accepted
Gate A control only when testing a candidate that changes shared collision or
elevator code. A render-only observation does not establish server collider
pose; collect a native time-stamped pose/collision trace before asserting exact
transition or blend parity. Mark unavailable perspectives NOT TESTED.

## Alpha 5 • PB1 • 16.12.2026: короткая приёмка владельца

**Все пункты пока CLIENT QA.** `5030e4ed` — замороженная сборка, не содержит исправлений ветки `4b0e7de0` после RC. Проверять только тот кандидат, чей манифест, хеш EXE, Host/SDK и история Git подтверждают нужные патчи. Отсутствующий патч, игрок, эталон или плагин означает «не проверено», а не PASS. Старые пути и команды запуска ниже относятся к предыдущим этапам.

**До подключения:** изолированный стенд без внешней сети и Central, отдельно подтверждённый Windows loopback для штатного транспорта. Экспериментальный `network-thread-experiment` проверяется на отдельной сборке того же SHA, не подменяет штатный режим и не включается в RC автоматически. WSL2 не подтверждает Winsock. Нужен оригинальный клиент подходящей сборки PB1. Записать SHA, версии, seed, TPS и время. Для спорных результатов повторить на эталоне PB1 в тех же условиях.

**Обозначения:** A/B/C/D/E — числовые ID из `players`, сверять заново после входа и рестарта. В консоли сервера: `forcestart` при ожидании, `/forceclass A ClassD` для назначения роли (заменить A и роль), `roundrestart` между сценариями при необходимости. Числа ниже — участники наблюдения, не лимит сервера. Не давать раунду завершиться раньше проверяемого события. Сохранять видео от первого лица и глазами второго игрока; где нужна трасса, одного видео недостаточно.

| № / патч | Участники | Действия | PASS / FAIL |
|---|---|---|---|
| 1. Winsock · `5030e4ed` | 2, ClassD + FacilityGuard | Войти напрямую, A взаимодействует с дверью и оставляет аптечку, B наблюдает. A переподключается, B двигается и подбирает аптечку. | Оба видят одну последовательность изменений без зависания; пропуск, дубль или остановка B = FAIL. Порядок ACK и возврат бюджета подтверждаются отдельно тестом транспорта. |
| 2. Предметы · `6c084193` | 2 человека + третий позже | `/give A 14`, A выбрасывает аптечку. C подключается, B подбирает, затем `roundrestart`. | Один предмет у всех, после подбора только у B, в новой сцене нет старого объекта. Дубль или призрак = FAIL. |
| 3. Reconnect · `6c084193` | 2 человека | A выходит живым и возвращается. B следит за списком и аватарами. Повторить после смены сцены. | Одна текущая запись A; старый объект, события прошлой сцены или повторное владение = FAIL. |
| 4. Late join · `5300ff63` | 2 человека + Spectator + новый D | `/scalechange B 2 3 2`; A обычного размера. D входит, сравнивает A и B. Вернуть `/scalechange B 1 1 1`. | У D верны оба размера, нет тела наблюдателя; сброс виден всем. Иначе FAIL. |
| 5. Gate A · `e526bcbd`, `5cc89991`, `a4b4abc4` | 2 человека + третий позже | Повернутая кабина: A и B вызывают её одновременно, C входит на сервер во время поездки. A выходит и замирает, B уезжает. Проверить закрытые створки. | Один рейс; одинаковая поза кабины, A не уезжает следом, сквозь закрытые двери не пройти. Рассинхрон или перенос A = FAIL. |
| 6. Витрина EWL · `7c6ad7e3`, `3acd6356` | 2 человека | A и B смотрят с разных сторон при открытии и закрытии шкафа. Сравнить положение Jailbird и 3-X, затем отображение после возврата B. | Объекты следуют своим креплениям, не плавают и не дублируются. Ошибка положения или выбора = FAIL. |
| 7. Ragdoll · `200d573c`, `72fb3a7d` | Scp3114 + человек + поздний наблюдатель | Сравнить позу тела и вращение предмета в движущейся кабине с поздним наблюдателем. Отдельно проверить превращение тела при смене облика. | Нет скачка ориентации, второго тела или смены оси при переходе. Любое из них = FAIL; точное совпадение PhysX требует Oracle. |
| 8. Анимация дробовика · `b3fae0c9`, `22a380e4` | 2 человека | Сопоставить HUD и анимацию от первого и третьего лица для полного, частичного, отменённого цикла перезарядки и смены слота. | Завершение показано один раз, HUD согласован с инвентарём. Застывшая или повторная анимация = FAIL. |
| 9. Голос SCP-127 · `4d1e2ef9` | Владелец предмета + наблюдатель | Снять таймлайн речи в покое, после промежуточной реплики и при повторном получении предмета тем же игроком. | Интервалы и адресаты по PB1, без повторного запуска звука. Лишняя реплика = FAIL; точный случайный интервал без трассы не оценивать. |
| 10. SCP-173 · `80260e3a` | Scp173 + человек + поздний C | Активировать Breakneck без взгляда, посмотреть, отвернуться, посмотреть снова. C входит во время отсчёта. | Первый взгляд запускает один отсчёт; в штатных условиях истекает через 10 с, без паузы и повторного запуска. Дубли или расхождение состояния = FAIL. |
| 11. SCP-953 · `3b823881` (таймер), `b523de95` (симулятор) | Scp953 + цель + наблюдатель; 5 для двух пар | При нулевой поправке сравнить 6 с на HUD с серверным пределом 6,5 с. В отдельном эпизоде владелец выходит в процессе захвата; после остановки тела присоединяется наблюдатель. Повторить с другой активной парой, сверить Ready в журнале. | На нового наблюдателя одна финальная поза нужного тела и актуальная вторая пара. Потеря, дубль на повторном Ready той же сессии или чужое тело = FAIL. Повторный Ready требует трассы, не заменять переподключением. |
| 12. SLForge · `e2af5183` | 2 человека + оператор, два проверенных тестовых плагина | `slforge status`, `slforge list`. Для незагруженного: `slforge load <directory>`; затем `slforge reload <id>`, `slforge unload <id>`. Проверить адресный эффект A, контрольный плагин B, повторный вход A и смену сцены. | Ровно одна реакция после reload, после unload старая исчезает и не возвращается. Нет утечки к B, второй плагин работает; старый callback, дубли или авария = FAIL. |

При первом расхождении записать номер, действие, раунд, комнату, точное время, ожидание и факт, приложить приватные логи и обе перспективы. Не публиковать идентификаторы, ключи или игровые данные.

## Dedicated 15.0 Public Beta 1 · pending owner checks

Use a matching client. Record the server build and seed. Keep the normal multiplayer sequence below separate from this seed 12345 check.

- Follow a spectator selected for the primary NTF wave. Compare the arriving player's view with an observer. Record the trigger, role assignment, rope descent and landing separately. The 14.1-second animation timer does not establish the rendered landing time.
- Check that the selected player receives one loadout, can move after landing and has no lingering Rappelling effect. Check the guard keycard with the card holstered and selected.
- Compare the Surface panel position and initial emergency generator countdown before and after a late join. Check that the display agrees across both clients.
- On Surface, verify the helicopter sequence and Gate A elevator doors, then reconnect and check for duplicated or missing objects. Report observations separately from Oracle comparisons.

## Alpha 5 - local multiplayer check (14 December 2026)

**Original client: NOT TESTED.** The owner runs this with matching offline SCP:SL 15.0.0 clients on **one PC**. Four distinct clients are needed for the full check, not five at once. If a client, role or viewpoint is unavailable, mark the affected steps NOT TESTED with the reason. Do not open the server to the network or change authentication to fill a slot.

### Baseline already measured (bots only)

[Scenario at `d3a01245`](tools/sl-bot/scenarios/multiplayer-acceptance.toml), seed `424242`, 120 TPS, 20 slots, `late_join_time = 3600` (test override, not the default). In each run: 3 initial joins + 1 late join + 1 reconnect = 5 connections, 1 disconnect, 4 active. Local evidence: `target\slbot-acceptance\run<N>\multiplayer-acceptance.json`.

| Run | Steps | Duration | Game tick p95 / p99 | Missed deadlines / samples |
|---|---:|---:|---:|---:|
| 12 | 92/92 PASS | 63.083 s | 5.792 / 5.792 ms | 8 / 7013 |
| 13 | 92/92 PASS | 62.786 s | 5.792 / 5.792 ms | 7 / 6970 |
| 14 | 92/92 PASS | 62.661 s | 5.792 / 5.792 ms | 9 / 6959 |

The bots checked roles, health, inventory, reconnect, object counts (at least 300 on late join and reconnect), distinct IDs, restart, seed and stale/duplicate object state. The tick budget was 8.33 ms, not a guarantee of zero misses. The scripts force roles and positions. They do **not** show what a client renders, how input feels, whether animations/sound agree, or prove an exact ragdoll pose. The JSON files do not attest the executable hash.

### Owner launch (Windows PowerShell)

From the unified release directory, compare `.\slrusted.exe --version` with BUILD.txt and `Get-FileHash .\slrusted.exe` with SHA256SUMS.txt. The schema and world manifest below identify the local data slice.

- schema.json — 07F8D82B084E9A84FAE4D08C60473715FF00B0FB885CEFA1880BA0B0BFF92EFF
- world_manifest.json — 6CA78453DF91E62147B0FB00FC46B48B85CCBD48A1C90FDC7B57C67002B26F51

Run `.\start-off.cmd` first. Finish both rounds and use `quit`. Repeat with `.\start-on.cmd` and verify that example.roundhooks loads. The typed log line appears once per round. During a separate disconnect check, have a living unprotected Class-D holding a medkit leave. Verify a single pickup from the observer client and collect it once. Record the build, mode, player IDs and both viewpoints.

Before joining, check the server console for schema `15.0.0`, `offline mode`, `map seed 424242` and `listening on UDP 127.0.0.1:7777 (20 slots, tickrate 120)`. On mismatch, stop with `quit` and record the discrepancy. Direct-connect locally to `127.0.0.1:7777`. Keep the same server process until both rounds finish.

### Manual sequence and expected client behaviour

Use the **server console**. Substitute the current numeric IDs from `players` (in brackets, not UserIDs) for A/B/C below; recheck after reconnect and restart. A = guard, B = first Class-D, C = picker, D = late join. Compare the acting client with another client's view. Mark PASS only for an observed match; an observed mismatch is FAIL even if the bots passed.

| ID | Do in order | PASS on original clients | FAIL examples |
|---|---|---|---|
| M1 | Join A, B and C. Use `forcestart` if waiting. Run `/forceclass A FacilityGuard`, `/forceclass B ClassD`, `/forceclass C ClassD`. Meet on clear floor. | Three unique players; matching roles, normal controls, A at 100 HP with FSP-9. | Duplicate avatar, wrong HUD/loadout or stuck intro. |
| M2 | `/give C 14`. C drops the medkit, then picks it up normally. | One floor item appears, then disappears for both views; C has exactly one medkit. | Ghost pickup, duplicate item or missing inventory update. |
| M3 | `/give B 17` (SCP-500). Wait 13 s from the last role change. A registers nonlethal FSP-9 damage on B. | B has SCP-500, stays Class-D with 0 < HP < 100; hit feedback agrees with the HP change. | Damage denied after protection, stale HP or wrong role. |
| M4 | Without further damage to B, reach zero on the ammo HUD. Reload normally and resume the damage check until B dies. | Ammo HUD, input, sound and observed reload agree. Damage works after reload. B becomes Spectator; one body and one SCP-500 drop appear. | Stuck input, animation diverges, missing or double body/drop. |
| M5 | C takes B's SCP-500. Inspect with A and B observing. | Only C owns that item; no pickup remains. B can spectate normally. | Item still usable on the floor, double grant or stale camera. |
| M6 | Join D now, before restart. Compare the scene with A at the same spot. | D receives Class-D under this fixture, despite the bot nickname `LateObserver`. Four unique players. Current body state, no already-collected SCP-500 on the floor. | D sees an old pickup, missing player or duplicate scene. |
| M7 | Disconnect C alive, then reconnect C. Check `players` and the world from both sides. | Four active, one current C as Class-D; B still Spectator. Disconnect drops/body are distinct from B's; no second live C or duplicated loot. | Ghost player, duplicated item ownership or B unexpectedly alive. |
| M8 | Run `roundrestart` with all four connected. Wait for all four to load the next scene. | Same process and seed, clean scene and HUD, no previous bodies, drops or duplicate avatars. | Stale object, client stuck loading, wrong seed or server exit. |
| M9 | Keep all four online for round two. Repeat only the start and role commands from M1 with current IDs. Before granting anything check B at 100 HP without SCP-500 and A with FSP-9. Repeat M3-M5. Finish with `quit`. | Fresh inventory, damage, reload, death and pickup work again; D remains connected until shutdown. | Carry-over, second-round-only desync or crash. |

Use the [record template](#record-template) below, one row per ID and perspective. On failure save the **first** divergent action, exact time/time zone, round, room, role and player IDs, expected vs actual HP/items, repeat count, Windows/client build, EXE SHA-256, seed/TPS and config. Keep console output, `AppData\ServerLogs\7777\Round *.txt` under the printed run folder, each affected client's `Player.log` before relaunch, and synchronized owner/observer clips. Keep evidence private; redact identifiers, keys and tokens before sharing excerpts. These cases do not sign off the separate gates below.

## Custom World · disabled generation (feature/slforge-custom-world, pending)

Server: `dist\custom-world-100e4a55\slrusted.exe` (SHA-256 `2C9878B25E08A5C7BD10E0EC0EC50C5DBF849AC626B33190668A461F8F051447`) with the bundled `slrusted.toml` (`generation = "disabled"`, loopback 7779, 120 TPS) and `data\world\custom-spawnpoints.json`. Automated evidence (wire/codecs, server raycasts, Session harness) does **not** prove rendering. Record build, client build and viewpoints per case; mark unobserved steps NOT TESTED.

- CW1: join a disabled-generation server. PASS only if loading completes, no vanilla rooms render, and your player stands at the custom spawnpoint. Record whether remote players/items appear at their true positions or collapse toward the origin (waypoint-id-0 risk).
- CW2: with a second client, build/observe the demo objects (physics-only floor and pillar are invisible but solid: walk into the pillar and onto the floor; the visual-only cube is visible but walk-through; the combined wall is both). Record each separately.
- CW3: a private visual (plugin `spawn_private_primitive` for player A) is visible to A only, never to B; after A disconnects/reconnects it does not reappear.
- CW4: forced fog (`Environment.SetFog`/zone) changes only the target player's weather; clearing restores it. Confirm no particles fall anywhere (server-controlled snowfall does not exist on the stock client — a FAIL is any claim of controllable snow, record what is actually seen).
- CW5: late join after round start and one `roundrestart`: the new round again sends seed −1, custom spawnpoints apply, and previous toys/zones/fog do not leak into the new round.
- CW6: compare the same build in vanilla mode (`generation` unset): normal facility, doors and spawns unchanged.

## December 12 beta helicopter

- Test a primary NTF wave from a passenger and observer at 120 TPS. Record arrival, per-rope dummy order, wait pose, inventory lock, release of controls, landing positions and departure after the final dummy. Compare times against a matching native run.
- Disconnect a waiting passenger and a descending passenger. Rejoin and verify no stale placement or effect. Trigger an NTF miniwave followed by another primary wave and check cleanup.
- Check Gate B stair traversal on the original map. Two empty mesh references have no triangles in the dedicated assets.

Owner-operated tests, not automated server test claims. **15.0 acceptance is pending.** Use the exact matching original 15.0 client, candidate SHA and generated data. The owner reported client availability planned for December 13, 2026; no run is claimed here. Use isolated loopback unless explicitly authorized otherwise. Record build SHA, OS, game version, seed, tickrate, exact scenario, owner/observer perspective, PASS/FAIL/NOT TESTED and logs/video when useful.

## Alpha 5 — required client gates

- [ ] At 120 TPS on loopback, record the executable SHA and defaults. Repeat with SLForge explicitly enabled. Cancel a role change during escape and revival. Check that the old role, inventory, corpse and pending UI stay consistent.
- [ ] Disconnect the SCP-953 owner during a live drag. Join before the next tick, then in a separate run join after the body settles. Verify one simulator per new hub, no duplicates on repeated Ready, distinct corpse and simulator serials and waypoint-relative orientation.
- [ ] With two observers and a late join, verify a private visual is visible only to the intended player. Disconnect, reuse the connection, restart the round and unload the plugin. Check for stale visuals and callbacks.

- [ ] Connect, authenticate in authorized scope, spawn, disconnect/reconnect, late join, round restart. Check owner vs observers and scene object lifecycle.
- [ ] Role spawn flags: human and ordinary SCP, `UseSpawnpoint` on/off; position, yaw/pitch, inventory; `ShowIntroScreen` set/cleared independently. Verify intro for owner and no unintended observer UI.
- [ ] SCP-953 camera: pounce/grapple entry, decision, return on ordinary completion; interruption by death, role change, release and disconnect.
- [ ] SCP-953 slash, fox hunt, bewitch, essence, disguise transitions, appearance, chase theme, sounds/subtitles; living and dead target drag; abandoned body freeze. Active late join and fresh join after attacker disconnect are different scenarios.
- [ ] ChaosCar: first/third-person driving visuals, settings, steering/braking, position override, exiting role, current and new observer.
- [ ] Surface ArtPass and Christmas: SZ doors, Gate A closed/open, passenger enters/exits rotated cabin, stops and cabin leaves; Gate B, Miniwave and diagonal cargo, blast gates/chopper in correct variant.
- [ ] Staff lockers (green, with a bench), in the facility and from the Map Editor: the door and the drawer open and close smoothly, the items lie inside and can be taken, ammo gives the amount shown.
- [ ] Facility: EWL and other lockers, Jailbird/3-X pickup binding while moving, open/reverse/close, accepted-item revalidation, late join/reconnect, pedestal interaction and dynamic collision.
- [ ] Physics: G-drop vertical/horizontal/stopped player, keycard/weapon/medkit, shallow passive grenade sliding, sleep/wake, death drop and ragdoll. SCP-018 initial bounce, subsequent bounce/acceleration and visible divergence. Record initial conditions separately.
- [ ] SCP-018 that passes close beside the head or between the legs does not hurt; through the body it does. Also a crouching and a running player.
- [ ] SCP-018 thrown away with T bounces and speeds up, cannot be picked up then, hurts and explodes after 80 s. Dropped from the inventory while standing it only hops a little and can be picked up.
- [ ] SCP-2176 thrown away with T shatters on the floor. Against a wall right in front it drops down, cannot be picked up and shatters after 10 s. Dropped from the inventory it can be picked up.
- [ ] SCP-244 (both jars) thrown away with T flies forward from the eyes. Dropped from the inventory it falls at the feet, and used with the mouse it is placed there and starts to smoke.
- [ ] With a plugin: `TryLaunch(8)` throws a player up without jerks, also as seen by others. In a room with weak gravity jumps are high and slow, and usual again right behind its door.
- [ ] With a plugin: a usual hitmarker, a blocked one and a big one (size 2) show in the middle of the screen, with sound and without. A spectator of that player sees them too.
- [ ] ShootingInteractions (build for 15.0): shooting a button opens doors, gates and checkpoints, a button that needs a card shows and sounds denied without one, elevators go, lockers and pedestals open with a card in the inventory, a lying frag grenade or flashbang goes off, SCP-018 starts to bounce, SCP-2176 and SCP-244 break. A hitmarker shows each time.
- [ ] Warhead on the surface: the card reader and the start button work for a player standing in front of them. With ShootingInteractions, shooting the start button (after the card and with the lever on) starts it and shooting the cancel button in the silo stops it.
- [ ] Checkpoint between Heavy and Entrance: the panes beside the doors stop players, bullets and SCP-018.
- [ ] Weapons: SCP-127 pickup voice/draw, Logicer hold LMB/full-empty reload, shotgun single missing/14 of 16/empty/interrupted reload and firing readiness. Separate animation mismatch from ammo/chamber state.
- [ ] SCP-096: face target → rage cycle (distressed/enraged/calming), TryNotToCry freeze and doubled Hume regen, left/right slaps, Charge (victim directly ahead hit; beside or behind 096 not hit; door/window in the box damaged once), PryGate kill while prying, HumeShield blocked while enraged, late join during distress, death/role-change/reconnect clearing the rage. Slap/charge through a closed door or wall must miss even in range; looking at the face through dense SCP-244 fog or in a darkened room with no light (held flashlight/firearm light on = seen) must not add a target; damaging 096, including a lethal hit, adds the attacker as a target; with movement lag, a slap may connect at the victim's claimed (recent) position and a moving 096's sphere follows the claimed pose.
- [ ] SCP-106: attack corrosion then pocket capture, last-human kill instead of capture in a started round, Stalk (submerge, hidden from healthy enemies, visible to traumatized/injured close by, vigor drain/regen), Hunter's Atlas (cost by distance, no emergence beside locked containment gates), vigor stat for owner and spectators, pocket decay/exit, passthrough slowdown at doors and glass, late spectator receiving stalk/vigor state. Walk through a closed passable door and a box-glass panel while slowed, but stay blocked by a non-passable door; a submerged SCP-106 takes no firearm/Tesla/explosion/MicroHID damage; Atlas emerges at a connector or passable door of the chosen room and never beside a Tesla gate; SCP-953 fully disguised as SCP-106 passes the same doors/glass (disguise lifecycle itself is Phase 2).
- [ ] Landline phones: interact at an idle phone to dial (other phones ring with display/sound cues, ~15 s unanswered ends LineBusy then cools down); answer at a second phone and talk both ways while standing at phones far apart (voice audible through the phone speaker, and directly only when near the speaker); walk away — the call auto-hangs after ~5 s unused and the last survivor of a two-phone call drops too; join an active call from an idle phone; hang up by interacting while alone at the phone (with two users at one phone the interact is a no-op); third phone joining keeps a three-way conference alive when one leaves; phone displays show the suffixed names (checkpoint pair `UNNAMED PHONE ALPHA/BRAVO`, repeated `THREE WAY` phones suffix in order). Submerged SCP-106 standing at a phone hears a human at another phone, but SCP-106 itself never transmits through a phone; SCP-079 uses a phone from its camera (join/leave overcon, pickup from a ringing phone, leaving by switching camera away). Late join during an active call: phone displays and the landline chat icon reflect the ongoing call. Disconnect/reconnect and round restart leave no stuck ringing or phantom registrations.
- [ ] Radio two ranges, effects, representative roles/abilities, warhead, decontamination, escape and respawn; test changed behaviours in 15.0 first.
- [ ] Shotgun damage: one close blast on a single target must not exceed the base pattern damage (MaxHits 9 of 13 pellets at 91/9 each); hitmarker size by hits/misses. Disruptor rapid fire on SCP-049-2 deals double and ignores armor; single shot through two aligned enemies divides both by the per-target divisor. A7 burns only players inside the forward sphere, capped at 20 s total.
- [ ] COM-45 triple barrel: one trigger pull fires three parallel rays from the left/centre/right barrels (±2 cm horizontal) sharing one spread direction; tracers start at the offset barrels; a target narrow enough for only one barrel takes a single bullet's damage.
- [ ] SCP-079 spawns with empty aux and must recharge before acting; at max tier with another SCP alive on the Surface it survives the warhead, loses signal for a few seconds and lands on a Surface camera; below max tier or without a safe SCP it dies to the detonation. SCP-049-2 bloodlust ramps within ~4 s of continuous sight.
- [ ] Disconnect while alive: the character dies, leaves a ragdoll and drops its inventory (`disconnect_drop: false` disables this). Stay still 90 s (or `afk_time`) without AFKImmunity: kicked with the AFK message; moving resets the timer only via constantly-check semantics.
- [ ] Fresh NTF/Chaos spawns are spawn-protected for 12 s by default (no damage from others or the environment; shooting while protected is blocked unless `spawn_protect_can_shoot`).
- [ ] Fixes from the Alpha 6 candidate: SCP-3114 leaves while strangling and the victim moves freely; its disguise drops and strangling waits; an item rides on an opening drawer to the end.
- [ ] Egg in Pterodactyl or Calagopus: import, first installation without the package, Reinstall with it, Start, the panel shows the server as running, join, Stop, Reinstall again keeps configs and plugins.
- [ ] LabAPI plugin Timers: the timers show for the dead, follow the waves and hide after a respawn. Once a client shows server-specific settings: its switch is in the menu and turns the timers off.
- [ ] LabAPI plugin ServerQueue with `max_players: 1`: the second player sees the queue text while connecting, its time goes on, and gets in when the first one leaves. The third moves up. A round restart keeps those who wait.
- [ ] LabAPI plugin CorpsesFallPocketDimension with `chance_to_drop_corpse: 1`: die in the Pocket Dimension and leave items there. Within four minutes the sound plays, a small sinkhole shows on the ceiling for four seconds, and the body falls with blood under it.
- [ ] Map editor permissions: a rank with only `ra.map-editor` opens the Remote Admin and can use `mp` and the Tool Gun, nothing else there; with `ra.FacilityManagement` alone `mp` is refused.
- [ ] Ranks: with an empty `SLForge/permissions.db` nobody has the Remote Admin and the console says what to type. After these commands the badge and the Remote Admin show without rejoining, a second player with a lighter rank cannot kick, `setgroup` or `perm` the first one, and `perm deletegroup <rank> confirm` takes badge and panel away at once.
- [ ] Server restart/reload, multi-client lifecycle, disabled CLR baseline and trusted plugin fixture if enabled; repeat affected cases on Linux when matching build exists.

Do not reopen previously accepted 14.2.9 cases unless changed or needed for a 15.0 acceptance scenario. Server tests and Oracle traces complement, not replace, these checks. Conversely client appearance does not replace strict server checks or the missing SCP-953 authoritative pose.

## Record template

| Case | Build / seed / TPS | Owner | Observer | Result / evidence |
|---|---|---|---|---|
| Example (not a result) | actual values | steps | steps | NOT TESTED |

Update this checklist and [STATUS](STATUS.md) after real owner testing. Historical detailed checklists and results are in the private documentation history archive; see [History](docs/HISTORY.md).
