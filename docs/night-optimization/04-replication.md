# Ночная оптимизация 04 — репликация

| Параметр | Значение |
|---|---|
| Дата | 2026-11-29 |
| Ветка | `opt/night-04-replication` |
| Базовый HEAD | `7956bc30a3e548d09522faf6d81c502e75ddd92b` |
| Состояние | локальный коммит после валидации, без merge/rebase/push |
| Машина | та же, что в `docs/performance-audit/raw/env-2026-11-29.md`: i5-11400F, Windows 11, rustc/cargo 1.99.1 |
| Игровой клиент | не запускался |

## 1. Суть изменения

Оптимизирован outbound-путь Mirror-репликации: подготовка состояния объектов и рассылка
`EntityState` по observers. Протокол, батчинг, транспорт, игровая сессия и общие документы
проекта не менялись.

Что сделано:

- `World` получил переиспользуемый `TickPlan` на один send tick:
  - `payloads` — сырые `(owner, observers)`-payloads, как и раньше;
  - `visible` — один раз построенные списки видимых состояний для каждого соединения;
  - `packed` — готовые полные Mirror-сообщения `EntityState`, по одному коду на уникальный payload.
- В `prepare_tick` вектор `&mut dyn Component` переиспользуется между объектами. Раньше
  `components_mut()` выделял `Vec` для каждого из ~950 объектов на каждом send tick.
- `entity_states` сохранён как legacy-API для тестов и внешних вызывающих сторон. Он по-прежнему
  возвращает owned `Vec<Message>`, но больше не сканирует дерево объектов для каждого соединения.
- Добавлен `entity_states_packed(conn, now, emit)`: он отдаёт уже закодированные байты без клона
  payload и без повторного кодирования для каждого observer.
- Добавлен `MirrorServer::broadcast_packed`; обычный `broadcast` через `broadcast_inner` сохранил
  прежний порядок сообщений, канал, лимиты и батчинг.
- `NetHandler` получил метод с default-реализацией `entity_states_packed`, который передаёт
  управление в `entity_states`. Существующие обработчики не ломаются; production `SendFrame`
  переопределяет его и использует быстрый путь.
- В `mirror-proto` добавлены `write_entity_state_body` и `write_entity_state`. Обычный
  `Message::encode` теперь вызывает тот же body-helper, поэтому быстрый путь не может разойтись с
  легаси-кодировщиком или записать message id дважды.
- Инвалидация плана на `destroy`, `on_disconnected` и `clear_scene`: объект не может вернуться в
  уже подготовленном тике через кэш.

## 2. Сложность и аллокации

| | До | После (packed) |
|---|---|---|
| Подготовка тика | `O(objects)` сериализация + `objects` аллокаций `Vec<&mut dyn Component>` | `O(objects)` сериализация + одна переиспользуемая аллокация reference-вектора |
| Для каждого соединения | `O(objects * log observers)` обход `BTreeMap` + проверка `BTreeSet`, клон payload в `Message` | `O(visible pairs)` проход по готовому `Vec<VisibleState>`, `emit(&[u8])` без клона |
| Кодирование `EntityState` | по разу на `(connection, object)` внутри `broadcast` | по разу на уникальный `(net_id, owner/observer payload)` за тик |
| Итог | `O(objects + C*objects*log observers + C*dirty bytes)`, много мелких аллокаций | `O(objects + object-observer pairs + dirty bytes)`; разветвление fan-out остаётся неизбежным |

`entity_states` (legacy) всё ещё клонирует payload для каждого observer, но не делает повторный
обход всех объектов и не выделяет reference-вектор на каждый объект. Production-путь
(`NetDriver::poll_send` → `SendFrame`) использует packed-вариант.

Семантика `now` сохранена: состояние сериализуется при первом запросе тика и кэшируется до смены
`now`. Изменение SyncVar внутри уже подготовленного тика не попадёт в этот же тик — так же, как и
до оптимизации.

## 3. Корректность и совместимость

- `broadcast_packed_emits_exactly_the_same_batches_as_broadcast` сравнивает полные `Vec<Transmit>`
  для legacy и packed путей побайтово, включая `TimeSnapshot`, `EntityState`, `Ping`, порядок
  сообщений и разбиение на батчи.
- `packed_states_are_wire_identical_to_owned_messages` сравнивает `Message::encode()` с
  `entity_states_packed` для observer-only и owner-only компонентов, в том числе при повторном
  запросе того же `now`.
