using System;
using System.Reflection;
using System.Text.Json;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class AdsOwnerWitness : Plugin
{
    private static readonly Func<object?> ReadTag = typeof(SlForgeNative)
        .GetProperty("SubscriptionTag", BindingFlags.Static | BindingFlags.NonPublic)!
        .GetGetMethod(true)!.CreateDelegate<Func<object?>>();
    private readonly string witness = Guid.NewGuid().ToString("N");
    private readonly object? constructionOwner;
    private readonly int thread = Environment.CurrentManagedThreadId;
    private int count;

    public AdsOwnerWitness()
    {
        constructionOwner = ReadTag();
        Write("ctor");
    }

    public override void OnEnabled()
    {
        CheckOwner();
        Events.FirearmAdsChanged(Observe, priority: 7);
        Write("enable");
    }

    public override void OnDisabled()
    {
        CheckOwner();
        Write("disable");
    }

    private void Observe(FirearmAdsChangedEvent value)
    {
        CheckOwner();
        count++;
        Write("event", value);
    }

    private void CheckOwner()
    {
        if (constructionOwner is null || !ReferenceEquals(constructionOwner, ReadTag()) ||
            Environment.CurrentManagedThreadId != thread)
            throw new InvalidOperationException("The witness lost its original generation or owner thread.");
    }

    private void Write(string stage, FirearmAdsChangedEvent? value = null) =>
        Console.WriteLine("SLFORGE_ADS_OWNER:" + JsonSerializer.Serialize(new
        {
            witness, stage, id = Id, count, aimed = value?.Aimed, serial = value?.Serial,
            connection = value?.Player.ConnectionId, incarnation = value?.Player.Incarnation
        }));
}
