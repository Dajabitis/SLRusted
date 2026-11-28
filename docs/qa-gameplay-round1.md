# Client QA, round 1 — gameplay findings (14.2.9)

Ветка `fix/qa-gameplay-ra-round1`, база `2b0d15adb3f6d139703e8e20e2350825ca0fcbf5`.
Локальные коммиты (без push и без merge в `main`):

| Коммит | Что |
|---|---|
| `33bcea2` | баг №1 — точечный lock SCP-079 |
| `cde17f3` | баги №2/№3 — regression-тесты, не воспроизведено |
| `e11a2fb` | баг №4 — кнопка ToggleFlashlight |
| `c898289` | баг №5 — генераторы и CASSIE |

Источники фактов: декомпилированные DLL 14.2.9 (`D:\Temp\scpsl-14.2.9-decompiled`),
`data/schema/schema.json`, `data/world`, исходники клиента 14.2.9 в `D:\SCP14\SCPSL-Unity`.
Игровой клиент не запускался: проверка в Unity описана ниже как чек-лист для владельца.

## Итоги

| № | Симптом из QA | Вердикт |
|---|---|---|
| 1 | SCP-079 запирает обе створки ворот / соседние двери | **Исправлено** |
| 2 | Tutorial после `forcerole` уходит в Chaos/NTF волну | **Не воспроизведено**, добавлен regression-тест |
| 3 | Неверный порядок кнопок Dummies | **Не воспроизведено**, добавлен regression-тест |
| 4 | Кнопка flashlight видна без установленного attachment | **Исправлено** (соответствует original) |
| 5 | Генераторы не озвучиваются / CASSIE без субтитров | **Исправлено** |

## 1. SCP-079: lock применялся ко всему объекту

`DoorVariant.ServerChangeLock` в original меняет `NetworkActiveLocks` только на том `DoorVariant`,
который клиент адресует сетевым id. В порту `Session::queue_scp079_lock` ставил флаг через
объектный `DoorOp::ChangeLock`, который обходит все компоненты двери и зеркального потомка.
Из-за этого блокировались обе створки шлюза и вложенные двери.

Изменено:

- `crates/sl-game/src/doors.rs`: `DoorOp::ChangeLockSingle`, `Doors::change_lock_single_first`,
  `Doors::component_locks` для инспекции состояния каждого компонента.
- `crates/sl-game/src/session/facility.rs`, `crates/sl-game/src/session/scp079.rs`: Ability
  использует новый путь; **room lockdown и recontainer остаются object-wide**, как в C#.

Тесты `crates/sl-game/tests/scp079.rs`:
`targeted_lock_changes_only_one_component_of_a_multi_leaf_door`,
`locking_one_door_leaves_the_other_doors_of_the_room_unlocked`; существующие
`door_toggle_lock_and_blackout_act_on_the_facility`, `lockdown_closes_and_locks_the_room_then_releases`,
`recontainer_overcharge_kills_079_and_locks_hcz` продолжают проходить.

## 2. Tutorial и волны — не воспроизведено

`WaveSpawner.CanBeSpawned` требует `SpectatorRole.ReadyToRespawn`; живой Tutorial в этот фильтр
не попадает, поэтому Chaos/NTF волна его не трогает. Первый отчёт объясняется неверным адресатом
RA: числовой `target 2` — это host (conn 1), а второй игрок — `target 3` (player id 3, conn 2).

Добавлен `forcerole_tutorial_is_not_reassigned_by_a_spawn_wave` в
`crates/sl-game/tests/ra_commands_more.rs`: `forcerole <id> Tutorial`, затем принудительные
Chaos- и NTF-волны — роль остаётся `role::TUTORIAL` (14); повторный `forcerole` идемпотентен.
**Код не менялся**, потому что поведение уже совпадает с original.

## 3. Порядок кнопок Dummies — не воспроизведено

`Inventory.PopulateDummyActions` в 14.2.9 для каждого предмета даёт сначала блок
`<ItemType> (#<serial>)` с действиями, затем блок `<ItemType> (ANY)` с действиями; после всех
предметов идут группы движения/роли (`MouseLook` и т.д.). Отдельных групп `All Radios` /
`Weapons` в этой версии нет — клиентский `RaDummyActions` запрашивает список именно в таком
порядке.

Добавлен `dummy_action_catalogue_keeps_each_item_block_before_movement_groups` в
`crates/sl-game/tests/ra_commands_more.rs`: две вещи (Medkit, Coin) дают четыре блока в порядке
serial → ANY для каждого, группы движения после них, агрегатов нет.
**Код не менялся**; если в отчёте была другая панель/версия, нужен скриншот для сверки.

## 4. Flashlight без attachment

В original `FlashlightAttachment.EquipUpdate` опрашивает клавишу, только когда flashlight
установлен. Клиент поэтому не показывает `ToggleFlashlight` в панели Dummies без attachment;
сервер всё равно отклоняет команду. Нельзя гейтить `Key::ToggleFlashlight` глобально: тот же
ключ используют abilities ролей.

