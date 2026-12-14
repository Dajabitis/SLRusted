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

    internal static bool WarheadStart()
    { EnsureGameplayApi(); return Accepted(gameplayApi.WarheadStart(Api.Ctx)); }
    internal static bool WarheadCancel()
    { EnsureGameplayApi(); return Accepted(gameplayApi.WarheadCancel(Api.Ctx)); }
    internal static bool WarheadForceTime(float seconds)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(seconds) || seconds < 0 || seconds > 3600)
            throw new ArgumentOutOfRangeException(nameof(seconds));
        return Accepted(gameplayApi.WarheadForceTime(Api.Ctx, seconds));
    }
    internal static bool WarheadSetLocked(bool locked)
    { EnsureGameplayApi(); return Accepted(gameplayApi.WarheadSetLocked(Api.Ctx, locked ? 1 : 0)); }
    internal static bool WarheadSetEnabled(bool enabled)
    { EnsureGameplayApi(); return Accepted(gameplayApi.WarheadSetEnabled(Api.Ctx, enabled ? 1 : 0)); }
    internal static bool ElevatorSend(int group, uint level)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(typeof(ElevatorGroup), group))
            throw new ArgumentOutOfRangeException(nameof(group));
        return Accepted(gameplayApi.ElevatorSend(Api.Ctx, group, level));
    }
    internal static bool ElevatorSetLock(int group, bool locked)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(typeof(ElevatorGroup), group))
            throw new ArgumentOutOfRangeException(nameof(group));
        return Accepted(gameplayApi.ElevatorSetLock(Api.Ctx, group, locked ? 1 : 0));
    }
    internal static bool CassieEnqueue(string content, bool background, bool automaticSubtitles, float priority)
    {
        EnsureGameplayApi();
        ArgumentException.ThrowIfNullOrWhiteSpace(content);
        if (content.Contains('\0')) throw new ArgumentException("Cassie content must not contain NUL", nameof(content));
        if (!float.IsFinite(priority)) throw new ArgumentOutOfRangeException(nameof(priority));
        var bytes = new UTF8Encoding(false, true).GetBytes(content);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(content));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CassieEnqueue(Api.Ctx, p, bytes.Length, background ? 1 : 0, automaticSubtitles ? 1 : 0, priority));
    }
    internal static bool CassieClear()
    { EnsureGameplayApi(); return Accepted(gameplayApi.CassieClear(Api.Ctx)); }
    internal static bool TryCassiePendingCount(out int count)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.CassiePending(Api.Ctx, &raw));
        count = ok ? raw : 0;
        return ok;
    }
    internal static bool RoundCancelEnding()
    { EnsureGameplayApi(); return Accepted(gameplayApi.RoundCancelEnding(Api.Ctx)); }
    internal static bool IntercomSetState(IntercomState state)
    { EnsureGameplayApi(); return Accepted(gameplayApi.IntercomSetState(Api.Ctx, (int)state)); }
    internal static bool EngageAllGenerators()
    { EnsureGameplayApi(); return Accepted(gameplayApi.EngageAllGenerators(Api.Ctx)); }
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
            throw new ArgumentOutOfRangeException(nameof(flag), "Exactly one defined admin flag bit is required");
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
    { EnsureGameplayApi(); return Accepted(gameplayApi.PlayerSetMuteFlags(Api.Ctx, h, (int)flags)); }
    internal static bool PlayerDisarm(EntityHandle h)
    { EnsureGameplayApi(); return Accepted(gameplayApi.PlayerDisarm(Api.Ctx, h)); }
    internal static bool PlayerRelease(EntityHandle h)
    { EnsureGameplayApi(); return Accepted(gameplayApi.PlayerRelease(Api.Ctx, h)); }
    internal static bool PlayerDropItem(EntityHandle h, uint serial)
    { EnsureGameplayApi(); return Accepted(gameplayApi.DropItem(Api.Ctx, h, serial)); }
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

    internal static byte[] CustomItemIdBytes(string value, string paramName)
    {
        ArgumentException.ThrowIfNullOrEmpty(value);
        if (value.Length > 128 || value.Any(char.IsWhiteSpace) || value.Any(char.IsControl) ||
            value.Contains('/') || value.Contains('\\') || value is "." or "..")
            throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        var bytes = new UTF8Encoding(false, true).GetBytes(value);
        if (bytes.Length > 128) throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        return bytes;
    }

    internal static bool CustomItemRegister(string id, ItemTypeId appearance, string owner, out ulong generation)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(appearance))
            throw new ArgumentOutOfRangeException(nameof(appearance));
        var idBytes = CustomItemIdBytes(id, nameof(id));
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        generation = 0;
        fixed (byte* idPtr = idBytes)
        fixed (byte* ownerPtr = ownerBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomItemRegister(Api.Ctx, idPtr, idBytes.Length, (int)appearance,
                ownerPtr, ownerBytes.Length, &gen);
            if (status == 2) return false;
            Check(status);
            generation = gen;
            return true;
        }
    }

    internal static int CustomItemUnregisterOwner(string owner)
    {
        EnsureGameplayApi();
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        int destroyed = 0;
        fixed (byte* ownerPtr = ownerBytes)
        {
            int status = gameplayApi.CustomItemUnregisterOwner(Api.Ctx, ownerPtr, ownerBytes.Length, &destroyed);
            if (status == 2) return 0;
            Check(status);
            return destroyed;
        }
    }

    internal static bool CustomItemSpawnToPlayer(EntityHandle h, string typeId, out ushort serial, out ulong generation)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        serial = 0;
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        {
            uint rawSerial = 0;
            ulong gen = 0;
            int status = gameplayApi.CustomItemSpawnPlayer(Api.Ctx, h, typePtr, typeBytes.Length, &rawSerial, &gen);
            if (status == 2) return false;
            Check(status);
            if (rawSerial > ushort.MaxValue) throw new GameApiCallException(3);
            serial = (ushort)rawSerial;
            generation = gen;
        }
        return true;
    }

    internal static bool CustomItemSpawnWorld(string typeId, Vector3 position, Quaternion rotation,
        out ushort serial, out ulong generation)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(position.X) || !float.IsFinite(position.Y) || !float.IsFinite(position.Z) ||
            !float.IsFinite(rotation.X) || !float.IsFinite(rotation.Y) || !float.IsFinite(rotation.Z) ||
            !float.IsFinite(rotation.W))
            throw new ArgumentOutOfRangeException(nameof(position), "Custom item pose must be finite");
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        serial = 0;
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        {
            uint rawSerial = 0;
            ulong gen = 0;
            int status = gameplayApi.CustomItemSpawnWorld(Api.Ctx, typePtr, typeBytes.Length,
                position.X, position.Y, position.Z, rotation.X, rotation.Y, rotation.Z, rotation.W,
                &rawSerial, &gen);
            if (status == 2) return false;
            Check(status);
            if (rawSerial > ushort.MaxValue) throw new GameApiCallException(3);
            serial = (ushort)rawSerial;
            generation = gen;
        }
        return true;
    }

    internal static bool CustomItemSetState(ushort serial, ulong generation, string state)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (state.Contains('\0')) throw new ArgumentException("Custom item state must not contain NUL", nameof(state));
        var bytes = new UTF8Encoding(false, true).GetBytes(state);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CustomItemSetState(Api.Ctx, serial, generation, p, bytes.Length));
    }

    internal static bool TryCustomItemGetState(ushort serial, ulong generation, out string state)
    {
        EnsureGameplayApi();
        state = string.Empty;
        int written = 0;
        int status = gameplayApi.CustomItemGetState(Api.Ctx, serial, generation, null, 0, &written);
        if (status == 2) return false;
        Check(status);
        if (written < 0 || written > 16384) throw new GameApiCallException(3);
        var bytes = new byte[written];
        if (bytes.Length == 0)
        {
            state = string.Empty;
            return true;
        }
        int written2 = 0;
        fixed (byte* p = bytes)
            status = gameplayApi.CustomItemGetState(Api.Ctx, serial, generation, p, bytes.Length, &written2);
        if (status == 2) return false;
        Check(status);
        if (written2 < 0 || written2 > bytes.Length) throw new GameApiCallException(3);
        state = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
        return true;
    }

    internal static bool CustomItemDestroy(ushort serial, ulong generation)
    { EnsureGameplayApi(); return Accepted(gameplayApi.CustomItemDestroy(Api.Ctx, serial, generation)); }

    internal static bool TryCustomItemTypeOf(ushort serial, ulong generation, out string typeId)
    {
        EnsureGameplayApi();
        typeId = string.Empty;
        int written = 0;
        int status = gameplayApi.CustomItemTypeOf(Api.Ctx, serial, generation, null, 0, &written);
        if (status == 2) return false;
        Check(status);
        if (written < 0 || written > 128) throw new GameApiCallException(3);
        var bytes = new byte[written];
        if (bytes.Length == 0) return false;
        int written2 = 0;
        fixed (byte* p = bytes)
            status = gameplayApi.CustomItemTypeOf(Api.Ctx, serial, generation, p, bytes.Length, &written2);
        if (status == 2) return false;
        Check(status);
        if (written2 < 0 || written2 > bytes.Length) throw new GameApiCallException(3);
        typeId = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
        return true;
    }

    internal static int CustomItemUnregisterType(string typeId)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        int destroyed = 0;
        fixed (byte* typePtr = typeBytes)
        {
            int status = gameplayApi.CustomItemUnregisterType(Api.Ctx, typePtr, typeBytes.Length, &destroyed);
            if (status == 2) return 0;
            Check(status);
            return destroyed;
        }
    }

    internal static bool CustomEffectRegister(string id, string owner, float tickIntervalSeconds, out ulong generation)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(tickIntervalSeconds) || tickIntervalSeconds < 0.05f || tickIntervalSeconds > 60f)
            throw new ArgumentOutOfRangeException(nameof(tickIntervalSeconds));
        var idBytes = CustomItemIdBytes(id, nameof(id));
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        generation = 0;
        fixed (byte* idPtr = idBytes)
        fixed (byte* ownerPtr = ownerBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomEffectRegister(Api.Ctx, idPtr, idBytes.Length,
                ownerPtr, ownerBytes.Length, tickIntervalSeconds, &gen);
            if (status == 2) return false;
            Check(status);
            generation = gen;
            return true;
        }
    }

    internal static int CustomEffectUnregisterOwner(string owner)
    {
        EnsureGameplayApi();
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        int removed = 0;
        fixed (byte* ownerPtr = ownerBytes)
        {
            int status = gameplayApi.CustomEffectUnregisterOwner(Api.Ctx, ownerPtr, ownerBytes.Length, &removed);
            if (status == 2) return 0;
            Check(status);
            return removed;
        }
    }

    internal static bool CustomEffectUnregisterType(string typeId, ulong generation)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        int removed = 0;
        fixed (byte* typePtr = typeBytes)
            return Accepted(gameplayApi.CustomEffectUnregisterType(Api.Ctx, typePtr,
                typeBytes.Length, generation, &removed));
    }

    internal static ulong[] CustomEffectList(EntityHandle h, ulong incarnation, string typeId)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        return ReadBuffer<ulong>((p, n, c) =>
        {
            fixed (byte* typePtr = typeBytes)
                return gameplayApi.CustomEffectList(Api.Ctx, h, incarnation, typePtr,
                    typeBytes.Length, p, n, c);
        }, MaxPlayerEntries);
    }

    internal static bool CustomEffectApply(EntityHandle h, string typeId, float intensity,
        float durationSeconds, float healPerSecond, string state, out ulong generation)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (!float.IsFinite(intensity) || intensity < 0 || intensity > 10000f)
            throw new ArgumentOutOfRangeException(nameof(intensity));
        if (!float.IsFinite(durationSeconds) || durationSeconds <= 0 || durationSeconds > 3600f)
            throw new ArgumentOutOfRangeException(nameof(durationSeconds));
        if (!float.IsFinite(healPerSecond) || healPerSecond < 0 || healPerSecond > 1000f)
            throw new ArgumentOutOfRangeException(nameof(healPerSecond));
        if (state.Contains('\0'))
            throw new ArgumentException("Custom effect state must not contain NUL", nameof(state));
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        var stateBytes = new UTF8Encoding(false, true).GetBytes(state);
        if (stateBytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        fixed (byte* statePtr = stateBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomEffectApply(Api.Ctx, h, typePtr, typeBytes.Length,
                intensity, durationSeconds, healPerSecond, statePtr, stateBytes.Length, &gen);
            if (status == 2) return false;
            Check(status);
            generation = gen;
            return true;
        }
    }

    internal static bool CustomEffectRemove(EntityHandle h, ulong incarnation, ulong generation)
    { EnsureGameplayApi(); return Accepted(gameplayApi.CustomEffectRemove(Api.Ctx, h, incarnation, generation)); }

    internal static bool TryCustomEffectInfo(EntityHandle h, ulong incarnation, ulong generation,
        out float intensity, out float remainingSeconds, out float healPerSecond, out string state)
    {
        EnsureGameplayApi();
        intensity = 0;
        remainingSeconds = 0;
        healPerSecond = 0;
        state = string.Empty;
        float rawIntensity = 0, rawRemaining = 0, rawHeal = 0;
        int written = 0;
        int status = gameplayApi.CustomEffectInfo(Api.Ctx, h, incarnation, generation,
            &rawIntensity, &rawRemaining, &rawHeal, null, 0, &written);
        if (status == 2) return false;
        Check(status);
        if (written < 0 || written > 16384) throw new GameApiCallException(3);
        var bytes = new byte[written];
        if (bytes.Length > 0)
        {
            int written2 = 0;
            fixed (byte* p = bytes)
                status = gameplayApi.CustomEffectInfo(Api.Ctx, h, incarnation, generation,
                    &rawIntensity, &rawRemaining, &rawHeal, p, bytes.Length, &written2);
            if (status == 2) return false;
            Check(status);
            if (written2 < 0 || written2 > bytes.Length) throw new GameApiCallException(3);
            state = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
        }
        intensity = rawIntensity;
        remainingSeconds = rawRemaining;
        healPerSecond = rawHeal;
        return true;
    }

    internal static bool CustomEffectSetState(EntityHandle h, ulong incarnation, ulong generation, string state)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (state.Contains('\0'))
            throw new ArgumentException("Custom effect state must not contain NUL", nameof(state));
        var bytes = new UTF8Encoding(false, true).GetBytes(state);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CustomEffectSetState(Api.Ctx, h, incarnation, generation, p, bytes.Length));
    }

    internal static bool CustomEffectUpdateParams(EntityHandle h, ulong incarnation, ulong generation,
        float intensity, float durationSeconds, float healPerSecond)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(intensity) || intensity < 0 || intensity > 10000f)
            throw new ArgumentOutOfRangeException(nameof(intensity));
        if (!float.IsFinite(durationSeconds) || durationSeconds <= 0 || durationSeconds > 3600f)
            throw new ArgumentOutOfRangeException(nameof(durationSeconds));
        if (!float.IsFinite(healPerSecond) || healPerSecond < 0 || healPerSecond > 1000f)
            throw new ArgumentOutOfRangeException(nameof(healPerSecond));
        return Accepted(gameplayApi.CustomEffectUpdateParams(Api.Ctx, h, incarnation, generation,
            intensity, durationSeconds, healPerSecond));
    }
}
