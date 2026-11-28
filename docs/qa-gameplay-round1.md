# Client QA, round 1 — gameplay findings (14.2.9)

Ветка `fix/qa-gameplay-ra-round1`, база `2b0d15adb3f6d139703e8e20e2350825ca0fcbf5`.
Локальные коммиты (без push и без merge в `main`):

| Коммит | Что |
|---|---|
| `33bcea2` | баг №1 — точечный lock SCP-079 |
| `cde17f3` | баги №2/№3 — regression-тесты |
| `e11a2fb` | баг №4 — кнопка ToggleFlashlight |
| `c898289` | баг №5 — генераторы и CASSIE |
| `2ae211e` | первый отчёт QA |
| `5d250ef` | second pass: opt-in `role_trace` |
| `a7077d1` | second pass: 10 сценариев Tutorial |
| `c13720b` | second pass: порядок слотов инвентаря и точный `$9` |
| `7c97619` | second pass: полная последовательность CASSIE |
| `3b2ad2f` | second pass: промежуточное исправление free-list |
| `36fb331` | second pass: разреженная модель слотов инвентаря |
| `df03134` | second pass: устойчивый к stutter тест CASSIE |

Документация обновлена отдельным коммитом после код-фиксов. Источники фактов: декомпилированные
DLL 14.2.9 (`D:\Temp\scpsl-14.2.9-decompiled`), `data/schema/schema.json`, `data/world`,
исходники клиента 14.2.9 в `D:\SCP14\SCPSL-Unity`. Игровой клиент не запускался: проверка в Unity
описана ниже как чек-лист для владельца.

## Итоги

| № | Симптом из QA | Статус |
|---|---|---|
| 1 | SCP-079 запирает обе створки ворот / соседние двери | `FIXED_CODE_AND_TESTS` |
| 2 | Tutorial после `forcerole` уходит в Chaos/NTF волну | `NOT_REPRODUCED_WITH_DIAGNOSTICS` |
| 3 | Неверный порядок кнопок Dummies | `FIXED_CODE_AND_TESTS` |
| 4 | Кнопка flashlight видна без установленного attachment | `FIXED_CODE_AND_TESTS` |
| 5 | Генераторы не озвучиваются / CASSIE без субтитров | `NEEDS_REAL_CLIENT_QA` |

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

## 2. Tutorial и волны — NOT_REPRODUCED_WITH_DIAGNOSTICS

`WaveSpawner.CanBeSpawned` требует `SpectatorRole.ReadyToRespawn`; живой Tutorial в этот фильтр
не попадает, поэтому Chaos/NTF волна его не трогает. Первый отчёт объясняется неверным адресатом
RA: числовой `target` — это `player_id`, а не connection id. В двух-игровой фикстуре conn 1 имеет
player id 2, conn 2 — player id 3.

Добавлен `forcerole_tutorial_is_not_reassigned_by_a_spawn_wave` в
`crates/sl-game/tests/ra_commands_more.rs`: `forcerole <id> Tutorial`, затем принудительные
Chaos- и NTF-волны — роль остаётся `role::TUTORIAL` (14); повторный `forcerole` идемпотентен.
Во втором проходе добавлены десять сценариев `tutorial_qa01..tutorial_qa10` и диагностика
`role_trace`. **Код игровой логики не менялся**: поведение совпадает с original. Если в Unity
trace покажет волну с `new_role=Tutorial` у живого игрока, статус нужно переоткрыть.

## 3. Порядок кнопок Dummies — FIXED_CODE_AND_TESTS

`Inventory.PopulateDummyActions` в 14.2.9 для каждого предмета даёт сначала блок
`<ItemType> (#<serial>)` с действиями, затем блок `<ItemType> (ANY)` с действиями; после всех
предметов идут группы движения/роли (`MouseLook` и т.д.). Отдельных групп `All Radios` /
`Weapons` в этой версии нет — клиентский `RaDummyActions` запрашивает список именно в таком
порядке.

