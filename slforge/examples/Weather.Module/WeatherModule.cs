using SLForge.Counter;
using SLForge.SDK;
using SLForge.SDK.Plugin;
using Weather.Contracts;

namespace Weather.Module;

public sealed class WeatherModule : SLForgeModule
{
    public override void OnRegister(IModuleContext context)
    {
        context.Services.Register<IWeatherService>(new WeatherService(context.Services.Get<CounterService>()));
    }

    public override void OnUnregister() => ExampleLog.Write("module-disabled");
}

sealed class WeatherService(CounterService counter) : IWeatherService, ISlForgeAbiService
{
    public string Current { get; private set; } = "clear";
    public string ServiceId => "example.weather.abi";
    public uint Version => 1;
    public byte[] Call(string method, ReadOnlySpan<byte> args) => method == "echo"
        ? args.ToArray()
        : throw new KeyNotFoundException("Unknown weather ABI method");
    public async Task<long> SetAsync(string weather)
    {
        var result = await counter.IncrementAsync(1);
        Current = weather;
        return result.Value;
    }
}

static class ExampleLog
{
    public static void Write(string text)
    {
        var path = Environment.GetEnvironmentVariable("SLFORGE_EXAMPLE_LOG");
        if (!string.IsNullOrEmpty(path)) File.AppendAllText(path, text + Environment.NewLine);
    }
}