- `packed_states_follow_dirty_ticks_and_lifecycle_changes` покрывает dirty-тики, destroy в
  подготовленном тике, поздний spawn, disconnect и `clear_scene`.
- `send_packed` — уже существующий публичный путь, используемый голосом; батчинг, channel,
  `max_message_size` и счётчик `messages_out` не изменились.
- Сигнатура `NetHandler` расширена default-методом: внешние/plug-in обработчики продолжают
  работать через `entity_states` и получают те же байты.

## 4. Измерения

### Методика

- In-process `cargo run --release -p sl-net --example replication_bench`, без UDP, gameplay и
  реального клиента.
- 2000 тиков на конфигурацию; 1 warmup + 3 измеренных прогона.
- До: `git archive 7956bc3` в отдельный каталог во временной папке и отдельный `CARGO_TARGET_DIR`,
  чтобы не смешивать артефакты с оптимизированной веткой.
- После: рабочее дерево `opt/night-04-replication`.
- Все сборки/запуски через `& D:\SLRusted-night\run-locked.ps1 ...`.

Команды воспроизведения:

```powershell
# Базовый коммит (до изменений)
git archive 7956bc3 -o "$env:TEMP\slrusted-baseline-04.zip"
# распаковать ZIP в $env:TEMP\slrusted-baseline-04, затем в этом каталоге:
# baseline-run.ps1 выставляет CARGO_TARGET_DIR в локальный target
& D:\SLRusted-night\run-locked.ps1 powershell -NoProfile -ExecutionPolicy Bypass -File .\baseline-run.ps1

# Оптимизированная ветка
& D:\SLRusted-night\run-locked.ps1 cargo run --release -p sl-net --example replication_bench
```