Первый тест `dummy_action_catalogue_keeps_each_item_block_before_movement_groups` проверял только
такой порядок. Во втором проходе выяснилось, что сервер терял порядок после удаления предмета:
`UserInventory.Items` в .NET — это `Dictionary`, который переиспользует последнюю свободную ячейку
(LIFO), а порт хранил уплотнённый `Vec` и отдельный список индексов. После полного сброса
инвентаря индексы становились недействительными и могли вызвать panic.

Изменено:

- `c13720b`: LIFO-переиспользование слота при `removeitem`/`give`; точный wire-тест `$9`.
- `3b2ad2f`, `36fb331`: разреженная модель `slots: Vec<Option<(u16, i32)>>` + компактный
  `items`; `release_item` и подбор пикапа идут через те же `remove_item`/`insert_item`.
- Полный сброс (`ServerGrantLoadout(reset: true)`, `strip`) создаёт **новый** dictionary, поэтому
  новый loadout добавляется в порядке определения, как в C#.

### Точный `$9` Dummies payload (second pass)

Тест `dummy_panel_wire_format_and_client_button_order` сверяет строку побайтово (`<net_id>`
подставляется из сетевого объекта):

```text
$9 $9 ***<net_id>,___MouseLook,CurrentHorizontal-1,CurrentHorizontal+1,CurrentVertical-1,CurrentVertical+1,CurrentHorizontal-10,CurrentHorizontal+10,CurrentVertical-10,CurrentVertical+10,CurrentHorizontal-45,CurrentHorizontal+45,CurrentVertical-45,CurrentVertical+45,CurrentHorizontal-180,CurrentHorizontal+180,CurrentVertical-180,CurrentVertical+180,___Motor,Walk left 0.05m,Walk right 0.05m,Walk forward 0.05m,Walk back 0.05m,Walk left 0.2m,Walk right 0.2m,Walk forward 0.2m,Walk back 0.2m,Walk left 0.5m,Walk right 0.5m,Walk forward 0.5m,Walk back 0.5m,Walk left 1.5m,Walk right 1.5m,Walk forward 1.5m,Walk back 1.5m,___FpcJumpController,Jump,
```

Ответ Remote Admin: байт флагов `1`, big-endian `u32` длины, затем UTF-8 текста. Клиент не
сортирует группы: реальный порядок кнопок — `MouseLook` → `Motor` → `FpcJumpController`, первая
`CurrentHorizontal-1`, последняя `CurrentVertical+180`. Тест
`dummy_item_group_order_follows_dictionary_slot_reuse_after_drop_and_give` проверяет LIFO-слоты
после `removeitem` + `give`; `full_inventory_reset_keeps_dictionary_slots_valid` и soak с 100
сменами роли защищают от старого panic.

## 4. Flashlight без attachment — FIXED_CODE_AND_TESTS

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

## 5. Генераторы и CASSIE — NEEDS_REAL_CLIENT_QA

`Scp079Recontainer.PlayAnnouncement` использует обычный `CassieAnnouncement`, поэтому:

- текст из конфига в нижнем регистре проходит через очередь и `CassieAnnouncement.OnStartedPlaying`
  переводится в верхний регистр;
- английский subtitle клиент берёт из `Translations/en/Subtitles.txt`, сервер шлёт только
  `SubtitleType` и dataset strings;
- `GeneratorsActivated` несёт **два** optional data string (`engaged`, `total`), а не один;
- background кодируется как `mode + 127` (`SubtitleMessageExtensions`), а не битовой маской:
  `TRANSLATION (3) + BACKGROUND (127) = 130`.

Первый проход (`c898289`) перенёс объявления в очередь. Второй проход (`7c97619`) закрыл
полную последовательность recontainment:

- `Announcement::recontainment` и `Finished::Recontain`: overcharge стартует по колбэку
  `OnFinishedPlaying`, а не по оценке speaking time; `COUNTDOWN_SPEAKING_TIME` удалён;
