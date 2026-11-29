# Round 2 / агент 03 — общий вычислительный пул

## Статус

Создан изолированный, опциональный крейт `sl-worker-pool`. Он не подключён к серверу, игровому
циклу, физике или другим рабочим путям: это готовый backend, который другие агенты могут
подключить явно. Игровой клиент не запускался, данные из `data/` не использовались и не
изменялись, экстракторы не правились.

Финальный коммит реализации: `45793e6c7656d13352b802446cbb9bb22b8bb327`.
Настоящий отчёт и статусные файлы закоммичены следующим отдельным коммитом; фактический `HEAD`
ветки можно получить командой `git rev-parse HEAD`. Push, merge и rebase не выполнялись.

## Что реализовано

- Постоянный пул из фиксированного числа долгоживущих потоков. Потоки создаются один раз в
  `Runtime::new`; `set_active_workers` только приостанавливает и возобновляет уже существующие
  потоки, не создавая и не убивая их.
- Надёжная работа с очередями: каждая задача учитывается от приёма до завершения. Задачи,
  отправленные владельцем, попадают в ограниченные injection-очереди по `(GroupId, Lane)`;
  вложенные задачи попадают в FIFO-деки конкретных рабочих. Другие рабочие реально крадут
  задачи из чужих дек (`crossbeam-deque`); счётчик краж подтверждается тестом.
- Ограничение перегрузки: `queue_capacity` — суммарная ёмкость всех очередей, а политика
  `SubmitPolicy` определяет, что делать при переполнении: `Reject`, `Block` или `RunInline`.
  Ни одна политика не теряет уже принятую задачу.
- Бюджеты групп: `GroupBudget { shares, max_in_flight }` задают взвешенную справедливость и
  предел одновременно выполняемых задач группы. Бюджет можно менять на ходу, включая паузу
  через `GroupBudget::PAUSED`; запущенные задачи не отменяются.
- Вложенные задачи: `JoinHandle::wait`, вызванный внутри рабочего, продолжает выполнять другие
  доступные задачи вместо блокировки, поэтому вложенный join не парализует заполненный пул.
  Глубина вложенности ограничена `max_nesting`.
- Скоупы с заимствованными данными: `RuntimeHandle::scope` принимает замыкания со временем
  жизни `'scope`, дожидается всех принятых задач и делает это даже при панике вызывающего
  кода. Паника задачи превращается в `ScopeError::TaskPanic`, паника вызывающего кода
  перевыбрасывается после дренажа.
- Последовательный fallback: `Runtime::sequential()` создаёт ноль потоков и выполняет задачи
  inline в порядке отправки. Он используется тестами эквивалентности и подходит для
  детерминистических сценариев.
- Корректная обработка ошибок: конфигурация проверяется до создания потоков; при неудачном
  запуске одного из потоков уже созданные потоки останавливаются; паника задачи не убивает
  рабочий и возвращается через `JoinHandle::wait`; текст паники извлекается из payload'а
  корректно (исправлена ошибка `"unknown panic payload"`).
- Телеметрия: суммарные счётчики отправки, выполнения, ошибок, отклонений, перегрузок, краж,
  а также суммарное время ожидания в очереди, выполнения и простоя рабочих. Снимок доступен
  через `stats()`.
- Определение ёмкости CPU: `min(available_parallelism, affinity, cgroup quota, cpuset)` минус
  `reserve_threads`, с ограничением `[1, 64]`. Потоки не привязываются к ядрам.
- Опциональный `rayon-bridge`: рабочие циклы Rayon отправляются как долгоживущие задачи в тот же
  пул, не создавая второй пул потоков. Это точка интеграции для Rapier, а не производственное
  подключение.

## Изменённые файлы

| Файл | Изменение |
|---|---|
| `crates/sl-worker-pool/Cargo.toml` | Новый крейт, `crossbeam-deque`, `thiserror`, опциональный `rayon` и feature `rayon-bridge`. |
| `crates/sl-worker-pool/src/config.rs` | Конфигурация, валидация, определение CPU/affinity/cgroup, юнит-тесты. |
| `crates/sl-worker-pool/src/metadata.rs` | `GroupId`, `Lane`, `ResourceId`, `TaskId`, `TaskSpec`, `GroupBudget`. |
| `crates/sl-worker-pool/src/telemetry.rs` | Lock-free счётчики и `RuntimeStats`. |
| `crates/sl-worker-pool/src/runtime.rs` | `Runtime`, `RuntimeHandle`, `JoinHandle`, `Scope`, планировщик, кражи, бюджеты, shutdown. |
| `crates/sl-worker-pool/src/bridge.rs` | `RayonBridge` и `BridgeError` под feature `rayon-bridge`. |
| `crates/sl-worker-pool/src/lib.rs` | Публичные реэкспорты и пример в документации. |
| `crates/sl-worker-pool/tests/pool.rs` | 15 регрессионных тестов + 1 тест под `rayon-bridge`. |
| `Cargo.lock` | Новая запись `sl-worker-pool` с зависимостями. |
| `.gitignore` | Игнорируется выделенная директория сборки `target-agent03/`. |
| `README.md`, `PLAN.md` | Краткая статусная заметка об опциональном крейте. |

