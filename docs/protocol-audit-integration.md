# Integration proposal: protocol audit tooling (agent #12)

Предложение для последующей интеграции в STATUS.md / PLAN.md. Общие файлы намеренно не
редактировались в этой ветке: несколько агентов обновляют их параллельно.

## Что добавлено (ветка feat/protocol-audit)

- `tools/protocol-audit` — статический сканер покрытия протокола: все NetworkMessage,
  Command/ClientRpc/TargetRpc, NetworkBehaviour, SyncVar, SyncObject, кастомные сериализаторы,
  enum-значения (ItemType/RoleTypeId поштучно), StatusEffect, DamageHandler, SCP-сабрутины,
  prefab assetId, scene objects, комнаты. CLI: `scan` / `report` / `compare` / `check`.
- `tools/version-diff` — структурный diff двух локальных выгрузок (schema + world) с
  severity (BREAKING / BEHAVIOR / INFO / NOISE), списком затронутых Rust-модулей и тестов.
- `tools/version-diff/update.py` — воспроизводимый процесс обновления: проверка билда →
  изолированное извлечение → manifest с SHA-256 → diff → compatibility report → тесты.
  `--self-test` работает без игры на синтетических фикстурах.
- Документация: `docs/protocol-coverage.md` (генерируется), `docs/version-upgrade-workflow.md`,
  `docs/protocol-audit-limitations.md`.
- 48 Python-тестов на синтетических фикстурах (коммитятся только выдуманные данные).

## Предлагаемая строка в STATUS.md (раздел инструментов/тестов)

> Покрытие протокола учитывается автоматически: `tools/protocol-audit` строит машинную
> таблицу по извлечённой схеме (14.2.9: 1822 элемента; сообщения 82/103 IMPLEMENTED,
> команды 9/28, ClientRpc 25/60, TargetRpc 15/20, сабрутины SCP-173 6/7). Статусы —
> свидетельства статического
> анализа, не клиентская приёмка; CLIENT_VERIFIED проставляется только владельцем в
> `client_verified.json`. Отчёт: `docs/protocol-coverage.md`, ограничения:
> `docs/protocol-audit-limitations.md`.

## Предлагаемый пункт в PLAN.md (фаза совместимости)

> Обновление версии игры выполняется по `docs/version-upgrade-workflow.md`:
> `update.py` извлекает новый билд в изолированный `data/exports/<label>/`, сравнивает
> с предыдущей выгрузкой и выдаёт список breaking changes с затронутыми модулями.
> Gameplay-код автоматически не меняется; перенос — ручная работа по отчёту.

## Что владельцу стоит сделать после мержа

1. Заполнять `tools/protocol-audit/client_verified.json` по мере клиентских проверок
   (ключ элемента из coverage.json, заметка, дата) — единственный путь к CLIENT_VERIFIED.
2. После каждого обновления игры перегенерировать `docs/protocol-coverage.md` и, если
   счётчики обоснованно изменились, обновить `tools/protocol-audit/baseline.json`
   (только агрегаты, без игровых данных).
3. Спорные NOT_IMPLEMENTED перепроверять grep'ом: текстовый матчер может не видеть
   косвенную диспетчеризацию (ложные «missing», см. limitations).

## Известные ограничения (кратко)

- Направление сообщений не в схеме; «принимается, но не обрабатывается» отделено от
  «server-sent» эвристически.
- DamageHandler-классы схема не перечисляет: список из damage.rs/RPC-сигнатур, может быть
  неполным.
- Diff сравнивает извлечённые данные, не тела методов: чисто логические изменения геймплея
  видны только через декомпиляцию.