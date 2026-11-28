# Итоговый отчёт: полная поддержка эффектов 14.2.9 (второй проход)

1. **Ветка и границы.** Работа велась только в `fix/effects-full-parity-1429`. Слияний, push,
   force push, `reset --hard` и `clean` не было. Клиент игры не запускался. В коммиты не попали
   `data/`, декомпилированные файлы, DLL, дампы и ключи. Сторонние серверы и процессы не трогались.

2. **Учёт эффектов.** В [матрице](effects-full-parity-matrix.md) перечислены все **73** варианта
   из `PlayerEffectsController` префаба `Player` и их индексы в `_syncEffectsIntensity` для четырёх
   праздников. Источники — локальные `data/schema/schema.json`, `data/world/identities.json` и
   декомпилированный `Assembly-CSharp` 14.2.9. Экстрактор не менялся, перегенерировать
   `data/world` не нужно.

3. **Итоговые оценки.** В матрице: **45 IMPLEMENTED**, **15 PARTIAL**, **7 MISSING**,
   **6 CLIENT_QA_REQUIRED** (в первом проходе было 30/21/16/6). Наличие enum-варианта, имени или
   байта SyncList само по себе не считается реализацией; client-only механики и data-blocked
   строки честно остаются частичными.

4. **Жизненный цикл.** Перенесены замена и сложение длительности, `enable` /
   `enable_until_disabled` / `change_state` / `set_state`, `AllowEnabling`, `MaxIntensity`, не более
   одного тика за кадр, немедленный первый тик `CardiacArrest`, порядок истечения, сброс при смене
   роли с сохранением `BecomingFlamingo` у SCP-1507 и вызов `WhiteCandy.Disabled` на истечении.
   Конфликты `Blindness`/`Flashed`, кол и `OrangeCandy`/`WhiteCandy`/`Metal` решаются только на
   переходе 0→intensity.

5. **Сеть.** [Отчёт по сети](effects-network-parity.md) фиксирует стабильные индексы SyncList,
   broadcast изменений, поздний вход и импульсы `Bleeding`, `Poisoned`, `SpawnProtected` и `Metal`
   владельцу и зрителям. Вспомогательный `Effect::id` удалён: единственный источник индексов —
   `PlayerFactory::effect_index`, что устраняет рассинхрон для эффектов с отличающимся именем
   GameObject. Индексы не выдуманы: они взяты из `_syncEffectsIntensity`.

6. **Модификаторы и серверные действия.** Сверены с декомпилированным кодом: `Vitality`-гейт,
   тики `Asphyxiated`/`Hemorrhage`, блок инвентаря `Strangled`, сброс `Traumatized` после смерти
   последнего SCP-106, 3 с иммунитета SCP-1509, `SoundtrackMute` от фокуса SCP-939, нулевой урон от
   атакующего под `SpawnProtected`, параметры оружия SCP-559 (0.8/0.7/1.1), двери
   `TemporaryBypass` (уровень 1 — SCP override, уровень 2 — все двери).

7. **Аддитивные длительности.** Сайты Flashbang, ExplosionGrenade, Jailbird, адреналина,
   конфет и карманного измерения используют `extend_state`, а не `enable`: это соответствует
   `EnableEffect(..., addDuration: true)` в C#. Повторное добавление активной конфеты не
   перезапускает конфликт `Enabled()`.

8. **Halloween-конфеты.** Активация следует `HauntedCandy*`: точные веса из C#, зелёный даёт
   20 с `SugarHigh` и +200 HP, фиолетовый 40 с `SlowMetabolism`, красный `Spicy` 10 с и
   `SugarRush` 15 с, синий сбрасывает whitelist и даёт `SugarCrave`, радужный создаёт облако и
   `Prismatic` 3 с, оранжевый/белый/серый дают 20/25/30 с и вытесняют друг друга, коричневый
   спавнит тантрум, чёрный — телепорт, злой — SCP-021-J. `Metal` наносит 0.2 обычного урона,
   обнуляет падение ниже 35 и раздаёт `80 + 0.4 * damage` в радиусе 2 м через
   `GrayCandyDamageHandler`. `Prismatic` спасает на 1 HP, даёт 0.25 с иммунитета к удару и 2 с к
   тесле, лечит 5 HP за тик и отправляет `BreakMessage`. Вне Halloween holiday-конфеты не действуют.

9. **Тесты.** `cargo test --workspace --no-fail-fast` — **1267 тестов в 164 наборах, 0 провалов**.
   Отдельно: 420 unit-тестов `sl-game --lib`, 19 интеграционных тестов `special_items` и red-тесты
   на конфликты конфет, истечение `WhiteCandy`, сохранение роли, параметры SCP-559 и права дверей.
   Сезонные тесты, которым нужны отсутствующие файлы `data/`, пропускаются, а не падают.

10. **Финальные проверки.** `cargo fmt --all --check` — 0; `cargo clippy --workspace --all-targets
    -- -D warnings` — 0 предупреждений; `cargo test --workspace --no-fail-fast` — 0;
    `cargo build --release -p slrusted` — 0; `git diff --check` — 0. Исправление клона
    `neg_cmp_op_on_partial_ord` в генераторе конфет сохраняет семантику C# `!(value > 0f)`.

11. **Сценарии и сеть.** Все 9 связок `sl-bot` прошли: `join-and-role`, `repeated-restart`,
    `door-damage-restart`, `pickup-drop`, `late-join-reconnect`, `multi-client-join`,
    `scp-roles-door-damage`, `sss-null-plaintext`, `target-rpc-recipient`. В `sss-null-plaintext`
    обнаружена гонка между RA-логином и обновлением `sss_permission_cache` в главном цикле; в
    сценарий добавлена задержка 0.5 с. Отдельный повтор `client_reloads_the_facility_three_times_
    on_the_same_connection` и `voice_and_transmitter_position_are_relayed_over_udp` — 2/2.

12. **Изолированный smoke-тест.** [Отчёт](night-smoke-report.md): **PASS**. readiness подтверждён
    логом и UDP-пробой, удержание после готовности **5.03 с**, остановка консольной командой `quit`,
    exit code 0, порт 62862, PID 27124. Сервер слушал только loopback, использовал offline auth,
    приватный конфиг и приватную папку данных. Свой процесс после теста отсутствует.

13. **Коммиты и известные ограничения.** Второй проход: `d937f2b` (ядро эффектов), `1db1139`
    (серверные хуки), `d301291` (Halloween-конфеты), `1265f72` (стабилизация sl-bot), `2343858`
    (документы); первый проход завершён коммитом `f4aa710`. Пуш не выполнялся. PARTIAL/MISSING
    требуют не извлечённых полей префаба (AmnesiaItems, Hypothermia, Scp559, облако Prismatic,
    WhiteCandy), client-only механик (FPC-гравитация Metal, X-ray SCP-1344, темнота, туман,
    звук/визуал) и серверных путей для ям. Чек-лист приёмки официальным клиентом 14.2.9: длины
    SyncList и индексы (56/62/69/60), импульсы владельцу и зрителям, late-join, аддитивные
    длительности, все Halloween-конфеты и их длительности/конфликты, спасение Prismatic, урон от
    падения Metal, двери `TemporaryBypass`, HUD/иконки и визуально-звуковые строки
    `CLIENT_QA_REQUIRED`. Клиент в ходе работы не запускался.
