using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    private static byte[] EffectName(string name)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        if (name.Contains('\0') || name.Trim() != name)
        {
            throw new ArgumentException("Expected an exact effect name", nameof(name));
        }
        return GameText.Encode(name, 256, nameof(name));
    }

    internal static bool SetRole(EntityHandle h, RoleTypeId role, RoleSpawnFlags flags)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.SetRole(Api.Ctx, h, (int)role, RoleSpawnFlagsWire.ToWireByte(flags)));
    }

    internal static bool AddHealth(EntityHandle h, float amount, float cap)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(amount) || amount < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(amount));
        }
        if (!float.IsFinite(cap) || cap < 0 || cap > 1)
        {
            throw new ArgumentOutOfRangeException(nameof(cap));
        }
        return Accepted(gameplayApi.AddHealth(Api.Ctx, h, amount, cap));
    }

    internal static bool Kill(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.Kill(Api.Ctx, h));
    }

    internal static bool GiveItem(EntityHandle h, ItemTypeId item, ushort ammo, out ushort serial)
    {
        EnsureGameplayApi();
        if ((int)item < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(item));
        }
        uint raw = 0;
        bool ok = Accepted(gameplayApi.GiveItem(Api.Ctx, h, (int)item, ammo, &raw));
        if (ok && raw > ushort.MaxValue)
        {
            throw InvalidResult();
        }
        serial = ok ? (ushort)raw : (ushort)0;
        return ok;
    }

    internal static bool SelectItem(EntityHandle h, ushort serial)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.SelectItem(Api.Ctx, h, serial));
    }

    internal static bool RemoveFirstItem(EntityHandle h, ItemTypeId item)
    {
        EnsureGameplayApi();
        if ((int)item < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(item));
        }
        return Accepted(gameplayApi.RemoveFirstItem(Api.Ctx, h, (int)item));
    }

    internal static bool Strip(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.Strip(Api.Ctx, h));
    }

    internal static bool TryEffectIntensity(EntityHandle h, string name, out byte intensity)
    {
        EnsureGameplayApi();
        byte[] bytes = EffectName(name);
        int raw = 0;
        bool ok;
        fixed (byte* p = bytes)
            ok = Accepted(gameplayApi.EffectIntensity(Api.Ctx, h, p, bytes.Length, &raw));
        if (ok && raw is < 0 or > 255)
        {
            throw InvalidResult();
        }
        intensity = ok ? (byte)raw : (byte)0;
        return ok;
    }

    internal static bool SetEffect(EntityHandle h, string name, byte intensity, float duration)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(duration) || duration < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(duration));
        }
        byte[] bytes = EffectName(name);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.SetEffect(Api.Ctx, h, p, bytes.Length, intensity, duration));
    }

    internal static bool ClearEffects(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ClearEffects(Api.Ctx, h));
    }

    internal static bool TryFirearm(EntityHandle h, ushort serial, out FirearmSnapshot state)
    {
        EnsureGameplayApi();
        if (serial == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(serial));
        }
        FirearmStateNative raw = default;
        bool ok = Accepted(gameplayApi.Firearm(Api.Ctx, h, serial, &raw));
        state = ok ? FirearmSnapshot.From(serial, raw) : default;
        return ok;
    }

    internal static IReadOnlyList<Pickup> ReadPickups()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<PickupStateNative>((p, n, c) => gameplayApi.Pickups(Api.Ctx, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new Pickup(PickupSnapshot.From(s))));
    }

    internal static IReadOnlyList<Room> ReadRooms()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<RoomStateNative>((p, n, c) => gameplayApi.Rooms(Api.Ctx, p, n, c), MaxPlayerEntries);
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
        if (!float.IsFinite(seconds) || seconds < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(seconds));
        }
        uint raw = 0;
        bool ok = Accepted(gameplayApi.RoomBlackout(Api.Ctx, room.WorldId, room.Index, seconds, &raw));
        lights = ok ? raw : 0;
        return ok;
    }

    internal static IReadOnlyList<Door> ReadDoors()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<DoorStateNative>((p, n, c) => gameplayApi.Doors(Api.Ctx, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, s => new Door(DoorSnapshot.From(s))));
    }

    internal static bool SetDoorOpen(EntityHandle h, uint component, bool open)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.SetDoorOpen(Api.Ctx, h, component, open ? 1 : 0));
    }

    internal static RoundSnapshot ReadRound()
    {
        EnsureGameplayApi();
        RoundStateNative raw = default;
        Check(gameplayApi.Round(Api.Ctx, &raw));
        return RoundSnapshot.From(raw);
    }

    internal static bool SetRoundLocked(bool locked)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.RoundLock(Api.Ctx, locked ? 1 : 0));
    }

    internal static bool ForceStart()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ForceStart(Api.Ctx));
    }

    internal static IReadOnlyList<WaveSnapshot> ReadWaves()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<WaveStateNative>((p, n, c) => gameplayApi.Waves(Api.Ctx, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, WaveSnapshot.From));
    }

    internal static bool ForceWave(WaveType wave)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ForceWave(Api.Ctx, (int)wave));
    }

    internal static IReadOnlyList<AdminToy> ReadToys()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<ToyStateNative>((p, n, c) => gameplayApi.Toys(Api.Ctx, p, n, c), MaxPlayerEntries);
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
        if (text.Contains('\0'))
        {
            throw new ArgumentException("Broadcast text must not contain NUL", nameof(text));
        }
        return GameText.Encode(text, 16384, nameof(text));
    }

    internal static ushort BroadcastDuration(float seconds)
    {
        if (!float.IsFinite(seconds) || seconds < 0 || seconds > 3600)
        {
            throw new ArgumentOutOfRangeException(nameof(seconds));
        }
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
        {
            throw new ArgumentOutOfRangeException(nameof(amount));
        }
        if (translation is < 0 or > 255)
        {
            throw new ArgumentOutOfRangeException(nameof(translation));
        }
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
        {
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        }
        if (direction.LengthSquared() == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(direction));
        }
        var result = default(RaycastHitNative);
        bool ok = Accepted(gameplayApi.Raycast(Api.Ctx, origin.X, origin.Y, origin.Z,
            direction.X, direction.Y, direction.Z, maxDistance, mask, &result));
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
        {
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        }
        if (direction.LengthSquared() == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(direction));
        }
        var result = default(PlayerHitNative);
        bool ok = Accepted(gameplayApi.RaycastPlayers(Api.Ctx, origin.X, origin.Y, origin.Z,
            direction.X, direction.Y, direction.Z, maxDistance, exclude, &result));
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

    internal static bool WarheadStart()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.WarheadStart(Api.Ctx));
    }

    internal static bool WarheadCancel()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.WarheadCancel(Api.Ctx));
    }

    internal static bool WarheadForceTime(float seconds)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(seconds) || seconds < 0 || seconds > 3600)
        {
            throw new ArgumentOutOfRangeException(nameof(seconds));
        }
        return Accepted(gameplayApi.WarheadForceTime(Api.Ctx, seconds));
    }

    internal static bool WarheadSetLocked(bool locked)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.WarheadSetLocked(Api.Ctx, locked ? 1 : 0));
    }

    internal static bool WarheadSetEnabled(bool enabled)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.WarheadSetEnabled(Api.Ctx, enabled ? 1 : 0));
    }

    internal static bool ElevatorSend(int group, uint level)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(typeof(ElevatorGroup), group))
        {
            throw new ArgumentOutOfRangeException(nameof(group));
        }
        return Accepted(gameplayApi.ElevatorSend(Api.Ctx, group, level));
    }

    internal static bool ElevatorSetLock(int group, bool locked)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(typeof(ElevatorGroup), group))
        {
            throw new ArgumentOutOfRangeException(nameof(group));
        }
        return Accepted(gameplayApi.ElevatorSetLock(Api.Ctx, group, locked ? 1 : 0));
    }

    internal static bool CassieEnqueue(string content, bool background, bool automaticSubtitles, float priority)
    {
        EnsureGameplayApi();
        ArgumentException.ThrowIfNullOrWhiteSpace(content);
        if (content.Contains('\0'))
        {
            throw new ArgumentException("Cassie content must not contain NUL", nameof(content));
        }
        if (!float.IsFinite(priority))
        {
            throw new ArgumentOutOfRangeException(nameof(priority));
        }
        var bytes = GameText.Encode(content, 16384, nameof(content));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CassieEnqueue(Api.Ctx, p, bytes.Length, background ? 1 : 0, automaticSubtitles ? 1 : 0, priority));
    }

    internal static bool CassieClear()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.CassieClear(Api.Ctx));
    }

    internal static bool TryCassiePendingCount(out int count)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.CassiePending(Api.Ctx, &raw));
        count = ok ? raw : 0;
        return ok;
    }

    internal static bool RoundCancelEnding()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.RoundCancelEnding(Api.Ctx));
    }

    internal static bool IntercomSetState(IntercomState state)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.IntercomSetState(Api.Ctx, (int)state));
    }

    internal static bool EngageAllGenerators()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.EngageAllGenerators(Api.Ctx));
    }

    internal static bool PlayerSetScale(EntityHandle h, Vector3 scale)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(scale.X) || !float.IsFinite(scale.Y) || !float.IsFinite(scale.Z)
            || scale.X <= 0 || scale.Y <= 0 || scale.Z <= 0
            || scale.X > 1000 || scale.Y > 1000 || scale.Z > 1000)
            throw new ArgumentOutOfRangeException(nameof(scale));
        return Accepted(gameplayApi.PlayerSetScale(Api.Ctx, h, scale.X, scale.Y, scale.Z));
    }

    internal static bool PlayerSetGravity(EntityHandle h, Vector3 gravity)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(gravity.X) || !float.IsFinite(gravity.Y) || !float.IsFinite(gravity.Z)
            || Math.Abs(gravity.X) > 100000 || Math.Abs(gravity.Y) > 100000 || Math.Abs(gravity.Z) > 100000)
            throw new ArgumentOutOfRangeException(nameof(gravity));
        return Accepted(gameplayApi.PlayerSetGravity(Api.Ctx, h, gravity.X, gravity.Y, gravity.Z));
    }

    internal static bool PlayerSetAdminFlag(EntityHandle h, AdminFlag flag, bool on)
    {
        EnsureGameplayApi();
        if (flag is not (AdminFlag.NoClip or AdminFlag.GodMode or AdminFlag.BypassMode))
        {
            throw new ArgumentOutOfRangeException(nameof(flag), "Exactly one defined admin flag bit is required");
        }
        return Accepted(gameplayApi.PlayerSetAdminFlag(Api.Ctx, h, (uint)flag, on ? 1 : 0));
    }

    internal static bool TryPlayerMuteFlags(EntityHandle h, out VoiceMuteFlags flags)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.PlayerMuteFlags(Api.Ctx, h, &raw));
        flags = ok ? (VoiceMuteFlags)raw : default;
        return ok;
    }

    internal static bool PlayerSetMuteFlags(EntityHandle h, VoiceMuteFlags flags)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerSetMuteFlags(Api.Ctx, h, (int)flags));
    }

    internal static bool PlayerDisarm(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerDisarm(Api.Ctx, h));
    }

    internal static bool PlayerRelease(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerRelease(Api.Ctx, h));
    }

    internal static bool PlayerDropItem(EntityHandle h, uint serial)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.DropItem(Api.Ctx, h, serial));
    }

    internal static bool TryPlayerScale(EntityHandle h, out Vector3 scale)
    {
        EnsureGameplayApi();
        float x = 0, y = 0, z = 0;
        bool ok = Accepted(gameplayApi.PlayerScale(Api.Ctx, h, &x, &y, &z));
        scale = ok ? new Vector3(x, y, z) : default;
        return ok;
    }

    internal static bool TryPlayerGravity(EntityHandle h, out Vector3 gravity)
    {
        EnsureGameplayApi();
        float x = 0, y = 0, z = 0;
        bool ok = Accepted(gameplayApi.PlayerGravity(Api.Ctx, h, &x, &y, &z));
        gravity = ok ? new Vector3(x, y, z) : default;
        return ok;
    }

    internal static bool TryPlayerAdminFlags(EntityHandle h, out AdminFlag flags)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.PlayerAdminFlags(Api.Ctx, h, &raw));
        flags = ok ? (AdminFlag)raw : default;
        return ok;
    }

    internal static bool TryIntercomState(out IntercomState state)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.IntercomState(Api.Ctx, &raw));
        state = ok ? (IntercomState)raw : default;
        return ok;
    }
}