Корневой `Cargo.toml` не менялся: workspace уже использует `members = ["crates/*"]`, поэтому
крейт подхватывается автоматически.

## Инварианты и безопасность

1. **Один авторитетный мир.** Пул не хранит и не изменяет `Session`, `World` или сетевые
   объекты. Вызывающий код обязан отправлять закрытые снимки/чистые данные и применять
   результаты на потоке-владельце. `Mutex<Session>` и параллельный доступ к игровому состоянию
   не вводятся.
2. **Один рантайм.** Все отправки идут через `RuntimeHandle`; `RuntimeHandle::current()` внутри
   задачи возвращает тот же рантайм, поэтому вложенные задачи не создают второй пул.
3. **Фиксированный набор потоков.** Число OS-потоков фиксируется при создании. Изменение
   активности — это только бюджет выполнения и парковка/пробуждение через `Condvar`.
4. **Учёт lifetimes.** `Scope` — `!Send + !Sync`. Замыкание с заимствованиями превращается в
   `'static`-вызов только внутри `scope`, а счётчик `Arc<ScopeState>` гарантирует, что все
   принятые задачи завершатся до возврата из `scope`. Отклонённая отправка тоже уменьшает
   счётчик: `Drop` фишера вызывается при отбрасывании задачи.
5. **Нет голодания.** Если все текущие группы приостановлены или бюджет исчерпан, рабочий
   паркуется с таймаутом и просыпается по `notify_all` при отправке, смене бюджета или shutdown.
   `JoinHandle::wait` внутри рабочего не ждёт впустую: он выполняет доступную работу.
6. **Graceful shutdown.** `shutdown` запрещает новые отправки, будит всех рабочих и дожидается
   дренажа принятых задач. Повторный вызов идемпотентен. `Drop` делает то же самое.
7. **Валидация и ошибки.** Некорректная конфигурация отвергается до создания потока. Паника
   задачи перехватывается, сохраняется в `JoinHandle`, увеличивает `tasks_failed` и не выводит
   рабочий из строя.

## Точные публичные интерфейсы

### Создание и конфигурация

```rust
pub const MAX_WORKERS: usize;
pub const DEFAULT_QUEUE_CAPACITY: usize;
pub const DEFAULT_MAX_NESTING: usize;

pub enum ExecutionMode { Sequential, Parallel }
pub enum SubmitPolicy { Reject, Block, RunInline }

pub struct RuntimeConfig { /* поля pub(crate), только билдеры */ }
impl RuntimeConfig {
    pub fn default() -> Self;
    pub fn sequential() -> Self;
    pub fn with_workers(self, workers: usize) -> Self;
    pub fn with_reserve_threads(self, reserve: usize) -> Self;
    pub fn with_queue_capacity(self, capacity: usize) -> Self;
    pub fn with_max_nesting(self, depth: usize) -> Self;
    pub fn with_submit_policy(self, policy: SubmitPolicy) -> Self;
    pub fn with_park_timeout(self, timeout: Duration) -> Self;
    pub fn with_thread_name(self, name: impl Into<String>) -> Self;
    pub fn resolved_workers(&self) -> usize;
    pub fn validate(&self) -> Result<(), ConfigError>;
}

pub fn recommended_workers(reserve_threads: usize) -> usize;
pub fn affinity_cpu_count() -> Option<usize>;
pub fn cgroup_cpu_limit() -> Option<usize>;
pub fn cgroup_cpuset_count() -> Option<usize>;
```

Значения по умолчанию: `Parallel`, автоопределение числа рабочих, `reserve_threads = 2`,
`queue_capacity = 4096`, `max_nesting = 8`, `SubmitPolicy::Reject`, `park_timeout = 25 мс`,
`thread_name = "slr-worker"`.

### Пул и отправка задач

