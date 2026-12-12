# Передача SLForge следующему агенту · 12 декабря 2026

## Начни здесь

Работай в **D:\SLRusted-alpha3**, ветка **codex/slforge-plugin-api**, базовый HEAD **d99c2e763db6bc3880656c25bcc6204095354a8c**. Цель ветки — SCP:SL 15.0.0 Public Beta / Alpha 5. В D:\SLRusted-new-main другой checkout.

**Реализация находится только в рабочей директории.** Коммита, push и тега нет. При переключении на эту ветку в другом checkout код не появится. Сначала выполни команды ниже. Учитывай новые файлы, которые не показывает обычный git diff. Если их нет, запроси исходный рабочий каталог. Не распаковывай v4 поверх текущей реализации, не запускай reset/clean.

~~~powershell
Set-Location D:\SLRusted-alpha3
git status -sb --untracked-files=all
git rev-parse HEAD
git diff --stat
Get-Item target | Select-Object FullName,Target
Get-PSDrive C,D
~~~

Прочитай AGENTS.md в alpha3, STATUS.md, PLAN.md, docs/ARCHITECTURE.md и [спецификацию SLForge](SLFORGE.md), особенно §§ 3, 4, 7–10. Владелец отдельно поручил начать SLForge в рабочей ветке. Статус Phase 2 не менялся. Для навигации сначала используй codebase-memory-mcp, обнови индекс alpha3 после правок. Общайся с владельцем по-русски, код и README пиши по-английски.

## Поручение владельца

Довести платформу для C# и Rust до удобства LabAPI и EXILED. Сохранять единое авторитетное состояние Rust, owner-thread, EventBus, ResourceGate и проверку поколений. Не переносить Unity, Harmony или вторую модель мира. Публичный SDK v4 ещё не опубликован, неудачные интерфейсы можно менять. Низкоуровневый ABI скрывать, контракты выводить из одного источника через slforge-export. После каждой подсистемы **собрать и протестировать её до перехода к следующей**. Нужны реальные сценарии с включённым и отключённым SLForge.

Исходники для сравнения на этой машине

- C:\Users\Finor\Downloads\SLForge-gameplay-api-v4.zip — входной пакет. Уже распакован в alpha3 и изменён.
- C:\Users\Finor\source\repos\EXILED\EXILED — Plugin<TConfig>, обработчики и EventArgs.
- D:\SCP14\SCPSL-Unity\Assets\Scripts\LabAPI\LabApi — LabAPI 14.1.3.
- D:\SCP14\1428\SCP-Secret-Laboratory-Decompilation\Assets\Scripts\Assembly-CSharp\LabApi\LabApi — LabAPI 14.2.8.
- Эти проекты использовались выборочно для изучения формы API. Правила игры и значения проверяй по локальным DLL, схеме и данным **15.0**. Не копируй декомпиляты, приватные данные, ключи или логи в Git.

## Состояние кода

В alpha3 до этой работы уже были CLR-хост, базовый ABI 2, модули, генератор сервисов, EventBus, ResourceGate и handles. Интегрирован пакет v4. Его наличие не означает проверки всех операций. Дополнительно к v4 сделаны общий источник контрактов, генерация таблиц, проверка расхождений и сквозной игровой тест.