- `RECONTAIN_MIN_DELAY = 3.0` для отложенного варианта (`Cassie079RecontainAnnouncement.MinDelay`);
- failure-строка отправляется **до** `UnlockHcz`, как в `EndOvercharge`;
- `Action::GatesPassableFor106` делает ворота проходимыми для SCP-106, когда все генераторы
  включены;
- recontainment-убийство использует `RecontainmentDamageHandler` с id `0`;
- CASSIE не реплицируется: Late Join не получает уже проигранные строки.

Тест `full_recontainment_cassie_sequence_reaches_ready_clients_and_not_late_joins` в
`crates/sl-game/tests/scp079.rs` проверяет progress → countdown → overcharge → failure → cooldown
→ получателей и отсутствие повтора для позднего игрока. Тест
`generator_announcements_play_from_the_queue_with_translated_subtitles` проверяет верхний регистр
и обе строки данных; `df03134` убрал ложное падение, когда планировщик слов вставляет
`$STUTTER_x_y_z` между `GENERATORS` и `ACTIVATED`.

### Проверенный CASSIE payload

Сообщение `Cassie.CassieTtsPayload`, raw mode `130` (`TRANSLATION` + `BACKGROUND`), только для
готовых клиентов:

| Часть | `SubtitleType` | Data |
|---|---|---|
| progress | `15` `GeneratorsActivated` | `["<engaged>", "<total>"]` |
| все включены | `16` `AllGeneratorsEngaged` | `[]` |
| countdown | `17` `OverchargeIn` | `[]` |
| failure | `18` `OperationalMode` | `[]` |

Текст в верхнем регистре: `GENERATORS ACTIVATED` / `ALLGENERATORSENGAGED`, `OVERCHARGE...`,
`OPERATIONAL MODE`. Сетевая и игровая логика имеет статус `FIXED_CODE_AND_TESTS`; произношение,
задержки клипсов и субтитры в Unity требуют `NEEDS_REAL_CLIENT_QA`.

## Second pass — unresolved gameplay bugs

| Найденное | Статус | Что сделано |
|---|---|---|
| Tutorial после `forcerole` | `NOT_REPRODUCED_WITH_DIAGNOSTICS` | 10 сценариев + `role_trace`; код не менялся |
| Dummies `$9` и слоты инвентаря | `FIXED_CODE_AND_TESTS` | точный wire, LIFO, разреженные слоты |
| Panic при повторной смене роли | `FIXED_CODE_AND_TESTS` | полный сброс создаёт новый dictionary; soak 100 циклов |
| CASSIE recontainment: логика и wire | `FIXED_CODE_AND_TESTS` | callback, delay, порядок failure/unlock, gates, handler id 0 |
| CASSIE: звук/субтитры в Unity | `NEEDS_REAL_CLIENT_QA` | нужен реальный клиент владельца |
| Ложное падение теста из-за stutter | `FIXED_CODE_AND_TESTS` | проверяем два слова отдельно |

### `role_trace` (для повтора в Unity)

Опциональная диагностика выключена по умолчанию и доступна только с правом
`SERVER_CONSOLE_COMMANDS`:

```text
role_trace on
role_trace clear
role_trace show [filter]
role_trace off
```

`show` печатает последние 50 событий; фильтр ищет по source, reason и имени роли. Формат строки:

```text
   12.500 net:2/player:2/conn:1 Spectator->ChaosRifleman source=wave reason=chaos wave=chaos phase=lobby respawn_queue=true
```

Записываются только локальные данные: время, стабильный net/player/conn id, старая и новая роль,
источник и причина смены, активная волна, фаза раунда и участие в очереди респавна. Никаких
Steam id, токенов, IP или секретов в лог не попадает. Запись делается до вставки новой роли в
`self.roles`, поэтому `old_role` и `respawn_queue` соответствуют моменту решения волной.

## Проверки