Изменено `crates/sl-game/src/session/dummies.rs`: `dummy_key_advertised` проверяет
`AttachmentTable::is_enabled(code, flashlight_sync_id)` для firearm'а; регистрации ключей
пересобираются и прореживаются при снятии attachment.

Тесты: `dummy_flashlight_button_requires_the_mounted_attachment` (`ra_commands_more.rs`) —
кнопка появляется после установки и исчезает после снятия;
`flashlight_command_is_ignored_without_the_mounted_attachment` (`flashlight.rs`) — сервер не
шлёт RPC переключателя.

## 5. Генераторы и CASSIE

`Scp079Recontainer.PlayAnnouncement` использует обычный `CassieAnnouncement`, поэтому:

- текст из конфига в нижнем регистре проходит через очередь и `CassieAnnouncement.OnStartedPlaying`
  переводится в верхний регистр;
- английский subtitle клиент берёт из `Translations/en/Subtitles.txt`, сервер шлёт только
  `SubtitleType` и dataset strings;
- `GeneratorsActivated` несёт **два** optional data string (`engaged`, `total`), а не один;
- background кодируется как `mode + 127` (`SubtitleMessageExtensions`), а не битовой маской:
  `TRANSLATION (3) + BACKGROUND (127) = 130`.

Изменено:

- `crates/sl-game/src/announcements.rs`: `Part.data: Vec<String>`, именованные константы
  `announcements::mode::*`;
- `crates/sl-game/src/session/scp079.rs`: `R::Announce` через `cassie_enqueue` вместо прямой
  отправки пакета; `R::EngageAll` через `Session::engage_all_generators`;
- `crates/sl-game/src/session/objectives.rs`, `src/session.rs`, `src/cassie.rs`: новые вызовы и
  обновлённые литералы `Part`.

Тест `generator_announcements_play_from_the_queue_with_translated_subtitles` в
`crates/sl-game/tests/scp079.rs` проверяет верхний регистр, режим `130`, обе строки данных
у `GeneratorsActivated` и пустые данные у `AllGeneratorsEngaged`. В фикстуру добавлены
`world/cassie.json` и prefab генератора; тест пропускается, если извлечённых данных нет.

## Проверки

- `cargo fmt --all --check` — чисто.
- `cargo clippy --workspace --all-targets -- -D warnings` — без предупреждений.
- `cargo test --workspace --no-fail-fast` — все тесты прошли.
- `cargo build --release -p slrusted` — успешно.

Smoke-тесты из workspace поднимают сервер на ephemeral-портах; вручную игровой порт владельца
не использовался, процессы других агентов не завершались. Экстракторы не менялись, заново генерировать
`data/` не нужно; данные из `data/` в коммиты не попали.

## Чек-лист проверки в Unity-клиенте (делает владелец)

1. **SCP-079 lock。** Встать SCP-079, выбрать камеру у двустворчатой двери, нажать Lock.
   Должна заблокироваться только адресуемая створка; вторая остаётся открываемой. Затем
   `lockdown` комнаты — блокируются все двери комнаты (старое поведение сохранено).
2. **Tutorial。** Два игрока; `forcerole <player_id> Tutorial` (у второго id = 3), затем
   `wave spawn chaos true` и `wave spawn ntf true`. Tutorial остаётся Tutorial.
3. **Dummies.** Открыть панель Dummies с двумя предметами: ожидается
   `Medkit (#serial)` → действия → `Medkit (ANY)` → действия → `Coin (#serial)` →
   `Coin (ANY)` → действия → группы движения. Групп `All Radios` / `Weapons` нет.
4. **Flashlight.** Дать игроку пистолет без flashlight: кнопки `ToggleFlashlight` нет.
   Установить flashlight (`give`/attachment preset) — кнопка появляется на следующем кадре
   обновления панели; снять — исчезает. Команда без attachment не включает свет.
5. **Генераторы.** Включить все генераторы вручную или через перезагрузку: CASSIE говорит
   `GENERATORS ACTIVATED` (в верхнем регистре) с фоновым режимом и английскими субтитрами
   с числами `engaged/total`; в конце — `ALLGENERATORSENGAGED`.

## Открытые вопросы

- По №2: уточнить id цели в исходном отчёте; при повторе с корректным player id и игроком в
  spectators — переоткрыть.
- По №3: какой именно клиентский экран сравнивался и какая версия клиента? Нужен скриншот,
  если порядок отличается от 14.2.9.
- По №5: `$spacing_0.8` из `data/world/mapgen.json` не является валидным модификатором C#
  (`SPAC`, а не `SPACING`). Это конфигурационная проблема аудио, не путь отправки CASSIE;
  в этом изменении она не трогалась.