| Где | Что смотреть |
|---|---|
| crates/slforge-inprocess/src/abi_records.rs, abi_tables.rs, production.rs | 15 структур и 47 функций в PlayerApiV1, GameplayApiV1, WorldApiV1. Rust-типы объявляются макросами. Отдельно согласуются расширения базового ABI. |
| crates/slforge-modules/src/bin/slforge-export.rs | Режим --game-tables создаёт slforge/SLForge.SDK/GameTables.g.cs. Не редактируй результат вручную. Тест managed_game_tables_match_host сверяет текст генерации. Базовые вызовы, часть событий и enum ещё описаны вручную. |
| crates/slrusted/src/slforge.rs, slforge/gameplay.rs, slforge/world_api.rs, main.rs | Runtime, выдача и очистка контекста в command_with_game_api, проверки handles, Rust-операции и обработка очереди. Живой доступ только в разрешённой фазе. |
| crates/sl-game/src/session.rs, session/admin.rs, admin_toys.rs, pickups.rs, crates/sl-net/src/world.rs | Изменения v4 в игровых операциях и адресной репликации. Отдельно проверить очистку объектов и поведение без плагинов. |
| crates/sl-plugin-api/src/lib.rs, crates/slforge-inprocess/src/resources.rs | Rust EventBus, RoleChangeCompleted, группы подписок, PluginEpochs, ResourceGate. Полного общего жизненного цикла двух языков пока нет. |
| slforge/SLForge.InProcess/PluginManager.cs, EntryPoint.cs | Загрузка из теневой копии, проверка кандидата, unload/reload, попытка повторной активации старого кода при ошибке. Состояние и побочные эффекты автоматически не откатываются. |
| slforge/SLForge.SDK/Plugin.cs, OwnerQueue.cs | Виртуальные обработчики, LoadOrCreateConfig, RunOnServerAsync(Action). Очередь на экземпляр, максимум 64 задания. Stop отменяет ожидающие задания. Не блокируй owner-thread ожиданием задачи, не передавай async void. Фоновые задачи целиком не контролируются. |
| slforge/SLForge.SDK/ | Player, Players, роли, эффекты, инвентарь, статистика, движение. Для многих сущностей пока только снимки и статические операции. ClientWorld и World API требуют дополнительных проверок. |
| tools/slforge/ | local_admin.py и test_local_admin.py пришли из пакета. В этом проходе не проверялись. |

## Что реально проверено на Windows

- До переработки генератора запускался .NET 8 host с настоящей FixturePlugin и Rust EventBus. Прошли 22 теста, один ignored отдельно запускался и прошёл для legacy ABI. FFI-бенчмарк не запускался.
- После генерации прошли managed_game_tables_match_host, тесты slforge-modules и 159 утверждений SDK на имитации ABI. Обычный cargo test без переменных хоста может пропускать managed-сценарии внутри теста.
- **Сквозной тест прошёл** — slforge::tests::managed_gameplay_round_trip, 1 passed, 46 filtered. Входы в slforge/tests/run-gameplay.ps1, slforge/tests/FixturePlugin/RoundTrip.cs и crates/slrusted/src/slforge.rs. Настоящие .NET, Session, World и извлечённые данные. Тест проверяет pending work при reload/unload/load, затем C# через очередь назначает Scientist, получает одно событие роли, устанавливает здоровье 73 и сверяет чтение с Rust. Это офлайн-проверка. Она не доказывает клиентскую репликацию, все операции World API или изоляцию произвольных фоновых задач.
- Общий cargo test остановился на двух тестах litenet/interop с сообщением «Set SL_MANAGED to the game's Managed directory». Подходящий каталог с Northwood.SCPSL.dll найден позже, повторного прогона не было. Не объявлять весь workspace зелёным.
- Первый строгий Clippy нашёл manual_c_str_literals в тесте gameplay.rs. Исправлено на C-литерал, повторный строгий Clippy ещё нужен. cargo fmt --all выполнен, финальный --check требуется.
- Локальные журналы могут сохраниться в %TEMP%\slforge-v4-26988 под именами host, gen, gentest, sdk, rt, test, clippy. Не включать в коммит. Клиент и Central Server не запускались.

## Ближайшие шаги в порядке выполнения

