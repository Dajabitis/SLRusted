# SLRusted — план переноса SCP: Secret Laboratory Dedicated Server на Rust

> Исходник анализа: `D:\SteamLibrary\steamapps\common\SCP Secret Laboratory Dedicated Server`
> Версия игры: **14.2.9 Release** (`GameCore.Version`), Unity **6000.0.43f1**, Mono-бэкенд, Mirror + LiteNetLib4Mirror.
> Дата исходного плана: 2026-11-05
> Актуальный список готового и оставшихся задач на 2026-11-13 — [STATUS.md](STATUS.md). Архитектура и оценки ниже описывают целевой план, а не завершённую реализацию.

---

## 0. Цель и рамки

**Цель:** нативный сервер на Rust, к которому **подключается неизменённый официальный клиент** SCP:SL той же версии и получает игровой опыт, неотличимый от оригинального сервера; совместимость с конфигами, LocalAdmin, Remote Admin, системой банов и центральным сервером Northwood.

**Ключевое следствие:** это не «порт» в смысле переписывания Unity-игры, а **реимплементация серверной стороны сетевого протокола + серверной игровой логики** без Unity. Клиент остаётся источником графики/звука/анимации; сервер обязан:
1. говорить на том же wire-протоколе байт-в-байт (LiteNetLib → Mirror → сообщения SL);
2. иметь ту же модель мира (комнаты, коллайдеры, двери, sceneId/assetId объектов);
3. генерировать **ту же карту из того же seed**, что и клиент (клиент строит карту сам по `SeedMessage`);
4. исполнять игровые правила с теми же числами (урон, кулдауны, тайминги).

**Не-цели (минимум на первых этапах):** бинарная совместимость с C#-плагинами LabApi/EXILED; клиентская часть; собственный центральный сервер (запрещено EULA, см. §2).

---

## 1. Инвентаризация (что реально внутри)

Декомпиляция `ilspycmd` (только для анализа, в репозиторий не кладётся):

| Сборка | Файлов | Строк C# | Роль |
|---|---:|---:|---|
| Assembly-CSharp | 3 094 | ~294 000 | вся игра (сервер + клиент вперемешку) |
| LabApi | 603 | ~33 000 | плагинный API, **377 событий** |
| Mirror | 120 | ~12 000 | сетевой фреймворк (форк Northwood) |
| Mirror.Components | 35 | ~5 600 | NetworkTransform и пр. |
| Assembly-CSharp-firstpass | 68 | ~11 000 | сторонние утилиты (MEC и т.п.) |
| NorthwoodLib / CommandSystem.Core / Pooling | 51 | ~2 300 | утилиты, интерфейсы команд |

Внутри Assembly-CSharp вшиты: **LiteNetLib** (форк, `ProtocolId = 13`, ~9.5k строк), **LiteNetLib4Mirror**, **Utf8Json** (~20k строк, заменяется serde), Open.NAT.

Сетевая поверхность (точные цифры из `tools/schema-extract`, сборки Assembly-CSharp + Mirror + Mirror.Components):
- `NetworkMessage`: **103**, из них **57** с ручными (не Weaver) сериализаторами
- `NetworkBehaviour` (включая косвенных наследников): **145**
- SyncVar: **163**, SyncObject: **6**
- Remote calls: **108** — ClientRpc 60, TargetRpc 20, Command 28
- Weaver reader/writer: 247/245, enum'ов: 351
- Сабрутин ролей SCP (`SubroutineBase` и пр.): **~80** файлов
- `GeneratedNetworkCode.cs` (Weaver-код сериализаторов): 1 523 строки
- Кастомные reader/writer: `Utils.Networking/*`, `RelativePositioning`, `AlphaWarheadSyncInfoSerializer`, `RecyclablePlayerIdReaderWriter` и др.

Физика на сервере: ~109 запросов `Physics.*` (Raycast 39, Linecast 35, SphereCast 12, Overlap*/Check* ~25), `CharacterController` в 12 файлах, Rigidbody для гранат/пикапов. NavMesh не используется.

Крупнейшие блоки геймплея (строк): Firearms.Modules 8.7k + Extensions 3.3k + Attachments 2.9k + Scp127 2.6k; RA-команды 5.4k; CustomPlayerEffects 5.3k (110 файлов); SCP-079 4.4k (+GUI/Map/Cameras ~5k, большая часть клиентская); SCP-3114 3.9k; SCP-939 3.8k (+Mimicry 2.1k); Interobjects 3.7k; PlayerStats 3.3k; Throwables 3k; SCP-096 3k; FPC 2.9k; AdminToys 2.9k; SCP-106 2.8k; Keycards 2.7k; Distributors 2.5k.

Ассеты: сцены `level0..5`, `resources.assets` (187 МБ), `sharedassets0..5`, `globalgamemanagers*`. Карта генерируется из **Texture2D-атласов** (`AtlasZoneGenerator`) + префабов комнат → их надо извлечь.

Криптография (BouncyCastle): ECDSA `SHA-256withECDSA` (подписи центрального сервера/preauth), ECDH + AES-GCM (шифрованный канал RA/консоли), RSA, PBKDF2, SHA/MD5 (challenge).

Внешние протоколы: Central Server (HTTPS: листинг, ключи, verification), Query (TCP, `Query/*`), LocalAdmin (`ServerOutput/TcpConsole` — framed TCP), Steam (GameServer API через Facepunch — на сервере используется ограниченно).

---

## 2. Правовые рамки (обязательно прочитать до старта)

Из `EULA.pdf` (ред. 22.12.2022):
- **п.3 License Grant:** модификации **Dedicated Server разрешены** (кроме вмешательства в privacy/accessibility-настройки игроков); для публичного листинга «могут применяться ограничения».
- **п.8–9:** разработка/использование **Emulated Central Server запрещены**, как и перехват/перенаправление трафика к центральному серверу → наш сервер **ходит в настоящий Central Server** как обычный клиент API, ничего не эмулирует.
- **п.7:** реверс **анти-чита** и обход HWID-банов запрещён → анти-чит-часть не трогаем вообще.
- **п.12:** распространение непубличных данных Northwood запрещено; исходный код (в т.ч. скомпилированный) **не под CC-BY-SA** (license.txt) → декомпилированный код и извлечённые ассеты **не коммитим и не распространяем**. В репозитории — только наш код и *инструменты* извлечения; данные пользователь генерирует локально из своей копии сервера.
- **п.18:** боты — только на серверах с разрешения владельца (наши тестовые боты гоняем только на своих серверах).
- Захват **зашифрованного** трафика с целью расшифровки запрещён → для тестов используем пассивный захват только нешифрованной игровой части своего сервера и oracle-плагин (§5.1), не MITM.

**Действие до публичного запуска:** написать Northwood (support / VSR) о статусе стороннего серверного бинарника в публичном списке. Без их согласия — только приватные/непубличные сервера. Это бизнес-риск №1 проекта.

---

## 3. Целевая архитектура

### 3.1 Принципы
- **Сервер-авторитетная симуляция с фиксированным тиком** (`server_tickrate`, по умолчанию 60, idle-mode с пониженной частотой — как `IdleMode`).
- **ECS** (`bevy_ecs` standalone, без рендера) — естественно ложится на «GameObject + компоненты» Unity и на модель NetworkBehaviour; системы = Update/FixedUpdate.
- **Протокол генерируется, а не пишется руками**: схемы сообщений/SyncVar/RPC извлекаются из DLL инструментом и кодогенерируются в Rust → обновление версии игры = перегенерация + дифф.
- **Данные мира — внешний бандл**, собираемый из файлов установленного сервера.
- Сеть в отдельном потоке (tokio/mio), симуляция в одном потоке на тик (детерминизм, простота), тяжёлые задачи (HTTP к central, логи, файлы) — async.

### 3.2 Cargo workspace

```
slrusted/
├─ crates/
│  ├─ litenet/          # реимплементация форка LiteNetLib (protocol 13): peers, каналы, reliable/ordered, фрагментация, MTU, ping, merge
│  ├─ mirror-proto/     # NetworkWriter/Reader, VarUInt, Batcher/Unbatcher, stable hash, Spawn/Ready/AddPlayer, SyncVar dirty bits, SyncList/Dict, RPC hashing, NetworkTime
│  ├─ sl-proto/         # (генерируемый) все NetworkMessage, сериализаторы, RPC/Command ID, SyncVar-раскладки
│  ├─ sl-crypto/        # ECDSA/ECDH/AES-GCM/PBKDF2/challenge — совместимые с BouncyCastle форматы ключей и подписей
│  ├─ sl-auth/          # preauth, challenge, PlayerAuthenticationManager, CentralServer HTTP-клиент, verification
│  ├─ sl-world/         # загрузчик бандла мира: комнаты, коллайдеры, двери, spawnpoints, sceneId/assetId, layer matrix
│  ├─ sl-mapgen/        # bit-exact System.Random (Mono), Atlas interpreter, zone generators, connectors, holidays
│  ├─ sl-physics/       # BVH и API Physics.*; Rapier для пикапов, гранат и контактов с картой
│  ├─ sl-net/           # сервер Mirror поверх litenet: соединения, interest management (CustomInterestManagement), spawn/despawn, снапшоты
│  ├─ sl-game/          # ECS-мир и все игровые системы (роли, предметы, оружие, SCP, эффекты, раунд, респавн, комплекс)
│  ├─ sl-config/        # совместимый парсер ConfigFile (config_gameplay.txt, config_remoteadmin.txt, sharing, groups)
│  ├─ sl-admin/         # RA-протокол, команды (RA/Shared/Console), права, баны, whitelist, reserved slots, ServerLogs
│  ├─ sl-console/       # LocalAdmin TcpConsole-протокол, stdin-консоль, Query-сервер
│  ├─ sl-voice/         # маршрутизация Opus-пакетов (proximity/radio/intercom/SCP-каналы), запись для SCP-939 mimicry
│  ├─ sl-plugin-api/    # Rust-API событий по образу LabApi + (позже) хосты WASM/.NET
│  └─ slrusted/         # бинарник: CLI-аргументы как у SCPSL.exe (-port, -nographics и т.п.), bootstrap
├─ tools/
│  ├─ schema-extract/   # C# (Roslyn/Mono.Cecil): DLL → JSON-схема протокола
│  ├─ asset-extract/    # Python UnityPy или Rust: ассеты → бандл мира
│  ├─ oracle-plugin/    # C# LabApi-плагин для официального сервера: дампы эталонного состояния
│  ├─ sl-bot/           # headless тест-клиент на Rust (наш протокол-стек в роли клиента)
│  └─ pcap-dissect/     # разбор захваченного трафика litenet→mirror→sl-сообщения
└─ data/ (gitignored)   # сгенерированный бандл мира и схемы конкретной версии игры
```

