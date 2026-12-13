using System.Numerics;
using System.Text;
using SLForge.SDK.Events;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    // Status 2 means stale/missing/declined by the game. Do not mask context or ABI errors.
    private static bool Accepted(int status)
    {
        if (status == 2) return false;
        Check(status);
        return true;
    }

    private static byte[] EffectName(string name)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        if (name.Contains('\0') || name.Trim() != name)
            throw new ArgumentException("Expected an exact effect name", nameof(name));
        var bytes = new UTF8Encoding(false, true).GetBytes(name);
        if (bytes.Length > 256) throw new ArgumentOutOfRangeException(nameof(name));
        return bytes;
    }

    internal static bool SetRole(EntityHandle h, RoleTypeId role, RoleSpawnFlags flags)
    { EnsureGameplayApi(); return Accepted(gameplayApi.SetRole(Api.Ctx, h, (int)role, RoleSpawnFlagsWire.ToWireByte(flags))); }
    internal static bool AddHealth(EntityHandle h, float amount, float cap)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(amount) || amount < 0) throw new ArgumentOutOfRangeException(nameof(amount));
        if (!float.IsFinite(cap) || cap < 0 || cap > 1) throw new ArgumentOutOfRangeException(nameof(cap));
        return Accepted(gameplayApi.AddHealth(Api.Ctx, h, amount, cap));
    }
    internal static bool Kill(EntityHandle h)
    { EnsureGameplayApi(); return Accepted(gameplayApi.Kill(Api.Ctx, h)); }
    internal static bool GiveItem(EntityHandle h, ItemTypeId item, ushort ammo, out ushort serial)
    {
        EnsureGameplayApi();
        if ((int)item < 0) throw new ArgumentOutOfRangeException(nameof(item));
        uint raw = 0;
        bool ok = Accepted(gameplayApi.GiveItem(Api.Ctx, h, (int)item, ammo, &raw));
        if (ok && raw > ushort.MaxValue) throw new GameApiCallException(3);
        serial = ok ? (ushort)raw : (ushort)0;
        return ok;
    }
    internal static bool SelectItem(EntityHandle h, ushort serial)
    { EnsureGameplayApi(); return Accepted(gameplayApi.SelectItem(Api.Ctx, h, serial)); }
    internal static bool RemoveFirstItem(EntityHandle h, ItemTypeId item)
    {
        EnsureGameplayApi();
        if ((int)item < 0) throw new ArgumentOutOfRangeException(nameof(item));
        return Accepted(gameplayApi.RemoveFirstItem(Api.Ctx, h, (int)item));
    }
    internal static bool Strip(EntityHandle h)
    { EnsureGameplayApi(); return Accepted(gameplayApi.Strip(Api.Ctx, h)); }
    internal static bool TryEffectIntensity(EntityHandle h, string name, out byte intensity)
    {
        EnsureGameplayApi();
        byte[] bytes = EffectName(name);
        int raw = 0;
        bool ok;
        fixed (byte* p = bytes) ok = Accepted(gameplayApi.EffectIntensity(Api.Ctx, h, p, bytes.Length, &raw));
        if (ok && raw is < 0 or > 255) throw new GameApiCallException(3);
        intensity = ok ? (byte)raw : (byte)0;
        return ok;
    }
    internal static bool SetEffect(EntityHandle h, string name, byte intensity, float duration)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(duration) || duration < 0) throw new ArgumentOutOfRangeException(nameof(duration));
        byte[] bytes = EffectName(name);
        fixed (byte* p = bytes) return Accepted(gameplayApi.SetEffect(Api.Ctx, h, p, bytes.Length, intensity, duration));
    }
    internal static bool ClearEffects(EntityHandle h)
    { EnsureGameplayApi(); return Accepted(gameplayApi.ClearEffects(Api.Ctx, h)); }
    internal static bool TryFirearm(EntityHandle h, ushort serial, out FirearmSnapshot state)
    {
        EnsureGameplayApi();
        if (serial == 0) throw new ArgumentOutOfRangeException(nameof(serial));
        FirearmStateNative raw = default;
        bool ok = Accepted(gameplayApi.Firearm(Api.Ctx, h, serial, &raw));
        state = ok ? FirearmSnapshot.From(serial, raw) : default;
        return ok;
    }
    internal static IReadOnlyList<Pickup> ReadPickups()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<PickupStateNative>((p,n,c) => gameplayApi.Pickups(Api.Ctx,p,n,c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new Pickup(PickupSnapshot.From(s))));
    }
    internal static IReadOnlyList<Room> ReadRooms()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<RoomStateNative>((p,n,c) => gameplayApi.Rooms(Api.Ctx,p,n,c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new Room(RoomSnapshot.From(s))));
    }
    internal static bool TryCurrentRoom(EntityHandle h, out Room state)
    {
        EnsureGameplayApi();
        RoomStateNative raw = default;
        bool ok = Accepted(gameplayApi.CurrentRoom(Api.Ctx, h, &raw));
        state = ok ? new Room(RoomSnapshot.From(raw)) : default;
        return ok;
    }
    internal static bool Blackout(RoomSnapshot room, float seconds, out uint lights)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(seconds) || seconds < 0) throw new ArgumentOutOfRangeException(nameof(seconds));
        uint raw = 0;
        bool ok = Accepted(gameplayApi.RoomBlackout(Api.Ctx, room.WorldId, room.Index, seconds, &raw));
        lights = ok ? raw : 0;
        return ok;
    }
    internal static IReadOnlyList<Door> ReadDoors()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<DoorStateNative>((p,n,c) => gameplayApi.Doors(Api.Ctx,p,n,c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new Door(DoorSnapshot.From(s))));
    }
    internal static bool SetDoorOpen(EntityHandle h, uint component, bool open)
    { EnsureGameplayApi(); return Accepted(gameplayApi.SetDoorOpen(Api.Ctx, h, component, open ? 1 : 0)); }
    internal static RoundSnapshot ReadRound()
    {
        EnsureGameplayApi();
        RoundStateNative raw = default;
        Check(gameplayApi.Round(Api.Ctx, &raw));
        return RoundSnapshot.From(raw);
    }
    internal static bool SetRoundLocked(bool locked)
    { EnsureGameplayApi(); return Accepted(gameplayApi.RoundLock(Api.Ctx, locked ? 1 : 0)); }
    internal static bool ForceStart()
    { EnsureGameplayApi(); return Accepted(gameplayApi.ForceStart(Api.Ctx)); }
    internal static IReadOnlyList<WaveSnapshot> ReadWaves()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<WaveStateNative>((p,n,c) => gameplayApi.Waves(Api.Ctx,p,n,c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, WaveSnapshot.From));
    }
    internal static bool ForceWave(WaveType wave)
    { EnsureGameplayApi(); return Accepted(gameplayApi.ForceWave(Api.Ctx, (int)wave)); }
    internal static IReadOnlyList<AdminToy> ReadToys()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<ToyStateNative>((p,n,c) => gameplayApi.Toys(Api.Ctx,p,n,c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new AdminToy(AdminToySnapshot.From(s))));
    }
    internal static bool TryCombatStats(EntityHandle h, out CombatStatsSnapshot state)
    {
        EnsureGameplayApi();
        CombatStatsNative raw = default;
        bool ok = Accepted(gameplayApi.CombatStats(Api.Ctx, h, &raw));
        state = ok ? new(raw.Health, raw.MaxHealth, raw.HumeShield, raw.ArtificialHealth) : default;
        return ok;
    }
    internal static byte[] BroadcastText(string text)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(text);
        if (text.Contains('\0')) throw new ArgumentException("Broadcast text must not contain NUL", nameof(text));
        var bytes = new UTF8Encoding(false, true).GetBytes(text);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(text));
        return bytes;
    }

    internal static ushort BroadcastDuration(float seconds)
    {
        if (!float.IsFinite(seconds) || seconds < 0 || seconds > 3600)
            throw new ArgumentOutOfRangeException(nameof(seconds));
        return (ushort)Math.Ceiling(seconds);
    }

    internal static bool Broadcast(string text, float seconds, BroadcastFlags flags)
    {
        EnsureGameplayApi();
        ushort duration = BroadcastDuration(seconds);
        byte[] bytes = BroadcastText(text);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.Broadcast(Api.Ctx, p, bytes.Length, duration, (uint)flags));
    }

    internal static bool TargetBroadcast(EntityHandle h, string text, float seconds, BroadcastFlags flags)
    {
        EnsureGameplayApi();
        ushort duration = BroadcastDuration(seconds);
        byte[] bytes = BroadcastText(text);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.TargetBroadcast(Api.Ctx, h, p, bytes.Length, duration, (uint)flags));
    }

    internal static bool Damage(EntityHandle victim, EntityHandle attacker, float amount, int translation, out bool died)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(amount) || amount < 0 || amount > BeforeDamageEvent.MaxDamage)
            throw new ArgumentOutOfRangeException(nameof(amount));
        if (translation is < 0 or > 255) throw new ArgumentOutOfRangeException(nameof(translation));
        int raw = 0;
        bool ok = Accepted(gameplayApi.Damage(Api.Ctx, victim, attacker, amount, translation, &raw));
        died = ok && raw != 0;
        return ok;
    }

    internal static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, uint mask, out RaycastHitNative hit)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(origin.X) || !float.IsFinite(origin.Y) || !float.IsFinite(origin.Z) ||
            !float.IsFinite(direction.X) || !float.IsFinite(direction.Y) || !float.IsFinite(direction.Z) ||
            !float.IsFinite(maxDistance) || maxDistance < 0 || maxDistance > 4096)
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        if (direction.LengthSquared() == 0)
            throw new ArgumentOutOfRangeException(nameof(direction));
        var result = default(RaycastHitNative);
        bool ok = Accepted(gameplayApi.Raycast(Api.Ctx, origin.X, origin.Y, origin.Z, direction.X, direction.Y, direction.Z, maxDistance, mask, &result));
        hit = result;
        return ok && hit.Hit != 0;
    }

    internal static IReadOnlyList<HitboxStateNative> ReadHitboxes(EntityHandle h)
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<HitboxStateNative>((p, n, c) => gameplayApi.Hitboxes(Api.Ctx, h, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(raw);
    }

    internal static bool TryCenterOfMass(EntityHandle h, out CenterOfMassNative result)
    {
        EnsureGameplayApi();
        result = default;
        var raw = default(CenterOfMassNative);
        bool ok = Accepted(gameplayApi.CenterOfMass(Api.Ctx, h, &raw));
        result = raw;
        return ok;
    }

    internal static bool RaycastPlayers(Vector3 origin, Vector3 direction, float maxDistance, EntityHandle exclude, out PlayerHitNative hit)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(origin.X) || !float.IsFinite(origin.Y) || !float.IsFinite(origin.Z) ||
            !float.IsFinite(direction.X) || !float.IsFinite(direction.Y) || !float.IsFinite(direction.Z) ||
            !float.IsFinite(maxDistance) || maxDistance < 0 || maxDistance > 4096)
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        if (direction.LengthSquared() == 0)
            throw new ArgumentOutOfRangeException(nameof(direction));
        var result = default(PlayerHitNative);
        bool ok = Accepted(gameplayApi.RaycastPlayers(Api.Ctx, origin.X, origin.Y, origin.Z, direction.X, direction.Y, direction.Z, maxDistance, exclude, &result));
        hit = result;
        return ok && hit.Hit != 0;
    }

    internal static bool TryWarhead(out WarheadSnapshot state)
    {
        EnsureGameplayApi();
        WarheadStateNative raw = default;
        bool ok = Accepted(gameplayApi.Warhead(Api.Ctx, &raw));
        state = ok ? WarheadSnapshot.From(raw) : default;
        return ok;
    }
}
