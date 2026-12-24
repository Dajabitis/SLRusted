using System.Reflection;
using System.Text.Json;

namespace SLForge.SDK.Plugin;

/// <summary>Scoped, prefixed plugin logger. Writes to the server error log.</summary>
public sealed class PluginLogger
{
    private readonly Func<string> prefix;
    internal PluginLogger(Func<string> prefix) => this.prefix = prefix;

    private void Write(string level, string message)
    {
        ArgumentNullException.ThrowIfNull(message);
        if (message.Length > 4096) message = message[..4096];
        Console.Error.WriteLine($"[SLForge:{prefix()}] {level}: {message}");
    }

    public void Debug(string message) => Write("DEBUG", message);
    public void Info(string message) => Write("INFO", message);
    public void Warn(string message) => Write("WARN", message);
    public void Error(string message) => Write("ERROR", message);
}

/// <summary>A managed plugin instance. The host calls lifecycle methods serially.</summary>
public abstract partial class Plugin
{
    private readonly PluginEventSubscriptions subscriptions;
    private readonly PluginCommandRegistry commands;
    private readonly PluginCustomItemRegistry customItems;
    private readonly PluginCustomEffectRegistry customEffects;

    private readonly Action<Exception> playerError;
    private readonly Action<Exception> damageError;
    private readonly Action<Exception> beforeRoleError;
    private readonly Action<Exception> connectionOpeningError;
    private readonly Action<Exception> beforeCustomEffectAppliedError;

    protected Plugin()
    {
        subscriptions = new(Defer, (name, error) => Log.Error($"{name} handler failed: {error}"));
        commands = new(action => TryPostToOwner(action));
        customItems = new(() => Id);
        customEffects = new(() => Id);
        subscriptions.DamageInterestChanged = () => DamageInterestChanged?.Invoke();
        playerError = error => Log.Error($"Player event handler failed: {error}");
        damageError = error => Log.Error($"BeforeDamage handler failed: {error}");
        beforeRoleError = error => Log.Error($"BeforeRoleChange handler failed: {error}");
        connectionOpeningError = error => Log.Error($"ConnectionOpening handler failed: {error}");
        beforeCustomEffectAppliedError = error => Log.Error($"BeforeCustomEffectApplied handler failed: {error}");
        InitializePublicContent();
    }

    private IModuleContext? context;

    /// <summary>Scoped services, events and commands. Available after the host loads the plugin;
    /// accessing it before activation throws instead of returning null.</summary>
    public IModuleContext Context => context
        ?? throw new InvalidOperationException("Plugin is not activated yet; Context is assigned by the host before OnEnabled");

    internal void Attach(IModuleContext value) => context = value;

    private readonly CancellationTokenSource lifetime = new();

    /// <summary>Cancelled when this generation unloads (before <see cref="OnDisabled"/> runs).
    /// Link it into your own timers/tasks instead of managing a private token source.</summary>
    public CancellationToken LifetimeToken => lifetime.Token;

    internal void CancelLifetime()
    {
        try { lifetime.Cancel(); }
        catch (ObjectDisposedException) { }
        catch (AggregateException ex)
        {
            // A plugin callback must not short-circuit generation cleanup.
            Console.Error.WriteLine($"SLForge {Id}: {ex.InnerExceptions.Count} lifetime callback(s) failed");
        }
    }
    /// <summary>The scoped configuration folder when loaded from a server installation.</summary>
    public string? ConfigurationDirectory { get; internal set; }
    /// <summary>The scoped data folder when loaded from a server installation.</summary>
    public string? DataDirectory { get; internal set; }

    /// <summary>Manifest plugin ID assigned by the host at load; empty before activation.</summary>
    public string Id { get; internal set; } = string.Empty;
    /// <summary>Display name. Defaults to the entry assembly name.</summary>
    public virtual string Name => GetType().Assembly.GetName().Name ?? GetType().Name;
    /// <summary>Short plugin description. Override to provide one.</summary>
    public virtual string Description => string.Empty;
    /// <summary>Plugin author from the entry assembly company attribute, if any.</summary>
    public virtual string Author =>
        GetType().Assembly.GetCustomAttribute<AssemblyCompanyAttribute>()?.Company ?? string.Empty;
    /// <summary>Entry assembly version.</summary>
    public virtual Version Version => GetType().Assembly.GetName().Version ?? new Version(0, 0, 0);

    private PluginLogger? log;

    /// <summary>Scoped logger prefixed with this plugin's ID.</summary>
    public PluginLogger Log => log ??= new(() => string.IsNullOrEmpty(Id) ? GetType().Name : Id);

    /// <summary>Typed subscriptions bound to this instance/generation. See <see cref="IPluginEvents"/>.</summary>
    public IPluginEvents Events => subscriptions;

    /// <summary>Plugin commands bound to this instance/generation. See <see cref="IPluginCommands"/>.</summary>
    public IPluginCommands Commands => commands;

    /// <summary>Custom item types bound to this instance/generation. See <see cref="IPluginCustomItems"/>.</summary>
    public IPluginCustomItems CustomItems => customItems;