```rust
impl Runtime {
    pub fn new(config: RuntimeConfig) -> Result<Self, RuntimeError>;
    pub fn sequential() -> Result<Self, RuntimeError>;
    pub fn handle(&self) -> RuntimeHandle;
}
impl Deref for Runtime { type Target = RuntimeHandle; }

impl RuntimeHandle {
    pub fn current() -> Option<Self>;
    pub fn spawn<F, T>(&self, job: F) -> Result<JoinHandle<T>, SubmitError>
        where F: FnOnce() -> T + Send + 'static, T: Send + 'static;
    pub fn spawn_with<F, T>(&self, spec: TaskSpec, job: F) -> Result<JoinHandle<T>, SubmitError>
        where F: FnOnce() -> T + Send + 'static, T: Send + 'static;
    pub fn spawn_with_policy<F, T>(
        &self, spec: TaskSpec, policy: SubmitPolicy, job: F,
    ) -> Result<JoinHandle<T>, SubmitError>
        where F: FnOnce() -> T + Send + 'static, T: Send + 'static;
}

impl<T: Send + 'static> JoinHandle<T> {
    pub fn wait(self) -> Result<T, TaskFailure>;
    pub fn is_done(&self) -> bool;
    pub fn task_id(&self) -> TaskId;
}
```

### Скоупы с заимствованными данными

```rust
impl RuntimeHandle {
    pub fn scope<'scope, F, R>(&'scope self, f: F) -> Result<R, ScopeError>
        where F: FnOnce(&Scope<'scope>) -> R;
}
impl<'scope> Scope<'scope> {
    pub fn spawn<F>(&self, job: F) -> Result<(), SubmitError>
        where F: FnOnce() + Send + 'scope;
    pub fn spawn_with<F>(&self, spec: TaskSpec, job: F) -> Result<(), SubmitError>
        where F: FnOnce() + Send + 'scope;
}
```

### Метаданные, бюджеты и управление

```rust
pub struct GroupId(pub u16);       // MANDATORY, OPTIONAL, PHYSICS, REPLICATION
pub enum Lane { Mandatory, Optional }
pub struct ResourceId(pub u64);
pub struct TaskId(pub u64);
pub struct TaskSpec {
    pub group: GroupId,
    pub lane: Lane,
    pub reads: Vec<ResourceId>,
    pub writes: Vec<ResourceId>,
    pub depends_on: Vec<TaskId>,
}
pub struct GroupBudget { pub shares: u32, pub max_in_flight: usize }
impl GroupBudget {
    pub const PAUSED: Self;
    pub const fn new(shares: u32) -> Self;
    pub const fn with_in_flight(shares: u32, max_in_flight: usize) -> Self;
}
pub const fn default_group_budget(group: GroupId) -> GroupBudget;

impl RuntimeHandle {
    pub fn set_active_workers(&self, active: usize) -> Result<(), SubmitError>;
    pub fn set_group_budget(&self, group: GroupId, budget: GroupBudget) -> Result<(), SubmitError>;
    pub fn group_budget(&self, group: GroupId) -> GroupBudget;
    pub fn stats(&self) -> RuntimeStats;
    pub fn total_workers(&self) -> usize;
    pub fn is_sequential(&self) -> bool;
    pub fn shutdown(&self) -> Result<(), SubmitError>;
}
```

`RuntimeStats` содержит `workers_total`, `workers_active`, `workers_parked`,
`active_worker_budget`, `tasks_submitted`, `tasks_executed`, `tasks_failed`, `tasks_rejected`,
`overloads`, `steals`, `queue_depth`, `queue_wait_ns_total`, `execution_ns_total`,
`worker_idle_ns_total`.

### Ошибки

```rust
pub enum RuntimeError { Config(ConfigError), Thread { index, message } }
pub enum ConfigError { TooManyWorkers { .. }, ZeroQueueCapacity, ZeroNestingLimit, ZeroParkTimeout }
pub enum SubmitError { Shutdown, QueueFull, BudgetExhausted, NestingLimit(usize), SequentialMode }
pub enum TaskFailure { Panic(String), MissingResult }
pub enum ScopeError { Shutdown, TaskPanic(String) }
```

### Rayon-мост (только с `rayon-bridge`)

```rust
impl RayonBridge {
    pub fn attach(runtime: &RuntimeHandle, group: GroupId, workers: usize)
        -> Result<Self, BridgeError>;
    pub fn pool(&self) -> Arc<rayon::ThreadPool>;
    pub fn install<F, R>(&self, job: F) -> R where F: FnOnce() -> R + Send, R: Send;
}
pub enum BridgeError {
    ZeroWorkers, TooManyWorkers { .. }, SequentialRuntime, Submit(SubmitError), Build(String)
}
```

## Что должны сделать интеграторы

1. **Планировщик/адаптивный шедулер.** Добавить опциональную зависимость
   `sl-worker-pool = { path = "../sl-worker-pool" }`. Отправлять задачи через `spawn_with` с
   `TaskSpec`: указать группу, lane, наборы `reads`/`writes` и `depends_on`. Пул **не строит DAG**
   и не выводит порядок из метаданных: владелец графа сам обязан не отправлять конфликтующие
   записи параллельно и сам должен дожидаться зависимостей. Для изменения приоритета во время
   раунда использовать `set_group_budget`, для паузы группы — `GroupBudget::PAUSED`.
