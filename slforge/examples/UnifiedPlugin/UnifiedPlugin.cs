using SLForge.Counter;
using SLForge.SDK;
using SLForge.SDK.Plugin;
using Weather.Contracts;

namespace UnifiedPlugin;

public sealed class ExamplePlugin : Plugin
{
    CounterService? counter;
    readonly TaskCompletionSource<long> changed = new(TaskCreationOptions.RunContinuationsAsynchronously);
    public override void OnEnabled()
    {
        counter = Context.Services.Get<CounterService>();
        counter.Changed += OnChanged;
        _ = RunAsync(counter, Context.Services.Get<IWeatherService>());
    }
    void OnChanged(CounterSnapshot value) { if (value.Value == 3) changed.TrySetResult(value.Value); }
    async Task RunAsync(CounterService service, IWeatherService weather)
    {
        try
        {
            byte[] probe = [1, 2, 3];
            if (!SlForgeNative.Invoke("example.weather.abi", 1, "echo", probe).SequenceEqual(probe))
                throw new InvalidOperationException("Managed ABI service dispatch");
            if ((await service.GetAsync()).Value != 0) throw new InvalidOperationException("Initial counter");
            if ((await service.IncrementAsync(2)).Value != 2) throw new InvalidOperationException("Counter increment");
            if (await weather.SetAsync("storm") != 3 || weather.Current != "storm") throw new InvalidOperationException("Managed service");
            var history = await service.GetHistoryAsync();
            if (history.Count != 2 || history[0].Value != 2 || history[1].Value != 3) throw new InvalidOperationException("Counter snapshot collection");
            if (await service.GetParityAsync() != CounterParity.Odd) throw new InvalidOperationException("Counter enum");
            if (await changed.Task.WaitAsync(TimeSpan.FromSeconds(4)) != 3) throw new InvalidOperationException("Counter event");
            try { await service.IncrementAsync(long.MaxValue); throw new InvalidOperationException("Overflow accepted"); }
            catch (ServiceCallException error) when (error.Code == "overflow") { }
            Write("PASS");
        }
        catch (Exception error) { Write("FAIL " + error); }
    }
    public override void OnDisabled()
    {
        if (counter is not null) counter.Changed -= OnChanged;
        Write("plugin-disabled");
    }
    static void Write(string text)
    {
        var path = Environment.GetEnvironmentVariable("SLFORGE_EXAMPLE_LOG");
        if (!string.IsNullOrEmpty(path)) File.AppendAllText(path, text + Environment.NewLine);
    }
}