`baseline-run.ps1`:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
cargo run --release -p sl-net --example replication_bench
exit $LASTEXITCODE
```

### Результаты, µs/tick

До оптимизации (`7956bc3`, legacy `World::entity_states`):

| Конфигурация | run 1 | run 2 | run 3 | медиана |
|---|---:|---:|---:|---:|
| 450 / 1, clean | 1.3 | 1.4 | 1.2 | 1.3 |
| 450 / 1, 10% dirty | 1.7 | 1.3 | 1.5 | 1.5 |
| 450 / 20, clean | 15.4 | 11.4 | 11.1 | 11.4 |
| 450 / 20, 10% dirty | 13.2 | 11.5 | 11.2 | 11.5 |
| 450 / 40, clean | 26.1 | 22.2 | 21.8 | 22.2 |
| 450 / 40, 10% dirty | 24.4 | 22.7 | 21.6 | 22.7 |
| 950 / 40, clean | 53.6 | 48.7 | 47.4 | 48.7 |
| 950 / 40, 10% dirty | 54.2 | 49.0 | 49.0 | 49.0 |

После оптимизации, legacy-owned вызов `entity_states` (совместимый API):

| Конфигурация | run 1 | run 2 | run 3 | медиана |
|---|---:|---:|---:|---:|
| 450 / 1, clean | 0.7 | 0.7 | 0.8 | 0.7 |
| 450 / 1, 10% dirty | 0.9 | 0.9 | 0.9 | 0.9 |
| 450 / 20, clean | 1.0 | 0.9 | 1.0 | 1.0 |
| 450 / 20, 10% dirty | 1.3 | 1.1 | 1.2 | 1.2 |
| 450 / 40, clean | 1.2 | 1.2 | 1.2 | 1.2 |
| 450 / 40, 10% dirty | 1.5 | 1.3 | 1.4 | 1.4 |
| 950 / 40, clean | 2.1 | 2.0 | 2.9 | 2.1 |
| 950 / 40, 10% dirty | 2.4 | 2.2 | 2.7 | 2.4 |

После оптимизации, production packed-путь `entity_states_packed`:

| Конфигурация | run 1 | run 2 | run 3 | медиана |
|---|---:|---:|---:|---:|
| 450 / 1, clean | 0.8 | 0.7 | 1.0 | 0.8 |
| 450 / 1, 10% dirty | 0.9 | 0.9 | 0.9 | 0.9 |
| 450 / 20, clean | 1.0 | 0.8 | 0.9 | 0.9 |
| 450 / 20, 10% dirty | 1.2 | 1.0 | 1.2 | 1.2 |
| 450 / 40, clean | 1.1 | 1.0 | 1.0 | 1.0 |
| 450 / 40, 10% dirty | 1.2 | 1.1 | 1.2 | 1.2 |
| 950 / 40, clean | 2.1 | 1.9 | 2.0 | 2.0 |
| 950 / 40, 10% dirty | 2.2 | 2.1 | 2.4 | 2.2 |

Ключевые медианные ускорения packed-пути относительно базового коммита:

| Конфигурация | до, µs | после, µs | ускорение |
|---|---:|---:|---:|
| 450 / 40, clean | 22.2 | 1.0 | ~22x |
| 950 / 40, clean | 48.7 | 2.0 | ~24x |
| 950 / 40, 10% dirty | 49.0 | 2.2 | ~22x |
| 450 / 20, clean | 11.4 | 0.9 | ~13x |

Основной выигрыш на чистых тиках даёт устранение 950 выделений `Vec<&mut dyn Component>` за тик.
Дополнительный выигрыш packed-пути — отсутствие клона payload и повторного кодирования на каждого
observer. При 450 / 1 разница в пределах шума: там нет fan-out, а работа доминируется самой
сериализацией.

### Ограничения измерений

- Это микробенч `World`, не полный `session_bench`, не сетевой pcap и не реальная нагрузка
  сервера. UDP-отправка, LiteNetLib resend и gameplay-источники dirty-состояний не измерялись.
- Ранее в журнале фиксировались зашумлённые базовые значения 66–78 µs для 950 / 40 при параллельной
  активности агентов. В финальную таблицу они не включены: базовый коммит был пересобран и
  перезапущен в изоляции через отдельный target-каталог.
- Значения округлены до 0.1 µs; p99 и RSS отдельно не снимались.

## 5. Риски и конфликты

- `TickPlan` хранит зафиксированный на тик вид objects→observers для текущего `now`. Прямые публичные
  изменения `force_hidden` или `owner` после `prepare_tick` не отслеживаются. В текущем `sl-game`
  таких мутаций нет; новые изменения должны идти через spawn/destroy/disconnect или следующий `now`.
- Память: `visible` и `packed` живут между тиками и очищаются/переиспользуются. Размер
  `visible` — `object-observer pairs`, размер `packed` — уникальные dirty payloads. Отдельный
  RSS-замер не проводился.
- `entity_states` оставлен ради совместимости и всё ещё аллоцирует `Vec<Message>`; новый быстрый
  путь используется только там, где вызывающий применяет `broadcast_packed`/packed handler.
- `flush` и `flush_with_states` намеренно оставлены на legacy `broadcast`: это тестовые/ручные
  точки входа, им нужен observable `Message`.
- Изменений в `crates/sl-game`, `crates/litenet`, протоколе, конфиге и общих документах нет.
  Конфликтов с другими ночными задачами не создаёт, кроме добавления default-метода в `NetHandler`.

## 6. Проверки

| Команда | Результат |
|---|---|
| `cargo fmt --all` | выполнено |
| `cargo fmt --all --check` | чистый вывод |
| `cargo clippy --workspace --all-targets` | `Finished`, без warning |
| `cargo test -p sl-net -p mirror-proto` | 7+7+1+11+2+5+1 doctest — все passed |
| `cargo test --workspace` | все тесты passed, `FAILED`/panic не найдено |
| `cargo build --release -p slrusted` | `Finished release [optimized]` |

Все команды выполнялись через `& D:\SLRusted-night\run-locked.ps1 ...`.

## 7. Затронутые файлы

- `crates/mirror-proto/src/messages.rs` — borrowed helpers кодирования `EntityState`.
- `crates/sl-net/src/world.rs` — `TickPlan`, `prepare_tick`, `ensure_packed`, packed API, инвалидация, тесты.
- `crates/sl-net/src/server.rs` — `broadcast_inner`, `broadcast_packed`, byte-equality тест.
- `crates/sl-net/src/driver.rs` — default handler-метод и packed `poll_send`.
- `crates/slrusted/src/main.rs` — packed override в `SendFrame`.
- `crates/sl-net/examples/replication_bench.rs` — before/after-режимы бенчмарка.
- `docs/night-optimization/04-replication.md` — этот отчёт.

## 8. Итог

Репликация перестала выделять reference-вектор на каждый объект и кодировать/клонировать одно и то же
состояние для каждого observer. На конфигурации 950 объектов / 40 observers медианное время
подготовки и рассылки состояний в микробенче упало с 48.7 до 2.0 µs/tick (~24x) при побайтовом
совпадении исходящих батчей. Изменение локально закоммичено на `opt/night-04-replication`, без
push и без слияния.