2. **Физика/Rapier.** Собрать крейт с feature `rayon-bridge`, подключить (`attach`) мост
   к уже существующему `RuntimeHandle`, передать `bridge.pool()` в
   `PhysicsWorld::physics_pipeline.set_thread_pool(Some(pool))` и **удалить `bridge` до**
   `runtime.shutdown()`. Не отправлять вложенные задачи в тот же насыщенный пул изнутри кода
   Rayon: это приведёт к взаимной блокировке. Перед подключением нужно проверить точный путь
   метода в текущей версии `sl-physics`; в этом раунде подключение не делалось.
3. **Игровой цикл.** Оставить владельцем мира один поток. Пул получает только снимки/значения и
   возвращает результаты; применение изменений к сессии, инвентарю и сетевым объектам делает
   владелец. Не заменять главный цикл пулом и не делать `Mutex<Session>`.
4. **Тесты/детерминизм.** Для сравнения результатов использовать `Runtime::sequential()` — он
   создаёт ноль потоков и даёт порядок отправки. Переключать активность через
   `set_active_workers`, а не через создание новых рантаймов.
5. **Перегрузка.** По умолчанию включён `Reject`: вызывающий обязан обработать
   `SubmitError::QueueFull`. `Block` намеренно блокирует отправителя; `RunInline` выполняет
   задачу на потоке отправителя и требует явного согласия. Не включать эти политики
   глобально без оценки задержек тика.

## Результаты проверок

Команды выполнялись через `tools/run-locked.ps1` с отдельной директорией
`D:\SLRusted-round2\03-worker-pool\target-agent03` и `BuildJobs = 2`.

| Проверка | Результат |
|---|---|
| `cargo fmt --all` | без изменений после форматирования |
| `cargo check -p sl-worker-pool --all-targets --offline` | успешно |
| `cargo test -p sl-worker-pool --all-targets --offline` | 5 юнит-тестов + 15 интеграционных тестов, 0 провалов |
| `cargo test -p sl-worker-pool --doc --offline` | 1 doctest, 0 провалов |
| `cargo test -p sl-worker-pool --all-targets --all-features --offline` | 5 юнит-тестов + 16 интеграционных тестов (включая Rayon-мост), 0 провалов |
| `cargo clippy -p sl-worker-pool --all-targets --offline -- -D warnings` | без предупреждений |
| `cargo clippy -p sl-worker-pool --all-targets --all-features --offline -- -D warnings` | без предупреждений |
| `cargo clippy --workspace --all-targets --offline` | без предупреждений |

Интеграционные тесты покрывают числа рабочих `1, 2, 4, 6, 8, 12`, вложенные задачи и предел
вложенности, заимствованные данные в scope, дренаж scope после паники вызывающего, панику
задачи, кражи задач между деками, паузу/возобновление рабочих, три политики перегрузки,
паузу и `max_in_flight` бюджета группы, shutdown с дренажем, эквивалентность последовательного
режима и телеметрию. Отдельный тест с feature `rayon-bridge` проверяет, что Rayon-работа
выполняется через задачи общего пула.

## Ограничения и риски

- Пул не знает ничего о зависимостях игрового мира и не проверяет конфликты `reads`/`writes`.
  Порядок и взаимное исключение остаются на владельце графа.
- Нет отмены задач, таймаутов, приоритетной вытесняющей планировки и отдельных бюджетов на
  задачу. Долгая задача задерживает shutdown, пока не завершится.
- Число потоков фиксируется при создании. Автоподбор — консервативная эвристика по affinity и
  cgroup; привязки потоков к ядрам и NUMA-учёта нет. Явное число рабочих может превышать число
  ядер хоста.
- `Block` может неопределённо долго задержать отправителя при устойчивой перегрузке, а `RunInline`
  может неожиданно выполнять код на потоке владельца тика. Обе политики включаются явно.
- Смена `max_in_flight` не останавливает уже запущенные задачи; пауза группы действует на ещё не
  взятые задачи.
- Rayon-мост занимает рабочие пула долгоживущими циклами и несовместим с последовательным
  режимом. Он не подключён к Rapier и не проверен реальной игровой нагрузкой.
- Нет замеров производительности на реальном сервере и приёмки официальным клиентом: данная
  работа ограничена изолированными тестами и статическими проверками.
- `data/`, декомпилированный код, ключи Central Server и артефакты оракула не добавлялись и не
  изменялись.
