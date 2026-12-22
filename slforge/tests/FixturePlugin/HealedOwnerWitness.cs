using System;
using System.Buffers.Binary;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class HealedOwnerWitness : Plugin
{
    public override void OnEnabled() => Events.Player.Healed(Observe);

    private void Observe(PlayerHealedEvent value)
    {
        Span<byte> payload = stackalloc byte[28];
        BinaryPrimitives.WriteInt32LittleEndian(payload, value.ConnectionId);
        BinaryPrimitives.WriteUInt32LittleEndian(payload[4..], value.NetId);
        BinaryPrimitives.WriteInt32LittleEndian(payload[8..], value.PlayerId);
        BinaryPrimitives.WriteUInt64LittleEndian(payload[12..], value.PlayerIncarnation);
        BinaryPrimitives.WriteSingleLittleEndian(payload[20..], value.Amount);
        BinaryPrimitives.WriteSingleLittleEndian(payload[24..], value.HealthAfter);
        Console.WriteLine($"SLFORGE_ARCH_TRACE:{Id}:{Convert.ToHexString(payload).ToLowerInvariant()}");
    }
}

public sealed class IdleHealedOwnerWitness : Plugin
{
    public override void OnEnabled() { }
}