1. **Воспроизвести базу.** Повтори interop с SL_MANAGED, генерацию и сквозной тест. Проверь отключённый SLForge — отсутствие CLR, фоновой работы и изменений обычного игрового результата. Добавь регрессию. Сохрани результаты отдельно от пропусков.
2. **Исправить контракт идентификаторов.** В data/schema/schema.json для PlayerRoles.RoleSpawnFlags.All указан Int32 -1, в PlayerRole.cs сейчас byte 255. Раздели публичный enum и байтовое представление ядра, проверь преобразование в обе стороны в GameplayApi.cs, EntryPoint.cs и Rust. Добавь тесты All, None, сочетания флагов и неизвестных битов. Уточни названия Ammo556, Ammo762, Ammo9 и Marshmallow по ItemType. Предыдущее сообщение о планируемом исправлении All не означало выполненную правку.
3. **Сделать одну удобную игровую вертикаль.** Начни с Player → Role → RoleChanged. Добавь типизированную подписку с временем жизни экземпляра, удобную конфигурацию Plugin<TConfig> и безопасный переход из события к команде. События сейчас несут числовые ID. Не разрешай отложенной команде воздействовать на нового игрока при повторном использовании connection ID. Проверяй поколение. Расширь RoundTrip тестами переподключения, исключения обработчика и отсутствия двойной подписки после reload.
4. **Переработать объекты по одному семейству.** Player.Inventory → Item/Firearm, затем Effect и Role, затем Pickup, Door, Room, AdminToy. Дать свойства, коллекции, поиск, типизированные идентификаторы и строковые перегрузки для расширяемых имён. Снимки оставить для чтения и передачи между потоками. Серийный номер не гарантирует идентичность предмета. Проверяй владельца, поколение, мир и индекс компонента двери. Не вводи кэш второго игрового мира.
5. **Общий жизненный цикл C# и Rust.** Согласовать PluginEpochs, группы EventBus, отмену задач и очистку ресурсов при ошибке, выгрузке и замене. Проверить неуспешную активацию и восстановление старого кода, устаревшие задания, переполнение очереди, чужой поток. Для Rust сейчас доступны статические подписки и модули. Публичный Rust SDK с аналогичными возможностями и горячая замена нативного кода остаются незавершёнными. Определить безопасную границу нативной загрузки по §7 до реализации.
6. **Закрыть проверки и документацию.** Перепроверить сетевые и приватные объекты, команды и совместимость при выключенном SLForge. После каждого этапа актуализировать README, STATUS, PLAN и docs/SLFORGE.md, отделяя реализованное от дизайна. Клиентские сценарии передать владельцу в CLIENT_QA_REQUIRED.md.

## Команды воспроизведения

PowerShell из alpha3. Запускать последовательно, при ошибке остановиться и разобрать её. Использовать текущий target, который на этой машине ведёт на C:\Users\Finor\SLRusted-alpha2-validation\target. Контролировать оба диска. Полная линковка может занять десятки минут.

~~~powershell
$env:CARGO_BUILD_JOBS = '2'
$env:SL_MANAGED = 'C:\Program Files (x86)\Steam\steamapps\common\SCP Secret Laboratory Dedicated Server\SCPSL_Data\Managed'
$nethost = 'C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
Test-Path "$env:SL_MANAGED\Northwood.SCPSL.dll"
Test-Path $nethost
cargo test --locked --jobs 2 -p litenet --test interop
cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- --game-tables
cargo test --locked --jobs 2 -p slforge-modules -p slforge-inprocess
dotnet run -c Release --project slforge/tests/SLForge.SDK.Tests
./slforge/tests/run-gameplay.ps1 -Nethost $nethost
./slforge/tests/run-inprocess.ps1 -Nethost $nethost
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 2
~~~

run-inprocess.ps1 включает дополнительный release-бенчмарк. run-gameplay.ps1 сам включает строгий режим для выделенного сценария. Для полного строгого прогона отдельно настрой остальные fixtures по docs/OPERATIONS.md. Не ослабляй проверки для получения PASS.

Не запускай клиент. Не останавливай процессы без согласования. Не меняй main и теги, не делай push без разрешения. При подготовке коммита проверь каждый новый файл, включая сгенерированные привязки и тесты. Не добавляй data/, архивы, игровые DLL, декомпиляты, ключи и результаты локальных запусков.