    /// <summary>Custom effect types bound to this instance/generation. See <see cref="IPluginCustomEffects"/>.</summary>
    public IPluginCustomEffects CustomEffects => customEffects;

    internal bool TryDispatchCommand(PluginCommandContext context, out string? response) =>
        DispatchCommand(context, null, out response);

    internal bool TryDispatchClaimedCommand(PluginCommandContext context, long claim, out string? response) =>
        DispatchCommand(context, claim, out response);

    private bool DispatchCommand(PluginCommandContext context, long? claim, out string? response)
    {
        try
        {
            return commands.TryDispatch(context, claim, out response);
        }
        catch (Exception error)
        {
            Log.Error($"Command '{context.Name}' handler failed: {error}");
            context.Failed = true;
            response = $"Command '{context.Name}' failed.";
            return true;
        }
    }

    internal bool TryGetCommandPermission(string name, out string? permission) =>
        commands.TryGetPermission(name, out permission);

    internal bool TryGetCommandClaim(string name, CommandSenderKind sender, out long claim, out string? permission) =>
        commands.TryGetClaim(name, sender, out claim, out permission);

    /// <summary>Registers the plugin assembly's <see cref="CommandSystem.CommandHandlerAttribute"/> classes.</summary>
    internal void RegisterCommandHandlers() =>
        commands.RegisterHandlers(CommandSystem.CommandLoader.TypesOf(GetType().Assembly));

    internal string[] CommandNames => commands.PrimaryNames();

    internal PluginCommandDescription[] DescribeRemoteAdminCommands() => commands.DescribeRemoteAdmin();

    internal void ClearCommandRegistrations() => commands.Clear();

    internal int ClearCustomItemRegistrations() => customItems.Clear();

    internal int ClearCustomEffectRegistrations() => customEffects.Clear();

    internal bool HasPlayerSubscribers(int kind) => subscriptions.HasPlayerSubscribers(kind);

    internal void DispatchPlayerTyped(int kind, PlayerEvent value) =>
        subscriptions.DispatchPlayer(kind, value, playerError);

    partial void InitializePublicContent();
    partial void ClearPublicContent();

    internal void ClearEventSubscriptions()
    {
        subscriptions.Clear();
        ClearPublicContent();
    }

    /// <summary>Schedules a one-shot callback for the next safe owner-command phase, after
    /// enable. Not inline. Admission failures throw; callback failures are logged. Work for
    /// an unloaded generation is discarded. Register custom types here before granting them.</summary>
    protected void OnServerReady(Action action) => Defer(action);

    internal void Defer(Action action) => OwnerWork.Post(action);

    /// <summary>Reads settings.json, writing the supplied defaults only on first use.</summary>
    protected T LoadOrCreateConfig<T>(T defaults) where T : class
    {
        var directory = ConfigurationDirectory
            ?? throw new InvalidOperationException("This host did not provide a configuration directory");
        var file = Path.Combine(directory, "settings.json");
        if (!File.Exists(file))
            WriteSettingsFile(file, defaults);
        return JsonSerializer.Deserialize<T>(File.ReadAllText(file))
            ?? throw new InvalidDataException($"Invalid plugin settings: {file}");
    }

    /// <summary>Writes the given value as settings.json in the configuration folder.</summary>
    protected void SaveConfigFile<T>(T value) where T : class
    {
        var directory = ConfigurationDirectory
            ?? throw new InvalidOperationException("This host did not provide a configuration directory");
        WriteSettingsFile(Path.Combine(directory, "settings.json"), value);
    }

    static void WriteSettingsFile(string file, object value)
    {
        var directory = Path.GetDirectoryName(file)!;
        Directory.CreateDirectory(directory);
        var temporary = Path.Combine(directory, $".settings-{Guid.NewGuid():N}.tmp");
        try
        {
            using (var stream = new FileStream(temporary, FileMode.CreateNew))
                JsonSerializer.Serialize(stream, value, new JsonSerializerOptions { WriteIndented = true });
            File.Move(temporary, file, overwrite: true);
        }
        finally { File.Delete(temporary); }
    }

    internal OwnerQueue OwnerWork { get; } = new();

    /// <summary>Queue a synchronous callback for the next available owner-command phase.
    /// Do not block the server thread waiting for this task.
    /// Background workers may call this; all live SDK operations belong inside action.
    /// A stopped generation rejects further work. Queue capacity is bounded;
    /// exceptions are logged by the host and fault the returned task.</summary>
    protected Task RunOnServerAsync(Action action, CancellationToken cancellation = default)
        => OwnerWork.Enqueue(action, cancellation);