### 3.3 Ключевые рантайм-сущности (соответствие Unity → Rust)
| Unity/SL | Rust |
|---|---|
| `GameObject` + `NetworkIdentity` (netId, sceneId, assetId) | ECS `Entity` + `NetIdentity` |
| `NetworkBehaviour` + SyncVars | компонент + сгенерированная структура состояния с dirty-маской |
| `ReferenceHub` (игрок) | entity-архетип Player с компонентами (Roles, Inventory, Stats, Effects, Auth, ServerRoles…) |
| `PlayerRoleBase` / `FpcStandardRoleBase` / сабрутины | enum ролей + компоненты сабрутин, системы на тик |
| MEC-корутины | таймеры/стейт-машины в ECS (или async-задачи симуляции с привязкой к тику) |
| `Physics.*` | `sl-physics::Query` с той же семантикой слоёв (LayerMask) |
| `ConfigFile.ServerConfig` | `sl-config` ресурс в ECS |
| LabApi события | `sl-plugin-api` event bus |

---

## 4. Инструментарий реверса (Фаза 0, фундамент)

1. **Декомпиляция для чтения** — `ilspycmd -p` (уже работает), локально, вне репо.
2. **`schema-extract`** (C# + Mono.Cecil, читает DLL напрямую, без Unity):
   - все типы `: NetworkMessage` → поля и порядок сериализации (из `GeneratedNetworkCode` и кастомных `Write*/Read*` extension-методов);
   - ID сообщений: `(ushort) FullName.GetStableHashCode()` — считать прямо здесь;
   - каждый `NetworkBehaviour`: порядок SyncVar, типы, `syncVarDirtyBits`, `SerializeSyncVars`/`OnSerialize` override, SyncObjects;
   - Command/ClientRpc/TargetRpc: хеши функций (`RemoteProcedureCalls`), сигнатуры, канал, `requiresAuthority`;
   - enum'ы (RoleTypeId, ItemType, DoorPermissionFlags, DamageHandler ids, EffectType…) с числовыми значениями;
   - константы геймплея (static readonly/const) — урон, кулдауны, скорости → `gameplay_constants.json`.
   - Выход: JSON-схема → `build.rs` в `sl-proto` генерирует Rust.
   - Ручные кодеки там, где сериализация нетривиальна (DamageHandlers, FpcSyncData, RelativePosition, attachments, Autosync-сообщения предметов, Hints, ServerSpecific settings) — помечаются и пишутся руками, с тестами на эталонных байтах.
3. **`asset-extract`** (UnityPy поддерживает 6000.x; fallback — AssetRipper → YAML):
   - сцены `level*`: найти игровую сцену Facility, все сценовые объекты с `NetworkIdentity` → **sceneId** (обязательно совпадает с клиентом), трансформы;
   - префабы комнат зон (LCZ/HCZ/EZ/Surface), `RoomIdentifier`, `SpawnableRoom`, коннекторы, двери (`DoorVariant`, permissions), лифты, локеры/генераторы/workstations, spawnpoints ролей, item-спавнеры (`MapGeneration.Distributors`), Tesla, 914, точки побега, камеры 079, комнаты Pocket Dimension;
   - **коллайдеры**: Box/Sphere/Capsule/Mesh (вершины+индексы) + слой + isTrigger;
   - **NetworkManager spawnPrefabs** → assetId каждого префаба (игрок, рэгдоллы, пикапы, гранаты, toys…);
   - атласы `Texture2D` для `AtlasZoneGenerator` (пиксели → glyph-разметка);
   - Physics layer collision matrix из `globalgamemanagers` (DynamicsManager), `TagManager`;
   - хитбоксы моделей ролей (`HitboxIdentity`, позы — см. риски).
   - Выход: `data/<version>/world.bin` (bincode/rkyv) + `world.manifest.json` с хешами.
4. **`oracle-plugin`** (LabApi на **официальном** сервере — легально, т.к. модификации DS разрешены): дампит эталон — layout карты по seed, позиции/повороты комнат и дверей, netId/sceneId, результаты урона по типам, тайминги раунда, лог событий. Это основной «тест-оракул» для дифференциального тестирования.
5. **`pcap-dissect`**: пассивный захват loopback (Npcap) своего официального сервера ↔ свой клиент; парсинг до уровня SL-сообщений. Используется для эталонных байтов и сверки последовательности рукопожатия/спавна. Зашифрованные куски не трогаем.
6. **`sl-bot`**: клиент на нашем же стеке (litenet/mirror-proto/sl-proto в клиентском режиме). Нужен для нагрузочных и регрессионных тестов без запуска Unity-клиента. Работает только в offline/без-central режиме на наших серверах.

**Критерий завершения фазы 0:** схема 100% сообщений/SyncVar/RPC извлекается автоматически; бандл мира собирается одной командой; oracle-плагин даёт дамп карты для произвольного seed.

---

## 5. Фазы реализации

Оценки — для одного опытного Rust-разработчика с опытом геймдев-сетей, в неделях. Параллелизуются при команде.

### Фаза 1 — Транспорт LiteNetLib (3–4 нед.) — *ядро готово: совместимо с LiteNetLib игры в обе стороны*
- Пакетные типы, заголовки, `ProtocolId=13`, ConnectRequest/Accept/Reject (+`RejectForce` с данными), Disconnect с reason-данными.
- Каналы: Unreliable, ReliableUnordered, Sequenced, ReliableOrdered, ReliableSequenced; окна (`DefaultWindowSize=64`, `MaxSequence=32768`), ack-биты, ретрансмиты, фрагментация, merge-пакеты, MTU discovery, ping/RTT, таймауты.
- `NetDataWriter/Reader`-кодек (строки, массивы с длиной, `PutBytesWithLength`).
- Тесты: round-trip с эталонными пакетами из pcap; fuzz (`cargo-fuzz`) на парсеры.
- **Критерий:** официальный клиент шлёт ConnectionRequest, наш сервер корректно его парсит и отвечает Reject с осмысленной причиной (клиент показывает правильный текст ошибки из `Connection_Errors`).

### Фаза 2 — Preauth, challenge, аутентификация (3–4 нед.) — *preauth, челлендж, ключ Central Server (без регистрации в списке), проверка auth-токена и шифрованный канал готовы; подключение к Mirror — в фазе 3*
- Разбор данных ConnectionRequest (`CustomLiteNetLib4MirrorTransport.ProcessConnectionRequest`): тип клиента, версия (`Version.CompatibilityCheck`), флаги, userId, expiration, preauth-подпись (ECDSA по строке `"{userId};{flags};{region};{expiration}"` ключом central), country, challenge (Reply/MD5/SHA1), rate-limit/«suppress rejections», reserved slots, whitelist, geoblocking, IP/userId баны **до** принятия соединения.
- `sl-crypto`: ECDSA verify совместимо с BouncyCastle (DER/PEM ключ, кривая — из ключа central; поддержать P-256/P-384), ECDH + AES-GCM для шифрованного канала, PBKDF2.
- `CentralServer`: HTTPS-клиент (reqwest+rustls) — получение/кэш публичного ключа (`CentralServerKeyCache`), регистрация сервера в листе (heartbeat, кол-во игроков, флаги), verification, отчёты (ReportServer), выбор central-сервера/фоллбэк. **Строго как клиент API, без эмуляции.**
- `PlayerAuthenticationManager`: auth-токен игрока после подключения, его проверка, badge/global-badge, DNT, nickname, глобальные баны, `CentralAuthPreauthFlags` (IgnoreBans, IgnoreWhitelist, IgnoreGeoblock и т.д.).
- **Критерий:** официальный клиент через центральный сервер проходит preauth и доходит до Mirror-handshake; невалидные — отклоняются как в оригинале.

### Фаза 3 — Mirror-протокол и репликация (4–6 нед.) — *сериализация, батчинг, служебные сообщения Mirror, состояние компонентов (SyncVar, SyncList, маски NetworkIdentity) готовы и совпадают с Mirror.dll побайтово; серверный цикл соединений (Scene → Ready/AddPlayer, Ping/Pong, TimeSnapshot, батчи по каналам) работает по UDP; шаблоны сетевых объектов (компоненты и начальные SyncVar из ассетов) совпадают с официальным сервером по раскладке, спавн/наблюдатели/AddPlayer/EntityState реализованы; объект игрока (хост и подключающиеся: Awake, Start, id, эффекты, инвентарь, время сервера) совпадает с официальным сервером побайтово; аутентификация через Mirror (запрос с челленджем и ECDH, проверка ответа, SyncedUserId и ник, шифрованная консоль, отказы и таймаут) готова; сервер собран в `slrusted` (ключ Central Server, preauth, сид, объекты сцены, хост, вход и аутентификация игроков) — первый вход клиентом прошёл; объекты комнат и коннекторы карты (449 на сид оракула) совпадают с официальным сервером, кроме дверей лифтов/шлюзов/079 и масок стенок; лобби, старт раунда, роли людей с точками спавна и синхронизация ролей, показатели (HP), пересылка движения и взаимодействие с дверями (включая кнопки), стартовые наборы и ключ-карты готовы; SCP-роли при старте раунда (выбор, спавн, HP и Hume Shield) готовы; сабрутины (`SubroutineMessage`, `AbilityCooldown`), убийство SCP (экран смерти, зритель, рэгдолл, хитмаркер) и способности SCP-173 (наблюдатели, блинк и телепорт, snap, breakneck) готовы и используют мир столкновений `sl-physics` (стены и закрытые двери закрывают обзор); капсулы вместо хитбоксов, без tantrum; урон (здоровье и Hume Shield с синком, множители хитбоксов, броня, friendly fire) и автоматическое огнестрельное оружие (Фаза 9) готовы; способности остальных SCP, SCP-079, остальные предметы — впереди*
- `NetworkWriter/Reader` всех примитивов Mirror/Unity (Vector2/3/4, Quaternion, Color32, compressed variants, nullable, string UTF-8 с длиной, ArraySegment), VarUInt.
- Batching (`Batcher`/`Unbatcher` с timestamp-префиксом батча), каналы Mirror ↔ каналы LiteNetLib.
- Handshake: ConnectMessage → AuthMessage (если есть) → Ready → AddPlayer; `ObjectSpawnStarted` → сцена-объекты (sceneId) → `ObjectSpawnFinished`; `SpawnMessage` (netId, isLocalPlayer, isOwner, sceneId/assetId, pos/rot/scale, payload), `ObjectDestroy/Hide`, `EntityStateMessage`, `RpcMessage`, `CommandMessage`, `NetworkPing/Pong`, `TimeSnapshot`.
- Сериализация `NetworkBehaviour`: initial vs delta, dirty-маски SyncVar, SyncObjects (SyncList/SyncDictionary — ops-лог), `syncInterval`, `syncMode` (Observers/Owner).
- Interest management по образу `CustomInterestManagement` (видимость по комнатам/зонам/ролям).
- Кодоген `sl-proto` из схемы фазы 0.
- **Критерий:** клиент загружается в лобби, видит сценовые объекты, получает своего «игрока»; `sl-bot` проходит тот же путь; нет disconnect'ов по неизвестным сообщениям.

### Фаза 4 — Данные мира и физика (4–6 нед., параллельно с 3)
- Загрузка бандла, построение статического мира в rapier3d (trimesh/compound), слои и collision matrix, триггеры.
- API `Query::{raycast, linecast, sphere_cast, overlap_sphere, overlap_capsule, overlap_box, check_*}` с семантикой Unity (hit-normal, distance, QueryTriggerInteraction, порядок результатов NonAlloc).
- Кинематические тела дверей/лифтов/ворот (анимация открытия заменяется параметрической кривой + таймингом из ассетов).
- Rigidbody для пикапов и брошенных гранат (Unity PhysX ≠ rapier → подбор параметров, сервер-авторитетная позиция синхронизируется клиенту).
- Эмуляция `CharacterController` (capsule sweep, grounded, step offset, slope limit) — для валидации движения.
- **Критерий:** дифф-тест: N тысяч случайных лучей по комнате в оракуле vs rapier — совпадение попаданий ≥ 99.9%, отклонение точек < 1 см.
- *Сделано: `sl-physics` обслуживает Unity-подобные запросы к примитивам, мешам и террейну через двухуровневый BVH. Порядок индексов, фильтры и семантика начальных пересечений сохранены. Створки следуют анимации двери (см. запись от 21.11.2026).*
- *Сделано позже: владельцы коллайдеров (комната), фильтр триггеров (`Filter::solid`), движущиеся тела (кабины лифтов следуют за кабиной), коллайдеры структур дистрибьютора; поиск комнаты через лучи по коллайдерам как `RoomUtils.TryGetRoom`. Нужна перегенерация `colliders.json` (`extract.py ... colliders`).*
- *Гибрид: Rapier 3D обслуживает динамику обычных пикапов, HE и Flashbang, контакты с Facility и кабинами, sleeping/waking и импульсы HE. Загрузчик передаёт Rapier коллайдеры подходящих слоёв, геометрию оружия с обвесами и нативный heightfield полной плотности. PhysicsModuleSyncData использует существующий формат. Нужен свежий `colliders.json`.*
- *Сверены падение, покой и пробуждение сферы с оракулом 14.2.9. [Замеры](docs/physics-benchmark.md) включают стоимость построения, fixed step и Mirror. Переход SCP-018 на специальную физику с RPC 14.2.9 (`RpcPlayBounce`, `SendPhysicsModuleRpc`) реализован; открыты проверка траекторий реальных предметов с PhysX, точность предсказания отскоков, анимация створок, эффекты SCP-2176 и приёмка клиентом.*
- *Доводка после 12 ручных проверок: совместимость трения для контактов коробок, порог отскока, damping PhysX, центр массы гранат при броске и поза кабины на фиксированном шаге. [Отчёт и диагностика](docs/physics-tuning.md).*
- *Лифты: динамика пикапов использует систему отсчёта waypoint кабины. Смена шахты переносит начало координат без импульса в solver. Тест игровой сессии проверяет поездки в обе стороны, дропы на ходу, HE и пакеты Mirror. Открыта повторная проверка в клиенте. [Отчёт](docs/physics-tuning.md#elevator-regression).*
- *26.11.2026: сервер переносит непрерывную позицию пассажира при движении и повороте waypoint кабины до расчёта столкновений, включая переход между шахтами; записи истории в этой системе отсчёта перемещаются вместе с кабиной. Регрессия на извлечённой геометрии воспроизводила расхождение до исправления. Проверены этажные двери, стены, вход/выход, несколько поездок, прыжок, двое игроков, отключение, поддельный waypoint и лифт LCZ. Приёмка официальным клиентом и прохождение в шахту остаются открытыми; движение коллайдеров внутренних дверей других кабин не портировано. [Отчёт](docs/surface-elevator-collision-fix.md).*
- *21.11.2026: коллизии дверей следуют анимации створок, а не `TargetState` (системный фикс невидимых препятствий и ложных коррекций позиции). Открытие держит коллайдеры solid и сдвигает их со створками; закрытие делает их триггерами, пока `AnticheatPassageApproved` разрешает проход (`BasicDoor.GetExactState`, пороги прерывания по классу двери: Basic 0.85, Pryable 0.98, Elevator 0); разрушение отключает группу, ремонт восстанавливает позу. Статический BVH не перестраивается: коллайдеры панелей несут swept-bounds (закрыто ∪ открыто), каждый кадр переставляются только несколько коллайдеров движущейся группы. Тайминги и ход панелей — из AnimatorController (`tools/asset-extract/door_anim.py`); промежуточная кривая — документированная линейная аппроксимация (сжатый клип не декодируется), `exact_state` нормализует ход к `_stateMaxDis`. Диагностика `SLRUSTED_DOOR_TRACE=1` и `SLRUSTED_MOTOR_TRACE=1` (выключены). Тесты `door_physics.rs` (8): фазы открытия/закрытия, парные створки, реверс, все семейства дверей, чекпоинт, разрушение/ремонт, независимость от 24/60/120 Гц, проход сквозь закрывающуюся дверь без коррекций + контроль закрытой двери. Нужна перегенерация `identities.json` (`extract.py ... identities`). Замер `physics_bench --doors`: построение +~1 %, запросы +~15–30 мкс/тик при анимации всех 188 групп (в игре движется лишь несколько). Открыта приёмка клиентом; SCP-914 не тронут.*
- *22.11.2026: РЕГРЕССИЯ исправлена — приёмка клиентом провалилась: открытая дверь блокировала игрока (ложные `FpcPositionOverrideMessage`). Причина: пути панелей дверей, встроенных в комнаты, строились от корня identity двери, а пути коллайдеров — от корня комнаты/коннектора; они не совпадали, панели не регистрировались и коллайдеры оставались в закрытой позе (работали только коннекторные двери). Фикс: `Doors::set_object_path` хранит полный путь объекта (`MapObject::path`), `panel_motions` rebased пути панелей на родителя identity (`crates/sl-game/src/doors.rs`), `main.rs` передаёт путь. Swept-bounds подтверждены как broad-phase-only: narrow-phase (`sphere_instance`) тестирует актуальную позу, невидимой стены нет; дубликатов статических створок нет. Диагностика: `SLRUSTED_DOOR_TRACE=<net-id>` дамп позиций коллайдеров панелей по прогрессу, счётчик `panels=N` в трассе, лог `door panels: N/M door groups animated` при старте; `SLRUSTED_MOTOR_TRACE` дедуплицирует повторяющиеся кадры (контакт/корзина расхождения). Новые тесты (10 всего): `walking_through_an_open_room_embedded_door_is_not_corrected` (FPC сквозь открытую встроенную дверь без коррекций + контроль закрытой) и `every_door_group_with_colliders_registers_panels` — оба воспроизводят баг до фикса. Координаты панели (Keycard BreakableDoor id 20, LCZ_Armory): collider 6628 z 89.587→88.830, 6632 z 90.369→90.784 при progress 0→1 (до фикса не двигались). Замер: построение +~2 %, запросы +~50 мкс/тик при анимации всех 188 групп (худший случай). Открыта повторная приёмка клиентом; нужен совместный тест с ветками scp914-animation и fix/map-geometry.*
- *Исправление геометрии мира (агент №3): коллайдеры стен/полов ProBuilder (нулевой `MeshCollider.m_Mesh`) восстанавливаются из компонента `ProBuilderMesh` — стены комнат снова блокируют; объекты, извлечённые `StaticBaker` из комнаты (все разбиваемые стёкла, двери, локеры...), спавнятся с накопленным lossy-масштабом, совпадающим с визуальным размером клиента; сезонные держатели `ClutterSpawner` уничтожаются на обычной карте без события, их коллайдеры больше не невидимые препятствия; створки-стены HCZ `BreakableDoor` (`WallableSmallNodeRoomConnector`) определяются лучами 0.4 м по слою Default, `_syncBitmask` показывает панели, заполняющие проём, их коллайдеры блокируют игроков и пикапы. Регрессионные тесты сверяют масштаб и bitmask с оракулом. [Находки](docs/map-geometry-findings.md). Нужна перегенерация `colliders.json` и `mapgen.json` (`extract.py ... colliders`).*

### Фаза 5 — Генерация карты (3–4 нед.) — *раскладка комнат, assetId объектов внутри комнат и коннекторы между комнатами готовы, совпадают на 50/50 эталонных seed'ах; дистрибьюторы структур, предметов и опасностей и заполнение локеров портированы (на сервере они не детерминированы, проверяются правилами и статистикой)*
- Bit-exact порт `System.Random(int seed)` из Mono (subtractive Knuth, включая особенности `Next(min,max)`, `NextDouble`, `Sample`) — **критично**, клиент генерирует карту сам.
- `MapAtlasInterpreter` (атлас-текстура → glyph/shape), `AtlasZoneGenerator` / `LightContainmentZoneGenerator` / `EntranceZoneGenerator` / `SingleRoomZoneGenerator`, `MapGenerationPhase`-порядок, `RoomConnectorSpawner`, `HolidaySpawner`, `PocketDimensionGenerator`, `InitiallySpawnedItems`, distributors (предметы, локеры, генераторы, SCP-предметы).
- Назначение netId/спавн сетевых объектов карты в том же порядке, что и оригинал.
- **Критерий:** для 10 000 seed'ов layout (позиции/повороты/типы комнат и дверей) совпадает с дампом оракула на 100%; клиент без визуальных расхождений (двери на местах, коллизии совпадают).

### Фаза 6 — Ядро игры: MVP «лобби → раунд → ходим» (6–8 нед.)
- Жизненный цикл: idle mode, лобби (`RoundStart` таймер, `CharacterClassManager`), старт раунда, `RoleAssign` (очередь SCP/людей, `ScpTicketsLoader`/предпочтения SCP), конец раунда и `RoundSummary`, `FastRoundRestartController`/restart, `ServerShutdown`.
- `ReferenceHub`-эквивалент: `RecyclablePlayerId`, `ServerRoles` (бейджи, группы, RA-доступ), nickname sync, PlayerList.
- Роли: смена роли (`PlayerRoleManager`, `RoleSyncInfo`), spawnpoints, Spectator/Overwatch/Filmmaker, Tutorial.
- **FPC движение**: приём `FpcFromClientMessage`, `FpcServerPositionDistributor`, `RelativePositioning` (вейпоинты комнат/лифтов!), валидация скорости/шума/ноуклипа (`FpcNoclip`, анти-спидхак как у оригинала), прыжок, приседание, бег/стамина, гравитация, падение и урон от падения, лифты, побег (`Escape`).
  - *Готовы серверная копия движения, коррекция позиции, sweep капсулы со скольжением, slope limit, присед, прыжок, серверная гравитация, noclip и урон от падения. `FpcStateProcessor` учитывает конфиг стамины, броню, вес удерживаемого оружия, модификаторы Micro-HID и реализованные статусы. Сверка 14.2.9 уточнила порядок смешения спринта и приседа и область действия иммунитета SCP-1853. Остаются штрафы от ещё не перенесённых действий и эффектов.*
  - *27.11.2026: найдена и исправлена причина ложных откатов в idle: `update_movement` получал wall-clock `dt`, тогда как `FpcMotor` 14.2.9 движется с `Time.deltaTime`, а `IdleMode` масштабирует время симуляции до 0.01x. До исправления сервер сдвигался на 0.664 м за idle-тик 0.2/0.002 с вместо ожидаемых ~0.011 м; после — 0.008 м без коррекций. Детерминированные тесты на извлечённой геометрии (seed 12345, 777, 2024) покрывают углы, задержку, джиттер, потери, дубли, тикрейт, паузу пакетов и негативные телепорт/спидхак; порог отката и проверки коллизий не ослаблены. Первоначальный откат в клиенте без лога `SLRUSTED_MOTOR_TRACE=1` не может быть однозначно приписан этому багу; приёмка клиентом открыта. [Отчёт](docs/movement-physics-parity-audit.md).*
  - *Hitreg использует нативный порядок поворота корня и высоту камеры с учётом приседа. Оракул снимает матрицы костей и лучи PhysX в Dedicated Server. Локальные снимки подключены для стойки, устойчивой ходьбы в четырёх направлениях, спринта вперёд, полёта и некоторых приземлений из стойки у людей с пустыми руками. Остаются нативная фаза и переходы цикла, развороты, прыжки в движении, слои предметов и анимации SCP.*
- Хинты, broadcast, CASSIE-объявления (сервер шлёт строки, синтез — клиентский).
- **Критерий:** 2+ официальных клиента: лобби → раунд → спавн Class-D/учёных/охраны → видят друг друга, ходят, ездят на лифтах, побег работает, раунд завершается.
- *Проверено интеграционными тестами: завершение раунда и повторный вход в Facility по тому же UDP-соединению, побег свободных и задержанных Class-D/учёных, выпадение поддерживаемых предметов и патронов, основные и миниволны NTF/Chaos с CASSIE, пять типов целей, выбор spectator-цели и приватные показатели, поздний вход/reconnect и счётчики итогов. Добавлены idle-планировщик и боеголовка с жертвами/итогами. Полная приёмка ещё требует официальных клиентов; зависимости и ограничения — в STATUS.md §1 и docs/round-validation.md.*

### Фаза 7 — Статы, урон, эффекты, рэгдоллы (4–5 нед.)
- `PlayerStatsSystem`: Health, AHP (процессы), HumeShield, Stamina, Admin flags (godmode, noclip, bypass).
- `DamageHandlerBase`-иерархия + её сетевая сериализация (клиенту нужны для килфида/рэгдоллов/звуков), `DeathReasons`, friendly fire (`RoundFriendlyFireDetector`, конфиг-множители), `AttackerDamageHandler.RefreshConfigs`.
- `CustomPlayerEffects` (~110 файлов): длительности/интенсивности/синк, тиковые эффекты (Bleeding, Poisoned, Burned, Asphyxiated, Decontaminating, Hypothermia, SCP-207/1853/антикола, Invisible, Ensnared, SilentWalk, …).
- `PlayerRoles.Ragdolls` (спавн, данные, очистка), Hazards (тантан, sinkholes, amnestic cloud).
- **Критерий:** таблицы урона/хила совпадают с оракулом; клиентский UI эффектов корректен.

### Фаза 8 — Инвентарь и предметы (6–8 нед.)
- *Для Hypothermia подключены таймер принудительной экспозиции, штатный сетевой сигнал, штрафы к скорости автоматического оружия и блокировка и снижение Hume Shield. Туман SCP-244 использует `RoomIdentifier.WorldspaceBounds` и условия перехода между комнатами; проход тумана следует анимированному смещению створки (`GetExactState`, 21.11.2026). Остаются отдача и особые условия регенерации щитов SCP-106 и SCP-049-2.*
- *20.11.2026: добавлены SCP-330 (миска, сумка, перенос конфет и эффекты), SCP-1344 (носимый визор и его состояния) и SCP-244 (развёртывание, туман, подбор, разрушение, базовая Hypothermia). Открытые варианты поведения перечислены в STATUS.md. Для этих предметов нужно перегенерировать `items.json` и `identities.json`.*
- Обновление: кастомные карты хранят права и визуальные детали по serial, доступны через `givecard` с JSON-настройками; индексы ранга/износа проверяются по ассетам. Подключены включение/диапазон/расход батареи радио, сохранение при передаче владельца, состояние на земле, голос и расход при передаче. Подключены сетевые переключения фонарика/фонаря и серверный результат броска монеты.
- *27.11.2026: SCP-914 для радио сверен с `RadioItem.ServerOnUpgraded`/`RadioPickup.ServerOnUpgraded`: OneToOne и Fine восстанавливают батарею до 100% на том же serial, не меняя enabled/range; held-радио отправляет `RadioStatusMessage`, пикап перемещается молча. `_fireUpgradeTrigger` теперь читается из целочисленного поля Unity. Red-тесты зелёные, экстрактор не менялся, `data/world` перегенерировать не нужно.*
- *27.11.2026: SCP-018 после активации переключает клиент на `Scp018Physics`: звук отскока идёт до проверки порога (`RpcPlayBounce`, хэш 57336), затем сервер рассылает предсказанные точки (`SendPhysicsModuleRpc`, хэш 25953, 19 байт BounceData) и прекращает обычные физические RPC пикапа. Хэши и формат сверены со схемой 14.2.9 и декомпилированным C#, red-тесты зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; точная траектория, выход из стартового коллайдера и звук у клиента остаются за QA.*
- *27.11.2026: экстрактор `items` теперь сохраняет у сезонных снарядов `_collisionMask`, `_destroyedObject` с фрагментами, `_cookedSettings` снежка и `_bonk`; staging-выгрузка проверена тестом `seasonal_projectile_data.rs`. Поведение рантайма не менялось: нужно перегенерировать `data/world/items.json` режимом `items` и только после этого подключать поля к полёту/урону. Клиентские `RpcStopProjectile`/`RpcBonk` и фрагменты по-прежнему не отправляются.*
- *27.11.2026: UDP smoke-тесты в `crates/slrusted/tests/smoke.rs` выполняются последовательно: четыре параллельных сервера с загруженной картой перегружают CPU и выбирают 5-секундный таймаут LiteNetLib; в диагностику отключения добавлены peer и причина. Сетевой код и настройки сервера не менялись, все четыре теста проходят.*
- *27.11.2026: SCP-021-J сверен с `Scp021J.OnEffectsActivated`/`DisableEffectConditionally`: выключаются все 12 перечисленных эффектов, `MarshmallowEffect` переводится в состояние 1, постоянный AHP-процесс 450/450 создаётся после эффектов, а удерживаемые маршмеллоу получают публичный RPC «evil» (байт 3). Red-тест в `tests/scp268.rs` зелёный. Экстрактор не менялся, `data/world` перегенерировать не нужно; `SugarCrave` и праздничный гейт остаются открытыми.*
- *27.11.2026: подключено ядро Marshmallow Man (67): непустой autosync разбирается как swing с присланной камерой и целью; без присланного или разрешимого `ReferenceHub` игроки не повреждаются (стекло может), действует толерантный кулдаун 0.7 с, сфера 0.91 м смещена на 0.5 м вперёд по камере, урон 90 наносится хэндлером 22 с полным friendly fire и без донесения детектору. Сервер шлёт публичные RPC взмаха/попадания и прямой хитмаркер, хранит evil-флаг по serial и пересылает его поздно подключившимся. Red-тесты в `tests/marshmallow.rs` и юнит-тест формата хэндлера зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; хихиканье/`TraumatizedByEvil`, снятие предмета, обход дверей, модификаторы `MarshmallowEffect`, AHP после убийства, авто-выбор, звук и порядок коллайдеров остаются открытыми, приёмка клиентом не проводилась.*
- *27.11.2026: смерть SCP от Marshmallow Man теперь ставит в очередь `CassieScpTerminationAnnouncement`: `SCP <разнесённый номер> TERMINATED BY MARSHMALLOW MAN`, сабтитлы `SCP` (11) и `TerminatedByMarshmallowMan` (27), приоритет -1, без background и с задержкой 1 с. Одинаковые announce'ы объединяют жертв, как в `AnnounceScpTermination`. Red-тесты в `tests/marshmallow.rs` и тесты очереди зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; остальные хэндлеры смерти и фламинго ещё не портированы.*
- *27.11.2026: пустой autosync злого маршмеллоу теперь хихикает: публичный RPC с байтом 4 и двумя double кулдауна `AbilityCooldown` (`NextUse = now + 7`, `InitialTime = now`) в порядке `WriteCooldown`, а также `TraumatizedByEvil` на 5 с для игроков в радиусе 5 м, у которых текущий предмет не злый маршмеллоу. Эффект есть в `schema.json` и префабе (только Хэллоуин) и лечится SCP-500; юнит- и интеграционные red-тесты зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; звук/анимация хихиканья, снятие предмета, обход дверей, модификаторы эффекта, авто-выбор и точный порядок коллайдеров остаются открытыми.*
- *27.11.2026: злое убийство маршмеллоу теперь прибавляет ровно `EvilAHPOnKill = 100f` напрямую к `CurrentAmount` процесса SCP-021-J (`AhpProcess` не ограничивает значение лимитом), а каждый кадр с злым предметом лечит владельца на `Time.deltaTime * 3f` до максимума здоровья. Red-тесты в `tests/marshmallow.rs` зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; `SugarCrave`, снятие предмета, обход дверей, модификаторы `MarshmallowEffect`, авто-выбор, звук и точный порядок коллайдеров остаются открытыми.*
- *27.11.2026: Marshmallow Man (67) получил `OnAdded`/`AlwaysUpdate` авто-выбор (каждый удерживаемый маршмеллоу перевыбирается кадром), блоки `BlockedInteraction` (2/4/8 из `schema.json`) для `CmdSelectItem`, разоружения и поиска пикапа, запрет клиентского дропа через `AllowDropping = !IsEquipped` при `AllowHolster = false`, публичный RPC `ServerRequestHolster` (байт 2 без аргументов) и `ScpOverride` (1024) от злого предмета через `GetPermissions`. Лечение 3 HP/s теперь считается по всем удерживаемым злым маршмеллоу, потому что `UpdateObserverItems` вызывает `AlwaysUpdate` у всех предметов. `HolsterAnimTime = 1.1` — только клиентская анимация, серверной задержки удаления нет. 18 red-тестов в `tests/marshmallow.rs` зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; вызванный эффектом SCP-021-J триггер снятия, модификаторы `MarshmallowEffect`, звук хихиканья, точный порядок коллайдеров и приёмка клиентом остаются открытыми.*
- *27.11.2026: `MarshmallowEffect` получил серверные модификаторы из `GetDamageModifier = 0.75f`, `MovementSpeedMultiplier = 1.55f` и `SprintingDisabled = true`; лимит скорости `0.5f` не скопирован, потому что в C# он ограничен `IsLocalPlayer`. `OnEffectUpdate` переводит интенсивность `1 -> 255`, когда до конца таймера осталось не более `TurnBackTime = 1.1f`, а `IntensityChanged(prev != 0, 255)` вызывает существующий `ServerRequestHolster` только для текущего маршмеллоу; переход `0 -> 255` и снятый предмет холстер не запрашивают. Red-тесты в `effects.rs` и `tests/marshmallow.rs` зелёные. Экстрактор не менялся, `data/world` перегенерировать не нужно; `IFriendlyFireModifier`, удаление предмета по истечении эффекта, `SugarCrave`, праздничный гейт SCP-021-J, звук, точный порядок коллайдеров и приёмка клиентом остаются открытыми.*
- *22.11.2026: подключён `Inventory.CmdConfirmAcquisition(ushort[])` — клиент подтверждает создание item-инстансов после `TargetRefreshItems`, сервер однократно вызывает `ServerConfirmAcqusition` каждого предмета (`AcquisitionAlreadyReceived`): радио шлёт `RadioStatusMessage`, сумка SCP-330 обновляет содержимое (пустая удаляется), ствол переотправляет код обвесов. Повторные подтверждения и чужие serial игнорируются, некорректный payload отключает отправителя. Тесты `confirm_acquisition.rs` (6). Открыта приёмка клиентом.*
- Частично готово: сетевой спавн предметов на полу; поиск и подбор обычных предметов (карты, медицина, радио, гранаты, категория None), SCP-500 и поддержанных автоматических стволов с серверным таймером, дистанцией, лимитами категорий/слотов, резервированием и сохранением serial. Отмена, смена роли, уход от предмета и отключение освобождают резерв. Поддержан дроп обычных предметов и автоматического оружия без физики броска. Оружие хранит общее состояние по serial (магазин, патронник, обвесы, флаги), сохраняющееся при подборе другим игроком и передаваемое новым клиентам.
- Подбор всех пяти типов патронов, частичное изъятие из пачки и дроп патронов; замена/дроп брони, синхронизация внешнего вида жилета и лимиты от брони готовы. Лишние предметы и патроны после снижения вместимости выпадают на землю. Аптечка (+65 HP), обезболивающее (регенерация по кривой ассета), SCP-500 (+100 HP и регенерация) используют серверные таймеры активации/отмены и однократное удаление из инвентаря. Адреналин даёт AHP, стамину и Invigorated, медицина снимает реализованные излечимые эффекты. HE/flashbang используют серверный протокол броска/отмены, взрыватель, приближённый полёт, LoS и урон/эффекты. Остальные эффекты, специальные SCP-предметы, прочие стволы и полная физика ещё впереди. Подробный статус: `docs/items.md`.
- *26.11.2026: жизненный цикл патронов сверен с `InventoryExtensions.ServerSetAmmo/ServerAddAmmo/ServerDropAmmo/ServerDropEverything`, `AmmoSearchCompletor`, `ReserveAmmoSync` и полями пяти префабов `AmmoPickup`. Ручной дроп поднимает маленькую пачку до половины `SavedAmmo`, делит её по `MaxAmmo`, использует вес префаба и сгенерированный серийный номер (`PickupSyncInfo` заменяет 0); смерть, разоружение и снятие брони дропают точный резерв без минимума; пустая пачка уничтожается после поиска. Тесты `ammo_drops.rs` (4) и обновлённый `ammo_armor.rs`. Экстрактор не менялся, `data/world` перегенерировать не нужно. Статус всех 70 `ItemType` и 16 сценариев — [docs/items-parity-audit.md](docs/items-parity-audit.md); револьвер и Logicer — [docs/revolver-logicer-audit.md](docs/revolver-logicer-audit.md). Хинты `MaxAmmoReached`/`MaxAmmoAlreadyReached` и LabApi-события дропа остаются за кадром; приёмка клиентом открыта.*
- Inventory + `ItemBase` registry (ItemType → serial, категории, лимиты), `Pickups` (+физика), `Searching` (поиск/подбор с таймингом), `Autosync` (общий канал item-сообщений), дроп/выбрасывание.
- Keycards (в т.ч. кастомные карты и `DoorPermissionFlags`), медицина (аптечка, обезбол, адреналин, SCP-500), Usables (SCP-207/Anti-SCP-207, 268, 1576, 244 + Hypothermia, 330 + Halloween, 1344, 1853, 2176), радио (диапазоны, батарея), фонарик, Micro-HID (модули, заряд, стрельба по конусу), Jailbird, Marshmallow, SCP-1509, Coin, броня (`BodyArmor`, лимиты), throwables (граната, флешка, SCP-018, SCP-2176 — физика, взрывы, радиусы, LoS-проверки).
- **Критерий:** каждый ItemType: подбор/использование/выброс/эффект совпадают с оракулом (автотест через `sl-bot` + ручная проверка клиентом).

### Фаза 9 — Огнестрел (6–8 нед., самый объёмный блок)
- Архитектура модулей (`Firearms.Modules`): action-модули (Automatic, Pump, Revolver, Double-action, Disruptor…), magazine/ammo, hitreg (`HitscanHitregModuleBase`, buckshot, disruptor), recoil/inaccuracy-параметры (серверная часть разброса), ADS, flashlight, reload/unload state machines, `Scp127` (оружие-SCP с голосовыми линиями/уровнями).
- **Attachments**: коды обвесов (`AttachmentsUtils` bitmask), параметры (`AttachmentParameters`), пресеты, workstation (`WorkstationController`), синк выбора.
- **Хит-регистрация с бэктрекингом** (`BacktrackedPlayers`/история позиций), проверка LoS через `sl-physics`, хитбоксы (head/body/limb множители), проникновение, урон по дверям/окнам/стеклу (`BreakableWindow`).
- **Критерий:** TTK/урон по каждому оружию × обвес × дистанция × хитбокс совпадает с оракулом в допуске; клиент без десинка патронов.
- Повторный запрос перезарядки автоматического оружия и дробовика больше не завершает текущую
  перезарядку у клиента при отказе сервера. Нужна проверка в официальном клиенте;
  причину каждого сообщения `2.1` из исходного лога пока нельзя подтвердить.
- Перезарядка автоматического оружия отклоняется, пока есть выстрелы в очереди или не истёк
  интервал стрельбы; принятый выстрел больше не отклоняется новой перезарядкой.
- Разрядка Logicer ждёт событие извлечения магазина из ассетов, даже если в клипе
  нет отдельного события разрядки патронника; нужна проверка клиентом.
- Прямые конечные ветки перезарядки учитывают тип магазина из AnimatorController,
  включая увеличенный магазин E-11-SR. Сложные переходы пока приблизительны и требуют
  проверки в клиенте.
- `SLRUSTED_SHOT_TRACE=1` записывает причины отказа автоматических выстрелов и состояние оружия;
  идентификатор команды создаётся сервером для каждого экземпляра оружия.
- Проверка движения: в тесте комплекса ходьба со стрельбой из FSP-9 не вызывает коррекций;
  трасса мотора содержит время сервера для сопоставления с выстрелами. Наблюдавшиеся у клиента
  телепортации пока не воспроизведены, связь со стрельбой не установлена.
- Полная сверка блокировки `ItemPrimaryAction` и остальных модулей `IsBusy`, а также причина
  `General Error` остаются открытыми; см. `docs/firearm-shot-audit.md`.
- Очередь автоматических выстрелов сохраняется при смене оружия и истекает по таймауту;
  при выбрасывании сбрасывается вместе с временным состоянием экземпляра. Нужна проверка
  быстрой смены и передачи оружия реальным клиентом.
- Осмотр ключ-карт и оружия подключён к штатным Autosync-сообщениям; время окончания осмотра
  оружия берётся из извлечённых переходов AnimatorController. Нужна проверка визуализации,
  отмены и наблюдения реальным клиентом; неразрешённые переходы остаются ограничением.
- Защищённые двери отправляют выбранной карте результат проверки доступа, включая данные для
  карты Хаоса. Имена части безымянных соединительных дверей требуют доработки. Surface Access
  Pass сверен 27.11.2026: `ExitGates` из префаба, отказ закрывать открытую дверь по
  `TargetState`, одноразовое использование, таймер 2,38 с, холстер и дроп без пикапа; red-тесты
  зелёные. Визуальная проверка клиентом остаётся открытой.
- Шкафчики, разблокировка генераторов и считыватель боеголовки также отправляют результат карте;
  подписи этих объектов для дополнительного дисплея карты Хаоса пока не извлекаются.
- **ADS.** `LinearAdsModule` и его варианты подключены к Autosync для всех 14 стволов.
  Готовность рассчитывается по `Equip` из извлечённых веток `ServerSideAnimator`.
  Автоматические стволы сохраняют прогресс доставания и перезарядки при смене скорости.
  Для остальных архетипов остаются запреты ADS от действий, боеприпасов и особых состояний.
- *Сделано: Autosync-сообщения подкомпонентов; 10 стволов с AutomaticActionModule — обвесы (коды, параметры, предпочтения игрока), магазин и патронник, первое доставание, очередь выстрелов с темпом, перезарядка/разрядка по таймингам анимационных событий из ассетов (вместо серверного аниматора), хитскан с бэктрекингом, разбросом пули, стенами `sl-physics` и спадом урона, хитмаркеры и индикаторы урона, эффекты попаданий (трассеры, дыры, трещины стекла, кровь; хитбокс — первый своего типа). Разделение на архетипы (Automatic, Revolver, Shotgun, Disruptor, SCP-127) с общими модулями обвесов, неточности и аудио-штрафа готово как каркас: шаблоны и состояния из `items.json`, диспетчеризация и late-join снапшот, мульти-хит лучи, дробь и Disruptor-луч, Human Hume Shield провайдеров. Действия всех архетипов готовы: револьвер (барабан, спидлоадер, рулетка), дробовик (помпа, циклическая перезарядка), Disruptor (энергия, одиночный/быстрый режимы, подтверждение выстрела, взрыв последнего заряда), SCP-127 (регенерация магазина, уровни и опыт), Micro-HID (цикл, оба луча, перегрев), Jailbird (удар, заряд, износ, взрыв) и SCP-1509 (удар, щит, воскрешение). *26.11.2026: Micro-HID сверен с `CycleController`, тремя `FiringModeControllerModule`, `MicroHidDamageHandler` и `HidStoppedReward` — порядок контроллеров Primary→Charge→Broken, конус 30°, байт `PrimaryFire` при оверчардже, награда 079 при смерти без кулдауна и разбор всех backtrack-пар. Бэктрек истлевает через 0.5 с, отвергает неизвестный waypoint владельца, ограничивает владельца окном 0.1 с и прогнозом 0.15 с, жертв — окном 0.4 с; заряженный луч бьёт все найденные цели, шлёт хитмаркер при попадании по игроку и пишет `Disintegrate = false` в хендлере (true только при оверчардже). Луч бьёт по разбиваемым окнам через маску `Glass` и проверку линии видимости по `AttackMask` и шлёт прямой хитмаркер за попадание по destructible. Pickup-serial RPC пьедестала и его late-join снапшот портированы; `WindupSyncModule` в 14.2.9 не рассылает windup новоприбывшим (только будущие изменения с дедупликацией по серийнику), поэтому это не пробел. Диапазоны звука из префаба (`AudioManagerModule.emission_ranges`) теперь читаются и сопоставляются с фазой как в `AudioController.TryGetSoundEmissionRange`; двери от луча только принудительно открываются, а 350 урона наносятся при оверчардже — как в C#. Вне item-подсистемы остаётся непортированный контроллер видимости SCP-939, который использует эти диапазоны. Медицина сверена с `Adrenaline.OnEffectsActivated` (снятие `AmnesiaVision`) и `Scp207.OnTick` (без урона под `Vitality`). Остаются покадровый пересчёт множителя скорости использования и эффекты `Metal`/`SlowMetabolism`/`AmnesiaItems`. Disruptor сверен с `AudioModule.OnInit`/`DisruptorAudioModule.OnInit` (индексы стрелковых клипов 7..14 после event-клипов) и `ParticleDisruptor.AllowHolster` (запрет во время стрельбы и на пустом магазине); остаётся симуляция выстрелов на пикапе. SCP-1576 сверен с `Scp1576SpectatorWarningHandler`: стоп-сигнал `SpectatorWarningMessage` (id 33967) уходит зрителям на следующем кадре после остановки последнего serial, старт — за 2 с до конца использования и только для первого serial; последующие старты дедуплицируются.* Нет: Marshmallow/SCP-021-J, сверки с оракулом и цепные реакции взрывов пикапов. Урон по окнам (пули со спадом, взрывы) и дверям (взрывы, луч Disruptor) подключён.*

### Фаза 10 — Объекты комплекса (5–6 нед.)
- *14.11.2026: Deadman Switch подключён к волнам, сценарию боеголовки, лечению SCP и late-join синхронизации. Добавлены TimeOffset и auto-broadcast деконтаминации, airlock alarm/lockdown API и события боеголовки/DeconFinish. Повторить `extract.py ... identities` для сценария DMS и длительности/cooldown шлюза. Управление от SCP-079, урон дверям и SCP-244 остаются отдельными задачами.*
- *14.11.2026: Alpha Warhead — панели, сценарии из ассетов, запуск/отмена/продолжение, door locks, blast doors, Surface/лифты, урон, shake RPC, счётчик итогов и auto-warhead. Генераторы — доступ, таймеры, завершение и цель; SCP-079 recontainment ещё впереди; Deadman Switch реализован ниже. Для новых метаданных повторить `extract.py ... identities`.*
- Двери (`DoorVariant`: Basic/Breakable/Pryable/Checkpoint/Elevator/Airlock), кнопки, блокировки (`DoorLockReason`), разрушение, пермишены. — *коллизии створок следуют анимации (Фаза 4, 21.11.2026): открытие/закрытие с trigger-фазой, пороги прерывания, разрушение/ремонт; приёмка клиентом открыта*
- *26.11.2026: взаимодействия — коллайдер ищется по двери, на которую он указывает, а не по объекту, который его несёт (`Doors::rebuild_collider_owners`): панель пульта SCP-330 (collider id 22) снова открывает внутреннюю дверь камеры, а дистанция считается до отмасштабированной точки коллайдера; в извлекателе исправлена индексация кривых клипов (`door_anim._curve_start`), `data/world/identities.json` перегенерирован. Не сделано: коллизии створок шкафчиков и пьедесталов — аниматор `LockerChamber` поворачивает створку, сервер держит её закрытой; план в `docs/interaction-collider-routing.md`.*
- Лифты (`ElevatorChamber`, группы, движение пассажиров через RelativePositioning). — *кабины по группам, вызов с этажей и изнутри, последовательность дверей, движение пассажиров и коллайдеров кабины; анимация коллайдеров внутренних дверей некоторых кабин и проверка официальным клиентом ещё не завершены*
- *Локеры: структуры дистрибьютора (локеры, пьедесталы SCP, настенные аптечки, оружейные стойки, экспериментальный локер, генераторы, workstations) спавнятся, встроенные в комнаты локеры регистрируются; заполнение по таблицам лута, открытие камер с проверкой дистанции, прав карты (все требуемые флаги) и кулдауна анимации, RPC отказа; предметы заблокированы до первого открытия, отложенные — спавнятся при нём; пьедестал Micro-HID не открывается, Micro-HID разблокируется дверью комнаты; отложенное до именной двери спавнится при её открытии. Нет: коллизий заспавненных структур, тыквы на Хэллоуин, спавна по камерам 079 и выходу из измерения, workstations и полной связи генераторов с SCP-079. Генераторы уже проверяют доступ, запускаются/останавливаются, ведут прогресс и дают награду цели.*
- *Деконтаминация LCZ: фазы контроллера из сцены, `RoundStartTime`, субтитры объявлений (в зоне, финальное всем), `DoorEventOpenerExtension` (эвакуация открывает двери зоны и блокирует чекпоинты, финал закрывает и блокирует зону, сброс снимает блокировки), блокировка лифтов LCZ с отправкой наверх, эффект `Decontaminating` с тиками урона (`UniversalDamageHandler`), команда `decontamination` и `disable_decontamination`. Зона игрока — по клетке сетки комнат (без рейкаста по коллайдерам комнат). Субтитры выбранным зрителям слушателя подключены. Нет: авто-broadcast, `TimeOffset`, CASSIE для SCP.*
- Локеры/пьедесталы/шкафы, генераторы (активация → 079), workstations, Tesla gates, intercom (режимы, кулдауны, голос), SCP-914 (настройки, Processors для всех предметов/игроков), Alpha Warhead (панели, отмена, сценарии, детонация, лифт на surface), LCZ decontamination (`DecontaminationController` фазы, объявления, закрытие чекпоинтов), Pocket Dimension (выходы, rng), освещение (`RoomLight`, blackout), CASSIE/`AnnouncementSource`, `Coffee`, `DeadmanSwitch`, `FacilitySoundtrack` (серверная часть синка, если есть).
  - *Сделано: Alpha Warhead — контроллер (SyncVars Info/CooldownEndTime в базе NetworkTime), сценарии из identities.json (start 120–70, resume 100–30, deadman 90), панели активации (ключ-карта разблокирует кнопку, кулдаун отказа 1 с), nukesite (рычаг и отмена), blast doors за 2 с до взрыва, автостарт по таймеру (`[warhead]`: auto_start_minutes/auto_lock), триггеры дверей на отсчёте (открытие/изоляция чекпоинтов), детонация (гибнут все не на surface и не в кабине лифта, двери лифтов под Warhead-lock), кулдаун после отмены (warhead_cooldown), субтитры CASSIE (анонсер и звук — клиентские, из синкнутого Info). Консоль: warhead start|cancel|enable|disable|lock|unlock|status. Нет: deadman switch (ждёт волн респавна), интеграция с деконтаминацией (следующий шаг).*
  - *Сделано: LCZ decontamination — контроллер из identities.json (фазы 0.7/4/7.3/10.6/11.1 мин — анонсы, 11.25 — открытие чекпоинтов, 11.75 — финал), RoundStartTime и _decontaminationOverride как SyncVars (звук анонсов — клиентский, из RoundStartTime), субтитры по фазам (слышат живые в LCZ, финал — все; зрители LCZ-игроков не портированы), финал: DeconFinish (LCZ двери закрыть и залочить), лифты LCZ под DecontLockdown и на уровень 1, урон `MaxHealth/10 + 5×тиков` раз в секунду (эффект Decontaminating, туман не синкается), детонация боеголовки ставит Override=Disabled (DeconReset + разблокировка лифтов). Конфиг `[decontamination] disable`, консоль: decon force|enable|disable|status.*
  - *Сделано: Tesla gates — гейты карты регистрируются с параметрами из identities.json (trigger 5.1, idle 6.55, windup 0.75, cooldown 1.0), idle-цикл при живом игроке в радиусе (RpcDoIdle/RpcDoneIdling при смене), срабатывание при входе в триггер (RpcPlayAnimation, InProgress на windup+cooldown, повторный триггер заблокирован), TeslaHitMsg от клиента: валидация net id, component index и дистанции (`sizeOfTrigger × 2.2`), урон `Random.Range(200, 300)` через UniversalDamageHandler (DeathTranslations.Tesla). Нет: InactiveTime (заморозка 079), CASSIE-анонс терминации (играет только для SCP-жертв, чьи терминации не портированы).*
- **Критерий:** полный раунд без SCP: решётки, генераторы, боеголовка, деконтаминация — всё синхронно с клиентом.

### Фаза 11 — Роли SCP (10–14 нед.)
По одной роли за итерацию, с oracle-сверкой таймингов/урона и ручным плейтестом. Порядок по сложности/важности:
1. **SCP-173** (блинк, LoS-проверки взгляда всех людей, tantrum, breakneck speed, телепорт-валидация) — *готово: LoS и точка телепорта через sl-physics; tantrum/Stained перенесён (хазард, взрыв/тесла-разрушение, награда); хитбоксы — капсулы*
2. **SCP-049** + **049-2** (зомби: атака, consume; лечение/воскрешение, sense, call) — *готово: атака CardiacArrest/инстакилл, sense, call, воскрешение с окнами/лимитом/наградой, индикаторы; зомби — когти, consume, bloodlust, щит у Call; автотесты*
3. **SCP-096** (enrage-машина состояний, цели по взгляду на лицо, charge, try-not-to-cry, ломание дверей) — *готово: цели по извлечённой Head-точке, rage-цикл, slap, charge, try-not-to-cry, скорости, блок щита; остаётся pry gate; автотесты*
4. **SCP-106** (stalk/submerge, порталы, хантер-атлас, Pocket Dimension, vigor) — *готово: атака/Corroding/захват, stalk, sinkhole, атлас, vigor-стат, реген щита; Pocket Dimension подключён (триггеры, распад, выход по зоне); автотесты*
5. **SCP-939** (lunge, cloud, focus, **Mimicry** — запись и воспроизведение голосовых пакетов, mimic point, ripples/звуковая видимость) — *готово: когти, focus, lunge, амнезийное облако, damaged-эффект; **Mimicry и ripples не перенесены**; автотесты*
6. **SCP-079** (камеры, энергия/опыт/уровни, двери/лифты/блэкаут/локдаун/Tesla, ping, rewards, оверконы — только серверная часть) — *готово 23.11.2026 (ветка feat/scp079): spawn без тела, реестр камер seed, переключение/поворот/зум, энергия и тиры, двери/блокировка/lockdown/blackout комнаты и зоны/лифты/Tesla/ping, сканер, голос через динамик, rewards, recontainment с overcharge и NoPower, RA-команды опыта. HID-reward портирован (wind-down проверяет кулдаун, смерть — нет); тайминг overcharge аппроксимирует клиентскую длительность объявления. Отчёт: docs/scp079-implementation.md, аудит: docs/scp079-audit.md. Нужна регенерация roles.json (roles) и mapgen.json/colliders.json (colliders).*
7. **SCP-3114** (скелет, маскировка, strangle, dance, identity — сложная синхронизация внешности) — *не начато: сезонный спавн, маскировка связана с моделью/инвентарём, оставлена целиком*
8. Сезонные: SCP-1507 (фламинго), SCP-956, SCP-559 и SCP-2536 (Christmas gifts) готовы за флагом `gameplay.active_holiday`; остаётся Halloween-контент и Hubert Moon.
- *27.11.2026: подарок `CandyBagGift` теперь делает два независимых броска на конфету (10% Black, затем 5% Pink) и при промахе по Pink берёт свежий обычный цвет, перезаписывая даже Black. Раньше проверялся только один 5%-ный шанс. Red-тесты с фиксированными `u32`-draw в `scp330.rs`; экстрактор не менялся, `data/world` перегенерировать не нужно.*
- Общие: `HumeShield`-контроллеры (особые гейты 106/049-2/096 готовы), `PlayableScps.Subroutines` (кулдауны, `AbilityCooldown`, `KeySubroutine`), `ScpHudBase` серверные данные, SCP-термины CASSIE, взаимодействия с 079.
- *23.11.2026: перенесены способности 049, 049-2, 096, 106, 939 (ядро) и tantrum 173 по модульной схеме (чистый модуль + session-интеграция, диспетчеризация SubroutineMessage по роли). Все значения из декомпиляции 14.2.9 и ассетов. Экстракторы расширены (Head-точка 096, stalk speed 106, флаги проходимости дверей 106, баланс облака 939) — нужна перегенерация roles.json и identities.json. Подробности: docs/scp-abilities-audit.md, docs/scp-abilities-implementation.md. Ни одна роль не проверена клиентом.*

### Фаза 12 — Респавн и цели (2–3 нед.)
- *Реализованы основные волны NTF/Chaos, токены/influence, выбор зрителей, ранги, позывные и forcewave. Добавлены NTF/Chaos миниволны с окном influence, компенсацией потерь, передачей шанса противнику и штрафом основному таймеру. Настраиваются включение всех четырёх волн и размер основных. Остаются часть целей, объявления и интеграция с боеголовкой/Deadman Switch.*
- `Respawning.Waves` (NTF/Chaos, mini-waves), токены/influence, `Respawning.Objectives` (убийства, побег, генераторы, предметы), таймеры, спавн-анимация/синк, ограничения по конфигу, `UnitNames` (позывные NTF).

### Фаза 13 — Голос (3–4 нед.)
- *Реализованы каналы людей/SCP/зрителей/Overwatch/лобби/радио/intercom/mimicry/SCP-1576, mute/rate-limit, проверка отправителя, позиция говорящего и расход радио, дистанция по зоне слушателя и флаги невидимости SCP-268/SCP-1344. Остаётся ручная матрица слышимости (`docs/voice-validation.md`); SpeakerToy/AudioPlayer — вне согласованного объёма совместимости.*
- Ретрансляция Opus-пакетов без декодирования: каналы `VoiceChatChannel` (Proximity, Radio, Intercom, ScpChat, Spectator, RoundSummary, Mimicry…), правила кто-кого-слышит по ролям/дистанции/радио/эффектам, rate-limit/анти-спам.
- Хранение пакетов для 939-mimicry. SpeakerToy/AudioPlayer не входят в согласованный объём
  совместимости (серверный звук не ретранслируется).
- **Критерий:** голос корректен во всех сценариях матрицы ролей.

### Фаза 14 — Администрирование и эксплуатация (5–7 нед., частично параллельно с фазы 6+)
**Статус:** в работе. Готовы: группы и права (`sl-admin`), баны/мьюты/whitelist/reserved slots, ServerLogs, LocalAdmin TcpConsole и аргументы `ProcessServerArgs` (`sl-console`), RA-панель (запросы `RemoteAdmin.Communication`, админ-чат) и основная часть команд (игроки, баны, группы, роли, предметы, флаги god/noclip/bypass, боеголовка, обеззараживание, двери, broadcast, волны, команды консоли). CASSIE готов: очередь объявлений с длительностями извлечённых клипов, команды `cassie`/`cassie_silent`/`cassieadvanced`/`clearcassie`/`cassiewords`, объявления волн через очередь. Вход в RA по паролю готов (онлайн и офлайн). **23.11.2026 (агент #10):** совместимый `ConfigFile` (`config_gameplay.txt` под `slrusted.toml`, дефолты/клампы оригинала, диагностика ключей), config sharing, атомарный hot reload с разделением live/restart-required, Query подключён к бинарнику и диспетчеру команд (права клиента, лимиты, остановка), переводы сервера (`Translations/en` с fallback), базовое восстановление после ошибок (bounded-очереди логов/Query, backoff ключа, предсказуемое завершение при неудачном rebuild раунда), аудит Central Server (`docs/central-server-gaps.md`) с изолированными парсерами badge/authenticator. Подробности: `docs/server-operations.md`. Не начаты: эффекты и прочие команды из списка в STATUS.md, применение badge-токена и глобальные баны; публичная регистрация заблокирована согласованием с Northwood.

Путь конфигурации Windows по умолчанию использует Roaming AppData текущего пользователя;
учитываются `hoster_policy.txt`, явные пути и `-configpath` для Remote Admin. Новый TOML
содержит закомментированные примеры; нетронутый старый шаблон не перекрывает игровой файл.
- `sl-config`: побайтово совместимый парсер формата `ConfigFile` (key: value, списки `- `, словари, `default`-переопределения, config sharing между серверами), hot-reload (`config_reload`). **Готово** (`YamlConfig` в `sl-admin`, `gameplay`/`sharing`/`reload` в `sl-config`).
- Права: `config_remoteadmin.txt` (группы, permissions bitmask `PlayerPermissions`, kick power, cover badge, hidden), `shared_groups*`.
- **Remote Admin**: `RemoteAdmin.Communication` (запросы данных игроков, списки, ответы с форматированием), шифрованный канал (ECDH+AES-GCM), все команды `CommandSystem.Commands.RemoteAdmin` (~81), `Shared` (~32), `Console` (~23) — с той же текстовой выдачей.
- **Admin Toys:** перенесены `spawntoy` и `destroytoy` для 15 префабов, кнопки и попадания по мишеням, взаимодействие и поиск у невидимых объектов, относительные координаты `WaypointToy`. Камеры используют ID после штатных объектов SCP-079. Добавлены серверные коллизии (примитивы блокируют игроков и будучи невидимыми, коллайдеры капибар/мишеней из префабов, невидимый интерактив на слое, сквозь который проходят игроки), редактирование SyncVar всех типов, parenting к любому сетевому объекту (`RpcChangeParent`), воспроизведение `SpeakerToy` Opus-кадрами `AudioMessage`, протокол server-specific settings и все шесть ванильных примеров (`sssimplementationexample`/`sssexample`), включая вкладки Primitive/Light Spawner. Бенчмарк: `cargo run --release -p sl-game --example admin_toys_bench`; отчёт: `docs/admin-toys-implementation.md`. Камеры-игрушки входят в реестр камер SCP-079 (роль перенесена 23.11.2026).
- Баны: форматы `UserIdBans.txt`/`IpBans.txt`, причины/длительности, глобальные баны через central, `BanPlayer`, мьюты (`mutes.txt`), whitelist, reserved slots.
- `ServerLogs` (тот же формат/файлы), `ServerConsole.AddLog` цвета.
- **LocalAdmin**: протокол `TcpConsole` (длина-префикс фреймов, `OutputCodes`: heartbeat, idle enter/exit, round restart, exit actions) → наш сервер запускается под оригинальным `LocalAdmin.exe` (замена `SCPSL.exe`) **или** собственный супервизор.
- **Query**: `QueryServer` (handshake, HMAC/пароль, флаги клиента, исполнение команд). **Готово**: подключён к бинарнику, команды через диспетчер с правами клиента, лимиты и остановка вместе с сервером.
- **Аудит команд 26.11.2026:** подписка Query при handshake получает форматированные записи всех модулей `ServerLogs`, очередь выдачи ограничена; команды `subscribe`/`unsubscribe` перенесены для RA, Query и серверной консоли (фиды console/log/all с правами и доставкой строк). `visualizecolliders` в оригинале создаёт сетевые примитивы для боксовых коллайдеров комнаты и не является чисто клиентской командой. Подробности и незавершённые проверки — `docs/command-parity-audit.md`.
- **Волны:** `wave list`, `forcepause`, `debug` и `set` доступны с правом `RespawnEvents`; пауза, таймер, токены, trigger и influence меняются и сразу синхронизируются клиентам, `debug` повторяет текстовый формат оригинала, `spawn <wave> true` вызывает немедленный `WaveManager.Spawn` с пересбросом таймеров и списанием токена.
- **Манекены:** `dummies spawn/destroy/follow` управляют сетевым префабом игрока с режимом `ID_Dummy`, виртуальным подключением и группой Dummy; манекены доступны выбору по имени/ID и назначению роли. `action` и панель RA поддерживают движение, поворот, прыжок, экипировку, удаление, использование поддерживаемых предметов и действия конфет SCP-330. Действия клавиш (`DummyKeyEmulator`): `Click`/`Hold`/`Release` с одним кадром для `Click`, эмуляция weapons/Micro-HID/Jailbird/SCP-1509/монеты/карточки/кассеты через обычные autosync-обработчики. Действия способностей SCP и действия из префабов предметов ещё не перенесены; проверка официальным клиентом остаётся за владельцем. См. `docs/dummies-audit.md`.
- Переводы (`Translations/*` — только то, что сервер отдаёт текстом). **Готово**: `TranslationReader` для серверной сборки (всегда `en`), fallback и плейсхолдеры; сетевые payload с translation id не переводятся сервером.
- Аргументы командной строки, совместимые с `ServerStatic.ProcessServerArgs`.

### Фаза 15 — Плагины (4–8 нед., после стабилизации ядра)
- `sl-plugin-api`: нативное Rust-API, повторяющее структуру LabApi (377 событий: Player/Server/Warhead/Scp*/Objective…, cancellable-аргументы, обёртки Player/Item/Door/Room).
- Скриптовый слой для сообщества: **WASM (wasmtime + WIT-интерфейсы)** — изоляция и горячая перезагрузка; альтернатива — Lua (mlua).
- Опционально (исследование): хостинг CoreCLR (`netcorehost`) с C#-фасадом «LabApi-like» — полной бинарной совместимости не будет (LabApi завязан на UnityEngine/Mirror-типы), только порт исходников плагинов на фасад.

### Фаза 16 — Производительность, надёжность, кроссплатформа (3–4 нед. + постоянно)
- Профилирование тика (tracy), бюджеты на 40–60 игроков при 60 TPS; пулинг буферов, zero-copy сериализация.
- Anti-DoS: лимиты preauth, rate-limit на сообщения/команды, защита от больших фрагментов; fuzz всех декодеров.
- Linux/Windows сборки, Docker, systemd; метрики (Prometheus), structured logs (`tracing`).
- Soak-тесты: 100+ `sl-bot` × 24 ч; краш-репорты; graceful restart.

### Фаза 17 — Поддержка версий (постоянно)
Northwood часто обновляет игру; клиент другой версии не подключится (`CompatibilityCheck`). Конвейер обновления:
1. Новый билд DS → `schema-extract` + `asset-extract` → дифф схем/констант/ассетов (автоотчёт в CI).
2. Перегенерация `sl-proto`, ручная доработка изменённых кодеков и логики (дифф декомпилята между версиями — по namespace).
3. Прогон oracle-дифф-тестов (mapgen, physics, damage) + `sl-bot`-регрессия.
Целевое время адаптации к патчу: дни для минорных, недели для мажорных.

---

## 6. Стратегия тестирования

Регрессии по клиентскому `Player.log`: проверка начального `PhysicsModuleSyncData` пикапов перед чтением `Info` и UDP-сценарий трёх последовательных перезапусков Facility на одном соединении. Есть интеграционные проверки сна, пробуждения и late join пикапов. Ручная онлайн-приёмка остаётся открытой в STATUS.md.
В idle введены отдельные часы симуляции (`0.01`) с сохранением реального времени для сети и `Stopwatch`/`NetworkTime`: подключены двери, AHP, регенерация, эффекты, генераторы и полёт гранат; взрыватели остаются сетевыми. Переходы, таймеры и полёт проверяются регрессиями.

| Уровень | Что | Как |
|---|---|---|
| Unit | кодеки, RNG, crypto, конфиг-парсер | эталонные байты из pcap/оракула, proptest round-trip |
| Fuzz | litenet, mirror-proto, sl-proto decode, RA/Query | cargo-fuzz в CI ночью |
| Differential | mapgen, физ-запросы, урон/эффекты, тайминги | oracle-plugin на официальном DS vs наш сервер, одинаковые seed/входы |
| Protocol replay | последовательности handshake/spawn | pcap → сравнение структуры наших исходящих сообщений |
| Integration | сценарии раунда | `sl-bot` скрипты (подобрать карту → открыть дверь → …) |
| Manual | визуальные десинки, ощущение | официальный клиент, чек-листы по каждой фазе |
| Load/Soak | 60 игроков, 24 ч | рой `sl-bot` |

---

## 7. Риски и смягчение

| # | Риск | Вероятность / влияние | Смягчение |
|---|---|---|---|
| 1 | Northwood не допускает сторонний бинарник в публичный список / меняет политику | высок. / критич. | связаться заранее; ориентироваться на приватные сервера; не нарушать EULA §8–12 |
| 2 | Хитбоксы игроков зависят от **анимаций** (Animator на сервере позирует кости) | высок. / высок. | сначала статические позы по состоянию FPC (стоит/сидит/бежит); затем извлечь клипы и семплировать кости (`gltf`-подобный рантайм без рендера); oracle-сверка попаданий |
| 3 | Unity PhysX ≠ rapier (гранаты, пикапы, CharacterController) | сред. / сред. | сервер авторитетен — точное совпадение не требуется, нужна правдоподобность; подбор параметров по oracle-траекториям |
| 4 | Скрытые Unity-зависимости логики (OnTriggerEnter, анимационные события, `Time.deltaTime`-нюансы, порядок Update) | высок. / сред. | инвентаризация MonoBehaviour-колбэков в schema-extract; явный порядок систем в ECS |
| 5 | Неточный порт `System.Random`/порядка вызовов RNG → десинк карты | сред. / критич. | дифф-тест 10k seed'ов в CI |
| 6 | Частые обновления игры ломают протокол | высок. / высок. | автогенерация + дифф-конвейер (фаза 17) |
| 7 | Объём: ~300k строк C#, из них серверно-значимых ~120–150k | — / высок. | жёсткая приоритизация (MVP → полный раунд → SCP → сезонное) |
| 8 | sceneId/assetId не совпадут | сред. / критич. | брать напрямую из сериализованных ассетов, проверять по pcap SpawnMessage |
| 9 | Сообщество ждёт совместимость с EXILED/LabApi-плагинами | высок. / сред. | честно: нет бинарной совместимости; портируемый API + WASM |
| 10 | Mono в Unity считает `float`-выражения с промежуточной точностью `double` и округляет только при записи в переменную/поле (подтверждено на весах патронов) | высок. / сред. | многооперационные `float`-выражения портировать через `f64` с округлением в точках записи; сверять с оракулом |

---

## 8. Сроки (1 разработчик / команда из 3)

| Веха | Содержание | 1 dev | 3 dev |
|---|---|---|---|
| M0 Tooling | фаза 0 | 4–6 нед. | 2–3 нед. |
| M1 Connect | фазы 1–3 | +10–14 нед. | +5–7 нед. |
| M2 Walk | фазы 4–6 | +13–18 нед. | +6–8 нед. |
| M3 Human round | фазы 7–10, 12, 13, базовый 14 | +25–33 нед. | +10–14 нед. |
| M4 Full parity | фаза 11, остаток 14, 15 | +15–24 нед. | +7–10 нед. |
| M5 Production | фаза 16, бета на живом сервере | +4–6 нед. | +3–4 нед. |
| **Итого** | | **≈ 18–24 мес.** | **≈ 8–11 мес.** |

Плюс постоянная поддержка версий (≈ 15–25% времени).

---

## 9. Ближайшие шаги (первые 2 недели)

1. `git init`, Cargo workspace со скелетом крейтов из §3.2; `.gitignore` для `data/`, декомпилята, ассетов.
2. `tools/schema-extract` (Mono.Cecil): выгрузить список NetworkMessage с ID-хешами и полями → JSON. Проверить на `SeedSynchronizer.SeedMessage`.
3. Порт Mono `System.Random` + юнит-тест против значений, полученных из .NET-скрипта (одинаковый алгоритм в Mono/.NET Framework для seeded-конструктора — проверить на Mono из `MonoBleedingEdge`).
4. `tools/oracle-plugin`: минимальный LabApi-плагин, дампящий layout карты (комнаты, позиции, повороты) и seed в JSON.
5. Пассивный pcap рукопожатия «свой клиент ↔ свой официальный DS» на loopback → первые эталонные байты для `litenet`.
6. Прототип `asset-extract` на UnityPy: открыть `level*`/`resources.assets`, найти префабы комнат и атласы, вывести список NetworkIdentity со sceneId.
7. Написать Northwood о проекте (риск №1).


### Срез раздела 5: объекты комплекса

Intercom и Workstations подключены к Session и входящим сообщениям. Tesla получила
серверное обнаружение, цикл, RPC и урон; специальные роли ещё требуют интеграции.
Добавлены API разрушения/ремонта дверей, света и Coffee, удаление SCP-244 при подрыве.
SCP-914 обрабатывает пикапы, конвертацию патронов, заряд Disruptor и выдачу лишних
результатов у игрока. Исправлена активация: коллайдеры рычага и кнопки собираются
экстрактором из родительской ветки префаба (нужна регенерация identities.json), поэтому
клиент получает RpcPlaySound и синк дверей камер. Остаётся сверка специальных процессоров
и состояний и ручная проверка анимации клиентом. Для Pocket
Dimension остаются атака SCP-106 и точные триггеры. CASSIE о смерти SCP
ещё не подключён. Полный список ограничений — STATUS.md §5; раздел целиком не закрыт.
Для новых настроек перегенерировать identities.json и items.json; эти файлы не публикуются.
- *26.11.2026: второй этап створок контейнеров. `tools/asset-extract` `lockers` пишет дополнительный `data/world/locker_anim.json` (32 анимированные камеры в 21 префабе; корневой `path == 0`, Euler/quaternion, `m_Center`; `m_Size` считается в индексации кривых, но не применяется; точные `m_StreamedClip` не декодируются, интерполяция линейная между концами; данные в `data/` не коммитятся). `sl-physics` `PanelMotion` получил `(pivot, rotation)`; `set_group_progress` композирует `closed * m_Center * motions`, `slerp`, перестраивает BVH-границы (8 samples swept) и обновляет соответствующие коллайдеры Rapier; створка не выключается. `sl-game` `LockerPanelSet` строит группы коллизий по **конкретному экземпляру** (`room:<room>/<path>#<room index>` или `structure:<prefab>#<index>`, placement `room index` / `STRUCTURE_PLACEMENT_BASE + index`; ключ больше не `префаб+камера`); `Lockers` держит прогресс/цель/длительности; `chamber_point` следует за створкой; `Session::sync_locker_physics` возле `sync_door_physics`, `locker_states` сбрасывается на новом раунде. Покрываются SCP-268, SCP-127, MiscLocker, оружейные шкафчики, EWL, две одинаковые структуры, несколько шкафчиков в комнате, несколько камер. `SLRUSTED_PHYSICS_TRACE=<group>`. Подробнее `docs/interaction-collider-routing.md` §4.2.1.*