- `cargo fmt --all --check` — exit 0, чисто.
- `cargo clippy --workspace --all-targets -- -D warnings` — exit 0, без предупреждений.
- `cargo test --workspace --no-fail-fast` — exit 0. После `36fb331` первый прогон показал только
  ложное падение `generator_announcements_play_from_the_queue_with_translated_subtitles` из-за
  stutter; `df03134` исправил assertion, повторный полный прогон зелёный. Ранее падавшие
  `ammo_armor`, `loadout_commands`, `soak`, `smoke`, `scp079` проходят.
- `cargo build --release -p slrusted` — exit 0.
- Ручной smoke релизного бинарника: loopback-порт `51201`, `--offline`, seed `12345`; `role_trace
  on` и `role_trace show` выполнились, сервер завершён командой `quit` с кодом 0. Порт владельца
  не использовался, клиент не запускался, чужие процессы не завершались.

Экстракторы не менялись, заново генерировать `data/` не нужно; данные из `data/` в коммиты не
попали. Push и merge не выполнялись.

## Чек-лист проверки в Unity-клиенте (делает владелец)

1. **SCP-079 lock.** Встать SCP-079, выбрать камеру у двустворчатой двери, нажать Lock.
   Должна заблокироваться только адресуемая створка; вторая остаётся открываемой. Затем
   `lockdown` комнаты — блокируются все двери комнаты (старое поведение сохранено).
2. **Tutorial.** Включить `role_trace on` в серверной консоли. Два игрока;
   `forcerole <player_id> Tutorial` (у второго id = 3), затем `wave spawn chaos true` и
   `wave spawn ntf true`. Tutorial остаётся Tutorial; `role_trace show wave` не должен содержать
   события с `new_role=Tutorial` для живого игрока. Если Tutorial умер и стал Spectator с
   `respawn_queue=true`, волна обязана выдать Chaos/NTF — это ожидаемое поведение.
3. **Dummies.** Открыть панель Dummies. Точный порядок: `MouseLook` → `Motor` →
   `FpcJumpController`; первая кнопка `CurrentHorizontal-1`, последняя `CurrentVertical+180`.
   Предметы идут блоками `<ItemType> (#serial)` → `<ItemType> (ANY)` в порядке слотов
   `UserInventory.Items`; после `removeitem` и повторного `give` новый предмет занимает
   последнюю освобождённую ячейку. Групп `All Radios` / `Weapons` в 14.2.9 нет.
4. **Flashlight.** Дать игроку пистолет без flashlight: кнопки `ToggleFlashlight` нет.
   Установить flashlight — кнопка появляется на следующем кадре обновления панели; снять —
   исчезает. Команда без attachment не включает свет.
5. **Генераторы / CASSIE.** Включить все генераторы: progress `GENERATORS ACTIVATED` с данными
   `engaged/total` и `ALLGENERATORSENGAGED`, mode 130 и английские субтитры; ворота становятся
   проходимыми для SCP-106. Разбить стекло активатора: countdown ждёт своей очереди, overcharge
   начинается только после окончания озвучки; failure `OPERATIONAL MODE` звучит до снятия
   NoPower с дверей; после этого свет и двери возвращаются. Подключившийся после конца
   последовательности игрок не должен услышать старые строки.

## Открытые вопросы

- По №2: нужен `role_trace show wave` из Unity с корректным `player_id`. Если есть событие волны
  с живым Tutorial или `respawn_queue=false` — переоткрыть баг.
- По №3: какой именно клиентский экран сравнивался и какая версия клиента? Текущий `$9`
  зафиксирован побайтово для 14.2.9; при другом порядке нужен скриншот.
- По №5: `$spacing_0.8` из `data/world/mapgen.json` не является валидным модификатором C#
  (`SPAC`, а не `SPACING`). Это конфигурационная проблема аудио, не путь отправки CASSIE;
  в этом изменении она не трогалась. Визуальная и звуковая приёмка остаётся за владельцем.
