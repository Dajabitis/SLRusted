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
        Events.Firearm.FirearmAdsChanged(Observe, priority: 7);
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

    private void Write(string stage, FirearmAdsChangedEvent? value = null)
    {
        // Do not register a collectible plugin type in the shared serializer's metadata cache.
        using var buffer = new System.IO.MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("witness", witness);
            json.WriteString("stage", stage);
            json.WriteString("id", Id);
            json.WriteNumber("count", count);
            if (value is not null)
            {
                json.WriteBoolean("aimed", value.Aimed);
                json.WriteNumber("serial", value.Serial);
                json.WriteNumber("connection", value.Player.ConnectionId);
                json.WriteNumber("incarnation", value.Player.Incarnation);
            }
            json.WriteEndObject();
        }
        Console.WriteLine("SLFORGE_ADS_OWNER:" + System.Text.Encoding.UTF8.GetString(buffer.GetBuffer(), 0, (int)buffer.Length));
    }
}