    /// <summary>
    /// Starts asynchronous work whose first segment runs on the owner thread.
    /// Continuations after incomplete awaits run on the thread pool — post back
    /// through this method (or <see cref="TryPostToOwner"/>) before touching live
    /// game state again. Prefer <c>ConfigureAwait(false)</c> inside such work.
    /// Never block on the returned task from the owner thread: it needs a later drain.
    /// </summary>
    protected Task RunOnServerAsync(Func<Task> work, CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(work);
        if (MedkitStartPolicyPhase.IsActive) return Task.FromException(MedkitStartPolicyPhase.OwnerWorkRejected());
        var completion = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        // Unload cancels the returned task even if the work itself never finishes.
        var lifetimeRegistration = LifetimeToken.Register(() => completion.TrySetCanceled(LifetimeToken));
        _ = completion.Task.ContinueWith(_ => lifetimeRegistration.Dispose(), CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        var queued = OwnerWork.Enqueue(() =>
        {
            Task task;
            try { task = work() ?? Task.CompletedTask; }
            catch (Exception error) { completion.TrySetException(error); return; }
            _ = task.ContinueWith(t =>
            {
                if (t.IsCanceled) completion.TrySetCanceled();
                else if (t.IsFaulted) completion.TrySetException(t.Exception!.InnerExceptions);
                else completion.TrySetResult();
            }, CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        }, cancellation);
        _ = queued.ContinueWith(t =>
        {
            if (t.IsCanceled) completion.TrySetCanceled();
            else if (t.IsFaulted) completion.TrySetException(t.Exception!.InnerExceptions);
        }, CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        return completion.Task;
    }

    /// <summary>Fire-and-forget owner callback: false when the generation stopped or
    /// the queue is full (logged). Exceptions inside the action are logged by the host.</summary>
    protected bool TryPostToOwner(Action action, CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(action);
        var task = OwnerWork.Enqueue(action, cancellation);
        if (task.IsFaulted)
        {
            Log.Warn($"Owner queue rejected work: {task.Exception?.GetBaseException().Message}");
            return false;
        }
        return !task.IsCanceled;
    }

    /// <summary>
    /// Runs <paramref name="action"/> on the owner thread after <paramref name="period"/>,
    /// then waits a full period again after each callback completes. Positive
    /// periods shorter than one millisecond use one millisecond. Slow owner
    /// drains do not accumulate callbacks from one timer. Dispose the returned
    /// token to skip pending callbacks. Unload also cancels it. A callback that
    /// has already begun may finish.
    /// </summary>
    protected IDisposable RunEvery(TimeSpan period, Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (period <= TimeSpan.Zero) throw new ArgumentOutOfRangeException(nameof(period));
        return new OwnerSchedule(OwnerWork, LifetimeToken, Log, period, action, repeat: true);
    }

    /// <summary>
    /// Runs <paramref name="action"/> once after <paramref name="delay"/> on the
    /// owner thread. Disposing the token or unloading the plugin cancels it even
    /// if queued but not yet running. A callback that has begun may finish.
    /// </summary>
    protected IDisposable RunOnce(TimeSpan delay, Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (delay < TimeSpan.Zero) throw new ArgumentOutOfRangeException(nameof(delay));
        return new OwnerSchedule(OwnerWork, LifetimeToken, Log, delay, action, repeat: false);
    }

    /// <summary>Registers this generation's handlers and starts the plugin's work.</summary>
    public abstract void OnEnabled();

    /// <summary>Releases resources owned by the plugin. The host cancels the lifetime before this hook
    /// and clears SDK subscriptions during retirement even when this hook is not overridden.</summary>
    public virtual void OnDisabled()
    {
    }

    public override string ToString() => $"{Name} '{Id}' v{Version}";
}

/// <summary>
/// Plugin with a typed JSON configuration. The host loads <see cref="Config"/> from
/// settings.json (creating defaults on first use) before <see cref="OnPluginEnabled"/>
/// runs; a missing configuration directory silently falls back to defaults, while an
/// unreadable file or read/write/deserialization failure falls back to defaults with a
/// logged error.
/// </summary>
public abstract class Plugin<TConfig> : Plugin where TConfig : class, new()
{
    /// <summary>Loaded configuration. Replaced only at activation.</summary>
    public TConfig Config { get; private set; } = new();

    public sealed override void OnEnabled()
    {
        Config = LoadConfig();
        OnPluginEnabled();
    }

    /// <summary>Runs after <see cref="Config"/> is loaded.</summary>
    protected abstract void OnPluginEnabled();

    protected virtual TConfig LoadConfig()
    {
        if (ConfigurationDirectory is null) return new TConfig();
        try { return LoadOrCreateConfig(new TConfig()); }
        catch (Exception error)
        {
            Log.Error($"Failed to load configuration, using defaults: {error.Message}");
            return new TConfig();
        }
    }

    /// <summary>Writes the current <see cref="Config"/> to settings.json.</summary>
    public void SaveConfig() => SaveConfigFile(Config);
}

/// <summary>A C# module registers services that other managed plugins can consume.</summary>
public abstract class SLForgeModule : Plugin
{
    public sealed override void OnEnabled() => OnRegister(Context);
    public sealed override void OnDisabled() => OnUnregister();
    public abstract void OnRegister(IModuleContext context);
    public virtual void OnUnregister() { }
}
