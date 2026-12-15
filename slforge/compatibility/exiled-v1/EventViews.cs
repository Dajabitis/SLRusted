using System;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;

namespace SLForge.Compatibility.Exiled.V1;

// Opt-in source adapters. Ref structs keep the callback views synchronous.
// The SDK still performs owner-phase checks and live handle validation.
public readonly ref struct JoinedEventArgs(PlayerJoinedEvent source)
{
    public JoinedPlayer Player => new(source.Player);
}

public readonly ref struct JoinedPlayer(Player source)
{
    public bool IsAlive => source.IsAlive;

    public void Broadcast(ushort duration, string message) => source.Broadcast(message, duration);

    // This port only promises the medkit side effect. In particular it cannot
    // manufacture an Exiled.API.Features.Items.Item or silently grant ammo.
    public void AddItem(ItemTypeId type)
    {
        if (type != ItemTypeId.Medkit)
            throw new NotSupportedException("This sample only maps the medkit grant.");
        source.Inventory.Add(type);
    }
}

public readonly ref struct HurtingEventArgs(BeforeDamageEvent source)
{
    // Do not expose a live Player or DamageHandlerBase during a staged decision.
    public DamagePlayerSnapshot Player => source.Player;
    public bool IsInstantKill => source.IsInstantKill;
    public bool IsAllowed { get => source.IsAllowed; set => source.IsAllowed = value; }
    public float Amount { get => (float)source.Damage; set => source.Damage = value; }
}
