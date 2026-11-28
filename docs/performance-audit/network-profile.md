# SLRusted — статический network/perf профиль

**Дата статического аудита:** 2026-11-28  
**Репозиторий:** `D:\SLRusted-new-main`  
**Основные источники отчётов:** `04-network-mirror.md`, `05-litenet-transport.md`; дополнительный контекст: `01-entry-mainloop.md`, `02-session.md`, `03-gameplay-systems.md`, `12-allocations-copies.md` (`C:\Users\Finor\AppData\Local\Temp\opencode\perf-audit\`).  
**Проверка:** ключевые file:line цитаты сверены по исходникам на момент аудита.

**Обновление 2026-11-29.** После одобрения владельцем выполнены in-process `replication_bench`,
`session_bench` и offline-прогоны `sl-bot`. Все они помечены `[MEASURED (this audit)]`; pcap,
real-client нагрузка, production auth, voice и SLForge по-прежнему `[NOT_MEASURED]`. Игровой
клиент не запускался. Raw-данные — `raw/measurements-2026-11-29.md`.

## Легенда меток

- `[SOURCE_ANALYSIS]` — прямо следует из кода/отчёта с цитатой.
- `[ESTIMATED]` — логический вывод из кода, без runtime-профиля.
- `[MEASURED (this audit)]` — новое число 29.11.2026 с указанием сценария и ограничения.
- `[NOT_MEASURED]` — требует замера/pcap/профиля/нагрузочного теста; здесь нет численного результата.

## Практические измерения репликации и отправки (`MEASURED (this audit)`)

`replication_bench` (in-process, без UDP и gameplay) — `World::entity_states`, µs/tick, 2000 тиков
на конфигурацию, 1 warmup + 3 измеренных прогона:

| Конфигурация | run 1 | run 2 | run 3 |
|---|---:|---:|---:|
| 450 objects / 1 observer, clean | 1.2 | 1.2 | 1.3 |
| 450 / 20, clean | 11.2 | 11.3 | 11.5 |
| 450 / 40, clean | 23.2 | 22.0 | 25.0 |
| 950 / 40, clean | 47.2 | 47.8 | 49.9 |
| 950 / 40, 10% dirty | 54.7 | 49.2 | 48.2 |

`session_bench` — probe `net_send` (entity states, batching, transport flush; in-process, без UDP),
mean µs: 10 players / 600 ticks — 51.6 / 52.0 / 53.1; doors + physics 20 players —
108.6 / 96.7 / 99.7; 40 players + 500 pickups + physics — 482.7 / 482.0 / 485.0. Значения
p50/p95/p99 — верхние границы корзин `sl-metrics`, полные строки — в `raw/measurements-2026-11-29.md`
§5.

`sl-bot load` (offline, протокольные клиенты, не Unity-игроки): smoke 2/2 join, stress 10/10 join,
5 reconnect, 3 restart, `exit_code=0`. `frame` p99 upper = 2,896 ms в обоих профилях;
`game_tick` p99 upper = 4,096 ms (smoke) и 5,792000000000001 ms (stress). За измерительное окно
stress отправлено 94 245 сообщений; RSS load_start→load_end +6,66 MiB. Это не pcap и не
production-нагрузка.

---

## 1) Топология транспорта (LiteNetLib-style, НЕ KCP)

`[SOURCE_ANALYSIS]` Транспорт — собственная LiteNetLib-style реализация (`crates/litenet`), sans-IO state machine `Host`, обёрнутая в `UdpHost` с реальным `UdpSocket` (`crates/litenet/src/lib.rs:4-5`, `crates/litenet/src/host.rs:285-302`, `crates/litenet/src/udp.rs:16-20,23-35`). Это **не KCP**: в `litenet` нет KCP-зависимостей/алгоритмов cwnd/ssthresh/RTO-fast-retransmit в стиле KCP; вместо этого используется sequencing + ACK bitmask окно + resend по RTT (`crates/litenet/Cargo.toml:9-12`, `crates/litenet/src/packet.rs:8-14`, `crates/litenet/src/channel.rs:81-95,98-112,186-235,318-413`, отчёт `05-litenet-transport.md`, раздел 4).

`[SOURCE_ANALYSIS]` Отдельного UDP receive/send потока нет: основной цикл `slrusted` в одном потоке вызывает `driver.poll_receive(...)`, затем обработку событий, затем `driver.poll_send(...)`, со sleep `1ms` при активности и `20ms` в idle (`crates/slrusted/src/main.rs:77-79,2571-2574,3377-3379,3503-3507,3854-3858`, отчёт `01-entry-mainloop.md`). `UdpHost::poll()` сам делает non-blocking `recv_from` до `WouldBlock`, затем один `host.update(Instant::now())`, затем `flush()` (`crates/litenet/src/udp.rs:41-54`). `flush()` дренирует `host.poll_transmit()` и делает `socket.send_to` (`crates/litenet/src/udp.rs:56-66`).

### Каналы / delivery

`[SOURCE_ANALYSIS]` Mirror-уровень использует 5 каналов LiteNetLib delivery: `[ReliableOrdered, Unreliable, Sequenced, ReliableSequenced, ReliableUnordered]`, константы `RELIABLE=0`, `UNRELIABLE=1` (`crates/sl-net/src/server.rs:17-28`). `DeliveryMethod` на wire: ReliableUnordered/Sequenced/ReliableOrdered/ReliableSequenced/Unreliable (`crates/litenet/src/packet.rs:90-112`).

### MTU / packet sizing

`[SOURCE_ANALYSIS]` LiteNetLib MTU фиксирован `MTU=1024`, `MAX_PACKET_SIZE=1432`, `PROTOCOL_ID=13`, `WINDOW_SIZE=64`, `MAX_SEQUENCE=32768`, fragment header `6`, channeled header `4` (`crates/litenet/src/packet.rs:3-22`). MTU discovery фактически не используется; `MtuCheck` может отвечать `MtuOk`, но конфиг по умолчанию держит MTU фиксированным (`crates/litenet/src/packet.rs:13-14`, `crates/litenet/src/host.rs:954-965,1099`). `UdpHost` выделяет один receive buffer `MAX_PACKET_SIZE * 2` (`crates/litenet/src/udp.rs:33`).

`[SOURCE_ANALYSIS]` На Mirror-уровне `ServerConfig` рассчитывает лимиты: `max_packet_size(ReliableOrdered|ReliableUnordered)=65535*(mtu-6)`, Sequenced=`mtu-4`, Unreliable=`mtu-1`; `max_message_size` уменьшает лимит на timestamp/varint overhead (`crates/sl-net/src/server.rs:63-81`). Batcher использует `TIMESTAMP_SIZE=8` в batch payload (`crates/mirror-proto/src/batch.rs:9-10,58-73`).

### Resend / ACK / sequencing

`[SOURCE_ANALYSIS]` Reliable window = 64. `PendingPacket::try_send` повторно шлёт пакет, когда прошло `resend_delay * 10000` ticks; `resend_delay = 25.0 + 2.1 * avg_rtt` (`crates/litenet/src/channel.rs:81-95,186-211`, `crates/litenet/src/host.rs:138-140,237-242`). ACK передаётся битовой картой в `outgoing_acks` (Ack packet, channel id), `must_send_acks` форсирует отправку ACK (`crates/litenet/src/channel.rs:98-112,119-120,186-190,213-235,257-315`). Ordered/Unordered reliable каналы используют `received_packets`/`early_received`; Sequenced отбрасывает старые sequence без ACK-надёжности (`crates/litenet/src/channel.rs:105-106,137-140,290-314,318-413`).

### Fragment bounds / reassembly

`[SOURCE_ANALYSIS]` Отправка: если data+header > MTU, пакет фрагментируется только для ReliableOrdered/ReliableUnordered; `per_fragment = MTU - header - FRAGMENT_HEADER_SIZE` (`crates/litenet/src/host.rs:538-559`, `crates/litenet/src/packet.rs:19-20`). Приём: фрагменты собираются в `IncomingFragments.parts: BTreeMap<u16,Packet>`, есть лимит `32 * channels * 2` активных fragment groups, TTL 10s, `max_reassembled_size` default 8 MiB, `max_fragments` default `u16::MAX` (`crates/litenet/src/host.rs:70,84,96-102,152-160,979-995,1168-1207`). `[NOT_MEASURED]` Реальная частота фрагментации/дропов/таймаутов на боевой нагрузке.

---

## 2) Inbound путь и число копий: datagram → Mirror event

`[SOURCE_ANALYSIS]` Цепочка приёма: `main` loop → `NetDriver::poll_receive` → `UdpHost::poll` → `socket.recv_from` в общий buffer → `Host::receive(from, &buffer[..n], Instant::now())` → `Host::update(Instant::now())` → `UdpHost::flush` → `NetDriver` дренирует `host.poll_event()` в `Vec<Event>` и роутит в `MirrorServer` (`crates/slrusted/src/main.rs:2571-2574`, `crates/sl-net/src/driver.rs:87-115`, `crates/litenet/src/udp.rs:41-66`). `Host::receive` копирует datagram в `Packet(data.to_vec())` после verify (`crates/litenet/src/host.rs:628-637`).

`[SOURCE_ANALYSIS]` LiteNetLib `Host::update` обрабатывает таймауты, ping/pong, resend, unreliable queue и превращает готовые user packets в `Event::Receive { data: ... }` / connection events (`crates/litenet/src/host.rs:364-366,970-1131`, отчёт `05`). Надёжные/merged/fragmented пути создают дополнительные `Vec<u8>`/`Packet` копии при разборе/сборке (`crates/litenet/src/host.rs:830-854,909-952,1154-1158,1197-1207`, `crates/litenet/src/channel.rs:83-95,237-254`, отчёт `05`, раздел 6).

`[SOURCE_ANALYSIS]` `NetDriver` конвертирует LiteNetLib events: `Connected` → `mirror.on_connected`, `Disconnected` → `mirror.on_disconnected`, `Receive` → `mirror.on_data`, connection requests проверяются через `NetHandler::connection_request` до accept (`crates/sl-net/src/driver.rs:97-113`). `MirrorServer::on_data` ищет connection, делает `unbatch`, считает `batches_in/messages_in`, кладёт сообщения во временный `Vec<&[u8]>` и dispatch'ит каждое; при ошибке dispatch считает malformed и дисконнектит после обработки оставшихся сообщений batch (`crates/sl-net/src/server.rs:348-372`).

`[SOURCE_ANALYSIS]` `dispatch` читает remote timestamp, декодирует `Message`, применяет token bucket для `Command`/`EntityState`/незарегистрированных message id; `Ready/AddPlayer/Ping/Pong/TimeSnapshot` не rate-limit'ятся этим bucket'ом. Неизвестный/незарегистрированный id после `unpack` → disconnect, server-only types → disconnect. Валидные события ставятся в `events: VecDeque<ServerEvent>` (`crates/sl-net/src/server.rs:374-471`). `ServerEvent::Message` хранит `payload.to_vec()` (`crates/sl-net/src/server.rs:460-465`).

`[ESTIMATED]` Число копий datagram→Mirror event не фиксировано одной константой: минимум есть copy в `Packet(data.to_vec())` на приёме UDP; далее зависят от типа пакета (merged/reliable merged/fragment/reassembly/unreliable) и от того, становится ли payload `ServerEvent::Message`/owned `Message`. Для обычного small reliable/unreliable user message порядок обычно 2–4 копий/alloc до попадания в `MirrorServer` event queue, но точный счёт `[NOT_MEASURED]`.

---

## 3) Outbound путь: `entity_states`, `tick_cache`, `Batcher`, cadence, quantization

`[SOURCE_ANALYSIS]` Outbound управляется `NetDriver::poll_send`: берёт `now`, вызывает `mirror.broadcast(now, |conn| handler.entity_states(conn, now))`, затем `pump()`, затем `udp.flush()` (`crates/sl-net/src/driver.rs:117-124`). В `slrusted` это вызывается каждый цикл после обработки входящих событий (`crates/slrusted/src/main.rs:3377-3379`).

`[SOURCE_ANALYSIS]` `MirrorServer::broadcast` — send tick по `send_rate`: `interval = 1.0 / send_rate`, если `now < last_send_time + interval` — не send tick; иначе `last_send_time` квантуется на границу интервала. Для каждого connection: inactivity timeout check, для ready — `TimeSnapshot` (UNRELIABLE) и `entity_states(conn)` как RELIABLE `Message::EntityState`, периодический `Ping` по `PING_INTERVAL=2.0s` (UNRELIABLE), затем drain всех batchers в `transmits` (`crates/sl-net/src/server.rs:30-31,542-585`).

`[SOURCE_ANALYSIS]` `World::entity_states(conn, now)` кэширует сериализацию на send tick: при смене `tick_time` очищает `tick_cache`, для каждого observed объекта сериализует `serialize_server(..., initial=false, now)` один раз и сохраняет `(owner, observers)` payload; затем для запрошенного `conn` возвращает только payload объектов, где `observers.contains(&conn)`, выбирая owner/observer вариант и клонируя payload в `Message::EntityState` (`crates/sl-net/src/world.rs:64-76,310-347`). `server_only` объекты не попадают в observer spawn/entity states; `force_hidden` блокирует spawn/observer рассылку (`crates/sl-net/src/world.rs:22-23,122-129,172-192,216-241,315-322`).

`[SOURCE_ANALYSIS]` `MirrorServer::send_packed` проверяет `max_message_size`, выбирает/создаёт per-connection per-channel `Batcher`, вызывает `batcher.add_message(packed, now)`, инкрементирует `messages_out` (`crates/sl-net/src/server.rs:479-505`). `Batcher` хранит `VecDeque<NetworkWriter>` полных batch и текущий writer; `add_message` пишет varint length + message, flush'ит по threshold; `take_batch` отдаёт готовый `Vec<u8>` (`crates/mirror-proto/src/batch.rs:12-55`). `broadcast` дренирует batchers в `transmits` с `delivery = CHANNELS[channel]` (`crates/sl-net/src/server.rs:571-585`).

`[SOURCE_ANALYSIS]` `NetDriver::pump` переводит Mirror transmits в `Host::send(peer, channel, delivery, &data)`, затем обрабатывает disconnect queue (`crates/sl-net/src/driver.rs:134-147`). `Host::send`/channels далее упаковывают в LiteNetLib packets, надёжные копируются в pending/outgoing/merged структурах, `poll_transmit` отдаёт datagram bytes, `UdpHost::flush` отправляет в сокет (`crates/litenet/src/host.rs:338-348,503-565`, `crates/litenet/src/channel.rs:83-95,149-211`, `crates/litenet/src/udp.rs:56-66`).

`[SOURCE_ANALYSIS]` Отдельного общего “network quantization layer” в `sl-net`/`mirror-proto` для всех entity states не видно: `SyncVars` сериализуют те bytes, которые компоненты записали через `set/encode`; `serialize_component` пишет dirty mask + payload bytes как есть (`crates/mirror-proto/src/component.rs:59-67,87-104,248-265,289-348`). `[SOURCE_ANALYSIS]` Квантование/компрессия есть в отдельных подсистемах данных: SCP-079 camera axes compress/uncompress, waypoints/relative positions используют компрессию/ограничения, движение/FPC имеет отдельные механики синхронизации (`crates/sl-game/src/scp079/cameras.rs:35-102`, `crates/sl-game/src/waypoints.rs:109-153,386-392`, `docs/door-collision-stability.md`, `docs/scp079-implementation.md`). `[ESTIMATED]` Эти подсистемные квантования уменьшают payload отдельных сообщений, но не заменяют анализ полного EntityState размера.

---

## 4) Visibility/observers, spawn/despawn, SyncVar/SyncList dirty tracking, существующие оптимизации

### Observers / spawn / despawn

`[SOURCE_ANALYSIS]` `NetObject` хранит `observers: BTreeSet<ConnectionId>`, `server_only`, `force_hidden`, owner, components (`crates/sl-net/src/world.rs:17-30`). `World::spawn` назначает `next_net_id`, вставляет объект, добавляет всех ready non-host connections как observers, кроме `force_hidden`, и делает `spawn_observers_for_connection` (`crates/sl-net/src/world.rs:108-132`). `add_player`/`add_host_player` добавляют player net id, ставят ready, отправляют snapshot существующих объектов; `on_ready` отправляет snapshot только если ещё не ready (`crates/sl-net/src/world.rs:134-170`).

`[SOURCE_ANALYSIS]` `spawn_observers_for_connection` шлёт `ObjectSpawnStarted`, затем `Spawn` для каждого видимого объекта, затем `ObjectSpawnFinished` по RELIABLE (`crates/sl-net/src/world.rs:172-192`). `add_observer` помечает все компоненты dirty (`set_all_dirty` / `clear_dirty(now)` по текущей семантике компонента) перед spawn, чтобы новый observer получил актуальное состояние (`crates/sl-net/src/world.rs:194-213`, `crates/mirror-proto/src/component.rs:74-85,241-246`). `destroy` отправляет `ObjectDestroy` observers и удаляет объект; `clear_scene` чистит объекты/players/cache, но net id monotonic (`crates/sl-net/src/world.rs:83-89,243-252`).

`[SOURCE_ANALYSIS]` В `World` нет distance/room visibility culling; видимость в основном observer set + `force_hidden/server_only` (`crates/sl-net/src/world.rs:122-129,172-192,310-347`, отчёт `04`). `[NOT_MEASURED]` Выигрыш от interest management/LOD репликации.

### SyncVar / SyncList dirty tracking

`[SOURCE_ANALYSIS]` `SyncVars` хранит `dirty: u64` и значения `Vec<Vec<u8>>`; `set` помечает dirty bit только при реальном изменении bytes (`crates/mirror-proto/src/component.rs:25-45,59-67,73-85`). `serialize` пишет dirty mask и dirty values; initial пишет все поля (`crates/mirror-proto/src/component.rs:87-104`).

`[SOURCE_ANALYSIS]` `SyncList` хранит items и `changes: Vec<ListChange>` с owned bytes; `serialize_delta` пишет changes, `serialize_all` пишет full state; `clear_changes` очищает delta после отправки. `reset/reset_bytes` генерируют полный reset change (`crates/mirror-proto/src/component.rs:107-200`).

`[SOURCE_ANALYSIS]` `ComponentState::is_dirty(now)` учитывает sync interval и dirty SyncVars/SyncLists; `clear_dirty(now)` обновляет `last_sync_time` и чистит dirty bits/changes (`crates/mirror-proto/src/component.rs:227-246`). `serialize_server` собирает owner/observer masks, пишет component index + payload; owner получает Owner+Observers компоненты, observers — только Observers (`crates/mirror-proto/src/component.rs:248-348`).

### Уже существующие оптимизации

`[SOURCE_ANALYSIS]` Есть `tick_cache` в `World` для сериализации entity states один раз на send tick (`crates/sl-net/src/world.rs:72-76,313-325`). Есть dirty tracking SyncVar/SyncList и `sync_interval` gate (`crates/mirror-proto/src/component.rs:59-67,227-246`). Batcher объединяет сообщения в batch до threshold (`crates/mirror-proto/src/batch.rs:12-55`). `Host::send` использует reliable merged для мелких надёжных пакетов (`crates/litenet/src/channel.rs:114-184`). `add_observer` dirty'ит state перед spawn, избегая специального второго initial протокола (`crates/sl-net/src/world.rs:194-213`). `[ESTIMATED]` Эти оптимизации уменьшают CPU/alloc/bytes относительно наивной per-connection per-object full serialization, но эффект `[NOT_MEASURED]`.

---

## 5) Voice path и вопрос RELIABLE-vs-unreliable (compatibility risk, NOT_MEASURED)

`[SOURCE_ANALYSIS]` Входящий voice: `slrusted` роутит обычное Mirror message с id `voice::MESSAGE` в `Session::on_voice` (`crates/slrusted/src/main.rs:2714-2722`, `crates/sl-game/src/voice.rs:11-17`). `voice::Frame::read` валидирует max payload/header, читает speaker id, channel, Opus length/content (`crates/sl-game/src/voice.rs:131-157`). `Session::on_voice` проверяет ready/verified, маппинг conn→player, роль/канал, rate limit, mute/intercom/radio/proximity/SCP chat правила, формирует per-target packed voice message и отправляет `server.send_packed(target, packet, RELIABLE, now)` (`crates/sl-game/src/session.rs:2972-3102`). Radio positions тоже шлются RELIABLE через `send_packed` (`crates/sl-game/src/session.rs:3107-3128`).

`[SOURCE_ANALYSIS]` Транспорт LiteNetLib имеет unreliable/sequenced delivery; Mirror batcher может писать в любой channel, а `ServerConfig` задаёт разные max packet sizes для sequenced/unreliable (`crates/litenet/src/host.rs:503-536`, `crates/sl-net/src/server.rs:17-28,63-81`). Однако текущий voice path в `Session::on_voice` использует `RELIABLE` (`crates/sl-game/src/session.rs:14,3102,3126`).

`[NOT_MEASURED]` **Compatibility/perf risk:** отправка голосовых кадров/позиций по RELIABLE может увеличивать задержку при loss/retransmit и head-of-line эффекты внутри надёжного канала; перевод на Unreliable/Sequenced может улучшить latency, но это **compatibility risk** для поведения клиента/протокола SCP:SL 14.2.9 и должен проверяться только измерениями и клиентским QA. Нельзя считать текущий выбор ошибкой или безопасной оптимизацией без evidence.

---

## 6) Auth/crypto: per-join и AES per admin message

`[SOURCE_ANALYSIS]` Preauth выполняется на connection request path: `NetDriver::poll_receive` получает `ConnectionRequest`, вызывает handler `connection_request` до accept/reject (`crates/sl-net/src/driver.rs:97-107`). `Preauth` проверяет формат/версии/expiration/signature/challenge/reject policy; при `use_challenge` выполняется ECDSA verify, есть rate limit/backoff (`crates/sl-auth/src/preauth.rs:151-153,326-364,527-536,644-666`, отчёт `05`, раздел 9). `[NOT_MEASURED]` CPU стоимость ECDSA preauth под burst join.

`[SOURCE_ANALYSIS]` Игровая auth после Mirror connect: клиент шлёт `RequestAuthentication`; сервер может генерировать ECDH keys, проверяет signed token, public key, ECDH signature, выводит AES key и устанавливает `EncryptedChannel` key (`crates/sl-game/src/auth.rs:273-351,445-448`, `crates/sl-auth/src/auth.rs:261-267`, `crates/sl-auth/src/token.rs:135-173`, `crates/sl-crypto/src/ecdh.rs:12-34`, `crates/sl-auth/src/channel.rs:52-65`). Это per-join/per-authentication стоимость. `[NOT_MEASURED]` Доля auth CPU в общем тике.

`[SOURCE_ANALYSIS]` Admin/RemoteAdmin encrypted channel: `EncryptedChannel::pack` для encrypted channel пишет security level + counter + AES-GCM ciphertext; `aes::encrypt` генерирует random 32-byte nonce через `OsRng`, создаёт `Cipher::new_from_slice(key)` на каждый вызов, шифрует и возвращает `nonce || ciphertext || tag` (`crates/sl-auth/src/channel.rs:76-100,102-137`, `crates/sl-crypto/src/aes.rs:23-39,41-51`). `decrypt` тоже создаёт cipher per message (`crates/sl-crypto/src/aes.rs:41-51`). Unencrypted допускается только там, где канал это разрешает (game console semantics), иначе `Unencrypted` error (`crates/sl-auth/src/channel.rs:25-28,120-137`). `[NOT_MEASURED]` Стоимость AES-GCM per admin message и влияние на p99 latency.

`[SOURCE_ANALYSIS]` Central key refresh делается отдельным blocking refresh flow с cache/interval/backoff, результат применяется через `mpsc` в main loop; это не per-packet hot path (`crates/slrusted/src/main.rs:1240-1309,2381-2385`, `crates/sl-auth/src/central.rs:19-20,82-90,122-143,168-180`, отчёт `05`).

---

## 7) Очереди/лимиты/rate limits/fragments и trade-offs

| Область | Механизм | Источник | Trade-off `[SOURCE_ANALYSIS/ESTIMATED]` |
|---|---|---|---|
| UDP receive | Non-blocking `recv_from` loop до `WouldBlock`, один buffer `MAX_PACKET_SIZE*2` | `crates/litenet/src/udp.rs:33,41-54` | `[ESTIMATED]` Простая модель без отдельного IO потока; при burst может упираться в отсутствие receive budget/копирования. |
| LiteNetLib transmit | `Host::transmit: VecDeque<(SocketAddr,Vec<u8>)>`, `max_transmit_queue=65536`, `transmit_bytes` counter | `crates/litenet/src/host.rs:117-127,296-299,338-362` | `[SOURCE_ANALYSIS]` Ограничивает память/очередь; `[ESTIMATED]` при переполнении возможны drop/pressure. |
| LiteNetLib unreliable queue | `Peer.unreliable: Vec<Packet>`, `max_unreliable_queue=4096` | `crates/litenet/src/host.rs:117-127,503-536` | `[SOURCE_ANALYSIS]` Bound есть; `[ESTIMATED]` старые unreliable могут вытесняться/дропаться, снижая latency ценой потерь. |
| Reliable resend | window 64, pending packets cloned on resend, resend by RTT | `crates/litenet/src/channel.rs:81-95,186-211` | `[ESTIMATED]` Надёжность ценой CPU/alloc/latency при loss. |
| Fragments | per-fragment `MTU-header-6`, reassembly TTL 10s, `max_reassembled_size=8MiB`, max active groups `32*channels*2` | `crates/litenet/src/host.rs:96-102,538-559,979-995,1168-1207` | `[SOURCE_ANALYSIS]` Защита от бесконечной сборки; `[ESTIMATED]` большие/slow fragments могут дропаться по TTL/лимитам. |
| Mirror batch | per connection/channel `Batcher`, threshold from `max_packet_size` | `crates/sl-net/src/server.rs:479-505`, `crates/mirror-proto/src/batch.rs:12-55` | `[ESTIMATED]` Меньше datagram overhead, но добавляет микробатчинг/копирование. |
| Mirror rate limit | token bucket для `Command`, `EntityState`, незарегистрированных message ids; malformed disconnect | `crates/sl-net/src/server.rs:374-417,451-466` | `[SOURCE_ANALYSIS]` Защита от flood/malformed; `[ESTIMATED]` ложные срабатывания при резких burst требуют калибровки. |
| Send cadence | `send_rate` tick, `PING_INTERVAL=2s`, `TimeSnapshot` unreliable, entity states reliable | `crates/sl-net/src/server.rs:30-31,542-585` | `[ESTIMATED]` Фиксированный cadence стабилизирует бюджет, но пропущенные tick boundaries и burst payload дают jitter. |
| Voice | validated/rate-limited in gameplay, currently sent RELIABLE | `crates/sl-game/src/voice.rs:131-157`, `crates/sl-game/src/session.rs:2972-3102` | `[NOT_MEASURED]` Надёжность vs latency/HOL; compatibility risk. |
| Auth/preauth | challenge/rate limits/signature verification; encrypted channel replay counter | `crates/sl-auth/src/preauth.rs:326-364,527-536,644-666`, `crates/sl-auth/src/channel.rs:76-137` | `[ESTIMATED]` Security/anti-replay ценой per-join/per-admin-message CPU. |

---

## 8) Статические hot spots (приоритеты, file:line)

Приоритеты здесь `[ESTIMATED]` по вероятному влиянию на CPU/alloc/latency при росте игроков/объектов/голоса; подтверждение требует измерений `[NOT_MEASURED]`.

| Приоритет | Hot spot | Почему важно | Evidence | Риск/замечание |
|---|---|---|---|---|
| P1 | Per-send-tick entity replication | `broadcast` для каждого ready conn запрашивает `entity_states`; `World::entity_states` сериализует observed objects на tick, затем клонирует payload в `Message::EntityState` | `crates/sl-net/src/server.rs:542-585`, `crates/sl-net/src/world.rs:310-347` | `[ESTIMATED]` Основной сетевой CPU/alloc hot spot при росте observers×objects. |
| P1 | Serialization/copy chain | `SyncVars/ComponentState/Message/Batcher/Host` создают несколько `Vec<u8>`/writer копий на путь object→wire | `crates/mirror-proto/src/component.rs:59-104,248-348`, `crates/mirror-proto/src/messages.rs:127-271`, `crates/mirror-proto/src/batch.rs:31-55`, `crates/litenet/src/host.rs:503-565,628-637`, отчёт `12` | `[ESTIMATED]` Много малых alloc/copy; оптимизация требует аккуратного ownership дизайна. |
| P1 | Reliable resend/queue pressure | Pending reliable packets клонируются при resend, окно 64, merge/resend/ACK обслуживаются в update/send path | `crates/litenet/src/channel.rs:81-95,149-235`, `crates/litenet/src/host.rs:338-362,970-1131` | `[NOT_MEASURED]` При loss/retransmit может доминировать latency и CPU. |
| P2 | Inbound datagram processing | Каждый datagram копируется `Packet(data.to_vec())`; `poll` читает до `WouldBlock`; update обрабатывает таймеры/очереди | `crates/litenet/src/udp.rs:41-54`, `crates/litenet/src/host.rs:628-637,970-1131` | `[ESTIMATED]` Burst UDP может съесть CPU; нет отдельного receive budget. |
| P2 | Voice RELIABLE path | Voice frames валидируются, пакуются и шлются через `send_packed(..., RELIABLE, ...)` | `crates/sl-game/src/voice.rs:131-166`, `crates/sl-game/src/session.rs:2972-3128` | `[NOT_MEASURED]` Возможный HOL/latency risk; compatibility-sensitive. |
| P2 | Auth/crypto per join/admin msg | ECDSA/ECDH/token verify при auth; AES-GCM cipher+nonce+alloc на каждое encrypted admin message | `crates/sl-auth/src/preauth.rs:527-536,644-666`, `crates/sl-game/src/auth.rs:273-351,445-448`, `crates/sl-auth/src/channel.rs:76-137`, `crates/sl-crypto/src/aes.rs:23-51` | `[NOT_MEASURED]` Обычно не per-tick для всех, но дорогие spikes при join/admin activity. |
| P3 | Mirror dispatch decode/alloc | `Message::decode` делает owned payload/string копии; dispatch создаёт `ServerEvent::Message { payload: payload.to_vec() }` | `crates/mirror-proto/src/messages.rs:127-271`, `crates/sl-net/src/server.rs:399-471` | `[ESTIMATED]` Лишние копии на command-heavy/unknown-message paths. |
| P3 | Observer representation | `observers` — `BTreeSet<ConnectionId>`; entity_states проверяет `contains` на объект | `crates/sl-net/src/world.rs:29,327-330` | `[ESTIMATED]` Может быть приемлемо при текущих размерах, но масштабируется хуже плотного bitset. |

---

## 9) План измерений (без результатов, только план/плейсхолдеры)

`[NOT_MEASURED]` Ниже только план. Значения intentionally не заполнены.

| Метрика | Как снимать | Единица | Нагрузка/сценарий | Placeholder |
|---|---:|---|---|---|
| Outbound bytes/sec | `sl-metrics`/socket counters/pcap; correlate with `send_rate`, player count | bytes/s | idle, 10/20/30 players, combat, voice active | `TBD` |
| Inbound bytes/sec | `sl-metrics`/socket counters/pcap | bytes/s | same scenarios | `TBD` |
| Packets/datagrams in/out | `datagrams_in/out`, pcap | packets/s | idle/burst/voice/flood test | `TBD` |
| Per-message type histogram | count `ServerEvent`/`Message` types, packed size buckets | count, bytes | join, spawn, movement, SCP abilities, voice, admin | `TBD` |
| EntityState bytes per tick | instrument `World::entity_states` payload sizes before send | bytes/tick, bytes/object | N players × M observed objects | `TBD` |
| Batcher efficiency | batch count, avg/max batch size, messages/batch | bytes, count | send_rate 20/30/60 | `TBD` |
| Retransmits / ACKs / RTT | LiteNetLib counters/timers instrumentation | count, ms | induced loss/jitter profiles | `TBD` |
| Fragmentation/reassembly | fragment send count, reassembly success/timeout/drop | count | large SyncVar/spawn bursts | `TBD` |
| Queue depths | `transmit`, unreliable queue, batcher backlog, event queue | items, bytes | steady + burst | `TBD` |
| CPU hotspots | profiler (Windows ETW/VTune/superluminal) on staging build | %CPU, samples | representative match scenarios | `TBD` |
| Allocations/copies | allocator/profiler, allocation traces in hot paths | allocs/s, bytes/s | entity_states, decode, batch, voice | `TBD` |
| Voice latency/loss behavior | capture client-perceived latency, packet loss, RELIABLE vs alternative in isolated prototype | ms, %loss | voice-only + mixed gameplay | `TBD` |
| Auth cost | measure preauth/auth handlers and AES per admin message | ms/op, ops/s | join storm, admin command burst | `TBD` |

**Правила интерпретации:** `[NOT_MEASURED]` любые выводы о “лучше/хуже на X%” запрещены до получения трасс. Сравнивать только одинаковые сценарии, seed/loadout, конфиг `send_rate`, число игроков, карту, включённый/выключенный voice/admin трафик.

---

## Краткие выводы

- `[SOURCE_ANALYSIS]` Транспорт — LiteNetLib-style, sans-IO, без KCP и без отдельного UDP потока; сокет поллится в главном цикле.
- `[SOURCE_ANALYSIS]` Надёжность/порядок обеспечиваются sequencing+ACK+resend окном 64; MTU фиксирован 1024, есть fragment/reassembly bounds.
- `[SOURCE_ANALYSIS]` Outbound использует send tick `1/send_rate`, per-tick `entity_states` cache, per-connection/channel `Batcher`.
- `[SOURCE_ANALYSIS]` Visibility — observer set + `force_hidden/server_only`; SyncVar/SyncList dirty tracking уже есть.
- `[NOT_MEASURED]` Главные риски для проверки: entity-state alloc/copy cost, retransmit under loss, voice RELIABLE latency/HOL, auth/crypto spikes.
