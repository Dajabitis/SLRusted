using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>Player actions that can wait for a plugin, and the report of hits.</summary>
[Flags]
public enum DecisionKinds
{
    None = 0,
    Door = 1,
    Locker = 2,
    /// <summary>Unlocking a generator.</summary>
    Generator = 4,
    /// <summary>Unlocking the button that starts the Alpha Warhead.</summary>
    WarheadButton = 8,
    /// <summary>A living player in the escape zone, also one the game would not let escape.</summary>
    Escape = 16,
    Hits = 32,
    /// <summary>
    /// What a player's role change does to the effects they had. They stay on until the answer: allowing
    /// keeps those that <see cref="Features.Effects.Effects.TryEnd"/> has not ended, anything else ends them all.
    /// Only for players with an effect. <see cref="PendingDecision.EscapeRole"/> is the new role.
    /// </summary>
    RoleEffects = 64,
}

[Flags]
public enum PlayerFlags
{
    None = 0,
    /// <summary>Asked servers not to keep data about them.</summary>
    DoNotTrack = 1,
    /// <summary>May open the Remote Admin panel.</summary>
    RemoteAdmin = 2,
    Disarmed = 4,
}

/// <summary>
/// An action of a player that waits for <see cref="Decisions.TryAnswer"/>. Without an answer it goes
/// on by itself after a quarter of a second.
/// </summary>
public readonly record struct PendingDecision(int Id, DecisionKinds Kind, uint PlayerNetId, uint TargetNetId,
    byte ColliderId, ushort RequiredPermissions, bool RequiresAll, bool CanOpen, bool IsLocked, bool IsOpen,
    int Role, int EscapeScenario, int EscapeRole);

/// <summary>A hit the game accepted. Ids of 0 stand for nobody, a weapon or room of -1 for none.</summary>
public readonly record struct HitReport(uint VictimNetId, uint AttackerNetId, int Kind, int Translation, int Subtype,
    int Weapon, int Hitbox, bool Killed, int VictimRole, int VictimRoom, float Damage, float Health, float ArtificialHealth,
    float HumeShield, Vector3 VictimPosition);

/// <summary>
/// Lets a plugin decide about actions while it may use the game, which events do not allow. One
/// plugin at a time: the last call of <see cref="TryListen"/> counts for the whole server.
/// </summary>
public static class Decisions
{
    /// <summary>What waits from now on. <see cref="DecisionKinds.None"/> lets everything go on.</summary>
    public static bool TryListen(DecisionKinds kinds) => SlForgeGame.DecisionsListen((int)kinds);

    /// <summary>The first waiting action after the one with the id <paramref name="after"/>.</summary>
    public static bool TryNext(int after, out PendingDecision pending)
    {
        Span<int> raw = stackalloc int[13];
        bool ok = SlForgeGame.TryDecisionNext(after, raw);
        pending = ok
            ? new(raw[0], (DecisionKinds)raw[1], (uint)raw[2], (uint)raw[3], (byte)raw[4], (ushort)raw[5], raw[6] != 0,
                raw[7] != 0, raw[8] != 0, raw[9] != 0, raw[10], raw[11], raw[12])
            : default;
        return ok;
    }

    /// <param name="id">The action.</param>
    /// <param name="allow">False drops the action.</param>
    /// <param name="grant">The player counts as holding every permission. Locks still stop them.</param>
    /// <param name="escapeScenario">For an escape, the game's <c>EscapeScenarioType</c>; 0 for none.</param>
    /// <param name="escapeRole">For an escape, the new role.</param>
    public static bool TryAnswer(int id, bool allow, bool grant = false, int escapeScenario = 0, int escapeRole = -1) =>
        SlForgeGame.DecisionAnswer(id, allow, grant, escapeScenario, escapeRole);

    /// <summary>Takes the oldest hit that has not been taken yet.</summary>
    public static bool TryTakeHit(out HitReport hit)
    {
        Span<int> raw = stackalloc int[10];
        Span<float> amounts = stackalloc float[7];
        bool ok = SlForgeGame.TryHitNext(raw, amounts);
        hit = ok
            ? new((uint)raw[0], (uint)raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7] != 0, raw[8], raw[9],
                amounts[0], amounts[1], amounts[2], amounts[3], new(amounts[4], amounts[5], amounts[6]))
            : default;
        return ok;
    }

    /// <summary>The door permissions a player's item gives, held or not, and whether it works only once.</summary>
    public static bool TryGetItemAccess(Features.Players.Player player, ushort serial, bool doorIsOpen,
        out ushort permissions, out bool isSingleUse)
    {
        bool ok = SlForgeGame.TryItemAccess(player.Handle, serial, doorIsOpen, out int held, out int single);
        permissions = ok ? (ushort)held : (ushort)0;
        isSingleUse = ok && single != 0;
        return ok;
    }

    /// <summary>Uses up a keycard that works only once.</summary>
    public static bool TrySpendItem(Features.Players.Player player, ushort serial) =>
        SlForgeGame.ItemSpend(player.Handle, serial);

    /// <summary>Known while something is listened to.</summary>
    public static bool TryGetPlayerFlags(Features.Players.Player player, out PlayerFlags known)
    {
        bool ok = SlForgeGame.TryPlayerFlags(player.Handle, out int flags);
        known = (PlayerFlags)flags;
        return ok;
    }

    /// <summary>The map seed and the game's <c>HolidayType</c>. Known while something is listened to.</summary>
    public static bool TryGetMap(out int seed, out int holiday) => SlForgeGame.TryMapInfo(out seed, out holiday);

    /// <summary>The name of a room's prefab, such as <c>LCZ_Toilets</c>.</summary>
    public static bool TryGetRoomPrefab(Room room, out string name) =>
        SlForgeGame.TryRoomPrefab(room.WorldId, room.Index, out name);
}
