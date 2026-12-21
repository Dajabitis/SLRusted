using SLForge.SDK.Plugin;
using Weather.Contracts;

namespace SharedContractFixture;

public sealed class Provider : Plugin, IWeatherService
{
    public string Current => "clear";
    public Task<long> SetAsync(string weather) => Task.FromResult(1L);
    public override void OnEnabled() => Context.Services.Register<IWeatherService>(this);
}

public sealed class Consumer : Plugin
{
    public override void OnEnabled()
    {
        if (Context.Services.Get<IWeatherService>().Current != "clear")
            throw new InvalidOperationException("Shared contract did not resolve the declared provider.");
    }
}
