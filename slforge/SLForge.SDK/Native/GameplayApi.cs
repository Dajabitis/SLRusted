using System.Diagnostics.CodeAnalysis;
using System.Numerics;
using System.Text;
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

    internal static bool SelectItem(EntityHandle h, ushort serial, ulong generation = 0)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.SelectItem(Api.Ctx, h, serial, generation));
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

    internal static bool AssignEffect(EntityHandle h, string name, byte intensity)
    {
        EnsureGameplayApi();
        byte[] bytes = EffectName(name);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.EffectAssign(Api.Ctx, h, p, bytes.Length, intensity));
    }

    internal static bool EndEffect(EntityHandle h, string name)
    {
        EnsureGameplayApi();
        byte[] bytes = EffectName(name);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.EffectEnd(Api.Ctx, h, p, bytes.Length));
    }

    internal static EntityHandle[] ReadDummies()
    {
        EnsureGameplayApi();
        return ReadBuffer<EntityHandle>((p, n, c) => gameplayApi.Dummies(Api.Ctx, p, n, c), MaxPlayerEntries);
    }

    internal static bool ClearEffects(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ClearEffects(Api.Ctx, h));
    }

    internal static bool TryFirearm(EntityHandle h, ushort serial, ulong generation, out FirearmSnapshot state)
    {
        EnsureGameplayApi();
        if (serial == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(serial));
        }
        FirearmStateNative raw = default;
        bool ok = Accepted(gameplayApi.Firearm(Api.Ctx, h, serial, generation, &raw));
        state = ok ? FirearmSnapshot.From(serial, raw) : default;
        return ok;
    }

    /// <summary>Empty for anything but a firearm.</summary>
    internal static int[] ReadAttachmentTable(ItemTypeId type)
    {
        EnsureGameplayApi();
        return ReadValues((p, n, c) => gameplayApi.AttachmentTable(Api.Ctx, (int)type, p, n, c));
    }

    internal static int[] ReadFirearmDetails(EntityHandle h, ushort serial)
    {
        EnsureGameplayApi();
        return ReadValues((p, n, c) => gameplayApi.FirearmDetails(Api.Ctx, h, serial, p, n, c));
    }

    internal static bool ChangeFirearm(EntityHandle h, ushort serial, FirearmChange what, int value)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.FirearmChange(Api.Ctx, h, serial, (int)what, value));
    }

    /// <summary>Empty for anything but a radio or a Jailbird.</summary>
    internal static int[] ReadItemDetails(EntityHandle h, ushort serial)
    {
        EnsureGameplayApi();
        return ReadValues((p, n, c) => gameplayApi.ItemDetails(Api.Ctx, h, serial, p, n, c));
    }

    internal static int[] ReadPickupDetails(EntityHandle h)
    {
        EnsureGameplayApi();
        return ReadValues((p, n, c) => gameplayApi.PickupDetails(Api.Ctx, h, p, n, c));
    }

    internal static bool ChangePickup(EntityHandle h, PickupChange what, params ReadOnlySpan<float> values)
    {
        EnsureGameplayApi();
        fixed (float* p = values)
            return Accepted(gameplayApi.PickupChange(Api.Ctx, h, (int)what, p, values.Length));
    }

    internal static bool ChangePickupAttachments(EntityHandle h, uint code)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PickupAttachments(Api.Ctx, h, code));
    }

    private const int MaxValues = 128;

    /// <summary>Empty when the server has nothing of the kind.</summary>
    private static int[] ReadValues(CopyBuffer<int> copy)
    {
        int* values = stackalloc int[MaxValues];
        int count = 0;
        return Accepted(copy(values, MaxValues, &count)) ? new ReadOnlySpan<int>(values, count).ToArray() : [];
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
            || scale.X == 0 || scale.Y == 0 || scale.Z == 0
            || MathF.Abs(scale.X) > 1000 || MathF.Abs(scale.Y) > 1000 || MathF.Abs(scale.Z) > 1000)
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

    internal static bool PlayerExplode(EntityHandle h)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerExplode(Api.Ctx, h));
    }

    internal static bool PlayerKill(EntityHandle h, string reason)
    {
        EnsureGameplayApi();
        byte[] bytes = BroadcastText(reason);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.PlayerKillReason(Api.Ctx, h, p, bytes.Length));
    }

    internal static bool PlayerSetFakeRole(EntityHandle h, RoleTypeId role)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerSetFakeRole(Api.Ctx, h, (int)role));
    }

    internal static bool PlayerSetSeenRole(EntityHandle h, EntityHandle viewer, RoleTypeId role, int unit)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerSetSeenRole(Api.Ctx, h, viewer, (int)role, unit));
    }

    internal static bool PlayerSetGhost(EntityHandle h, bool on)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerSetGhost(Api.Ctx, h, on ? 1 : 0));
    }

    internal static bool TryPlayerGhost(EntityHandle h, out bool ghost)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.PlayerGhost(Api.Ctx, h, &raw));
        ghost = ok && raw != 0;
        return ok;
    }

    internal static bool PlayerConsole(EntityHandle h, string text, string color)
    {
        EnsureGameplayApi();
        ArgumentException.ThrowIfNullOrWhiteSpace(color);
        if (color.Contains('#') || color.Contains('\0'))
            throw new ArgumentException("A color name must not contain '#'", nameof(color));
        byte[] bytes = BroadcastText(text), name = GameText.Encode(color, 64, nameof(color));
        fixed (byte* p = bytes, c = name)
            return Accepted(gameplayApi.PlayerConsole(Api.Ctx, h, p, bytes.Length, c, name.Length));
    }

    internal static bool TryPlayerSpectated(EntityHandle h, out uint netId)
    {
        EnsureGameplayApi();
        uint raw = 0;
        bool ok = Accepted(gameplayApi.PlayerSpectated(Api.Ctx, h, &raw));
        netId = ok ? raw : 0;
        return ok;
    }

    internal static bool PlayerShowText(EntityHandle h, string text, ReadOnlySpan<float> place, out int id)
    {
        EnsureGameplayApi();
        byte[] bytes = BroadcastText(text);
        int raw = 0;
        bool ok;
        fixed (byte* p = bytes)
        fixed (float* values = place)
            ok = Accepted(gameplayApi.PlayerShowText(Api.Ctx, h, p, bytes.Length, values, place.Length, &raw));
        id = raw;
        return ok;
    }

    internal static bool PlayerChangeText(EntityHandle h, int id, string text, ReadOnlySpan<float> place)
    {
        EnsureGameplayApi();
        byte[] bytes = BroadcastText(text);
        fixed (byte* p = bytes)
        fixed (float* values = place)
            return Accepted(gameplayApi.PlayerChangeText(Api.Ctx, h, id, p, bytes.Length, values, place.Length));
    }

    internal static bool PlayerHideText(EntityHandle h, int id)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerHideText(Api.Ctx, h, id));
    }

    /// <summary>A text on the screen, which may be empty.</summary>
    private static byte[] ScreenContent(string text) => text.Length == 0 ? [] : string.IsNullOrWhiteSpace(text)
        ? System.Text.Encoding.UTF8.GetBytes(text)
        : BroadcastText(text);

    // The pointer to an empty array is null, which the server takes for no text at all.
    private static readonly byte[] Nothing = [0];

    internal static bool PlayerHint(EntityHandle h, string text, float seconds)
    {
        EnsureGameplayApi();
        byte[] bytes = ScreenContent(text);
        fixed (byte* p = bytes.Length == 0 ? Nothing : bytes)
            return Accepted(gameplayApi.PlayerHint(Api.Ctx, h, p, bytes.Length, seconds));
    }

    internal static bool ScreenOpen(EntityHandle h, int? sortOrder, out int id)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.ScreenOpen(Api.Ctx, h, sortOrder is null ? 0 : 1, sortOrder ?? 0, &raw));
        id = raw;
        return ok;
    }

    internal static bool ScreenAdd(EntityHandle h, int screen, int parent, string? text, out int element)
    {
        EnsureGameplayApi();
        int raw = 0;
        byte[] bytes = text is null ? [] : ScreenContent(text);
        bool ok;
        fixed (byte* p = bytes.Length == 0 ? Nothing : bytes)
            ok = Accepted(gameplayApi.ScreenAdd(Api.Ctx, h, screen, parent, text is null ? null : p, bytes.Length, &raw));
        element = raw;
        return ok;
    }

    internal static bool ScreenStyle(EntityHandle h, int screen, int element, ReadOnlySpan<float> styles, int count)
    {
        EnsureGameplayApi();
        fixed (float* p = styles)
            return Accepted(gameplayApi.ScreenStyle(Api.Ctx, h, screen, element, p, count));
    }

    internal static bool ScreenText(EntityHandle h, int screen, int element, string text)
    {
        EnsureGameplayApi();
        byte[] bytes = ScreenContent(text);
        fixed (byte* p = bytes.Length == 0 ? Nothing : bytes)
            return Accepted(gameplayApi.ScreenText(Api.Ctx, h, screen, element, p, bytes.Length));
    }

    internal static bool ScreenShow(EntityHandle h, int screen)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ScreenShow(Api.Ctx, h, screen));
    }

    internal static bool ScreenClose(EntityHandle h, int screen)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ScreenClose(Api.Ctx, h, screen));
    }

    internal static void SettingsDefine(ReadOnlySpan<byte> pack)
    {
        EnsureGameplayApi();
        fixed (byte* p = pack.IsEmpty ? Nothing : pack)
            Check(gameplayApi.SettingsDefine(Api.Ctx, p, pack.Length));
    }

    internal static void SettingsClear()
    {
        EnsureGameplayApi();
        Check(gameplayApi.SettingsDefine(Api.Ctx, null, 0));
    }

    internal static bool SettingsSend(EntityHandle h, ReadOnlySpan<byte> pack)
    {
        EnsureGameplayApi();
        fixed (byte* p = pack.IsEmpty ? Nothing : pack)
            return Accepted(gameplayApi.SettingsSend(Api.Ctx, h, p, pack.Length));
    }

    internal static bool SettingsUpdate(EntityHandle h, int id, byte type, ReadOnlySpan<byte> payload)
    {
        EnsureGameplayApi();
        fixed (byte* p = payload.IsEmpty ? Nothing : payload)
            return Accepted(gameplayApi.SettingsUpdate(Api.Ctx, h, id, type, p, payload.Length));
    }

    // The longest text of the game and its length. Only the server's thread gets here.
    private static readonly byte[] SettingValue = new byte[ushort.MaxValue + 1];

    internal static bool SettingsNext(out SettingAnswer answer)
    {
        EnsureGameplayApi();
        answer = default;
        int* values = stackalloc int[4];
        int written = 0;
        fixed (byte* p = SettingValue)
            Check(gameplayApi.SettingsNext(Api.Ctx, values, p, SettingValue.Length, &written));
        ValidateCount(written, SettingValue.Length);
        if (values[1] == 0)
            return false;
        answer = values[1] == 1
            ? new(values[0], (byte)values[2], values[3], SettingValue[..written], false)
            : new(values[0], null, values[2], [], values[3] != 0);
        return true;
    }

    internal static void NewcomersListen(bool isListening)
    {
        EnsureGameplayApi();
        Check(gameplayApi.NewcomersListen(Api.Ctx, isListening ? 1 : 0));
    }

    internal static bool NewcomerNext([NotNullWhen(true)] out Newcomer? newcomer)
    {
        EnsureGameplayApi();
        // A user id and an address.
        const int Capacity = 512;
        int* values = stackalloc int[3];
        byte* names = stackalloc byte[Capacity];
        Check(gameplayApi.NewcomerNext(Api.Ctx, values, names, Capacity));
        newcomer = null;
        if (values[0] == 0) return false;
        ValidateCount(values[1], Capacity);
        ValidateCount(values[2], Capacity - values[1]);
        newcomer = new(values[0], Encoding.UTF8.GetString(names, values[1]), Encoding.UTF8.GetString(names + values[1], values[2]));
        return true;
    }

    /// <summary>Lets them in, or turns them away for a reason.</summary>
    internal static bool NewcomerAnswer(int connection, string? rejection)
    {
        EnsureGameplayApi();
        if (rejection is null) return Accepted(gameplayApi.NewcomerAnswer(Api.Ctx, connection, null, 0));
        byte[] text = ShortText(rejection);
        fixed (byte* p = text.Length == 0 ? Nothing : text)
            return Accepted(gameplayApi.NewcomerAnswer(Api.Ctx, connection, p, text.Length));
    }

    internal static bool NewcomerPopup(int connection, string? shown)
    {
        EnsureGameplayApi();
        if (shown is null) return Accepted(gameplayApi.NewcomerPopup(Api.Ctx, connection, null, 0));
        byte[] text = ShortText(shown);
        fixed (byte* p = text.Length == 0 ? Nothing : text)
            return Accepted(gameplayApi.NewcomerPopup(Api.Ctx, connection, p, text.Length));
    }

    /// <summary>What a popup may hold; the rest is left out.</summary>
    private static byte[] ShortText(string text)
    {
        const int MostBytes = 8 * 1024;
        byte[] all = Encoding.UTF8.GetBytes(text);
        if (all.Length <= MostBytes) return all;
        int end = MostBytes;
        // Not in the middle of a letter.
        while ((all[end] & 0xC0) == 0x80) end--;
        return all[..end];
    }

    internal static ConnectionState StateOfConnection(int connection)
    {
        EnsureGameplayApi();
        int state;
        Check(gameplayApi.ConnectionState(Api.Ctx, connection, &state));
        return (ConnectionState)state;
    }

    internal static int ServerPlayers()
    {
        EnsureGameplayApi();
        int players;
        Check(gameplayApi.ServerPlayers(Api.Ctx, &players));
        return players;
    }

    internal static int ServerSlots()
    {
        EnsureGameplayApi();
        int slots;
        Check(gameplayApi.ServerSlots(Api.Ctx, &slots));
        return slots;
    }

    internal static bool DecisionsListen(int mask)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.DecisionsListen(Api.Ctx, mask));
    }

    internal static bool TryDecisionNext(int after, Span<int> values)
    {
        EnsureGameplayApi();
        fixed (int* p = values)
            return Accepted(gameplayApi.DecisionNext(Api.Ctx, after, p, values.Length));
    }

    internal static bool DecisionAnswer(int id, bool allow, bool grant, int scenario, int role)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.DecisionAnswer(Api.Ctx, id, allow ? 1 : 0, grant ? 1 : 0, scenario, role));
    }

    internal static bool TryHitNext(Span<int> values, Span<float> amounts)
    {
        EnsureGameplayApi();
        fixed (int* v = values)
        fixed (float* a = amounts)
            return Accepted(gameplayApi.HitNext(Api.Ctx, v, values.Length, a, amounts.Length));
    }

    private static Func<int[], float[], string, bool>? judge;

    /// <summary>See <c>set_judge</c> of the server for the values.</summary>
    internal static bool SetJudge(Func<int[], float[], string, bool>? value)
    {
        EnsureGameplayApi();
        delegate* unmanaged[Cdecl]<int*, float*, byte*, int, int> call = &Judge;
        judge = value;
        return Accepted(gameplayApi.SetJudge(Api.Ctx, value is null ? 0 : (IntPtr)call));
    }

    /// <summary>Only while the judge answers.</summary>
    internal static void ChangeQuestionText(string text)
    {
        byte[] bytes = System.Text.Encoding.UTF8.GetBytes(text + '\0');
        fixed (byte* p = bytes)
            gameplayApi.JudgeText(0, p, bytes.Length - 1);
    }

    [System.Runtime.InteropServices.UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
    private static int Judge(int* values, float* amounts, byte* effect, int length)
    {
        try
        {
            var known = new Span<int>(values, QuestionValues).ToArray();
            var numbers = new Span<float>(amounts, QuestionAmounts).ToArray();
            bool allowed = judge?.Invoke(known, numbers, System.Text.Encoding.UTF8.GetString(effect, length)) ?? true;
            known.CopyTo(new Span<int>(values, QuestionValues));
            numbers.CopyTo(new Span<float>(amounts, QuestionAmounts));
            return allowed ? 1 : 0;
        }
        catch (Exception)
        {
            // An exception must not reach the server, whose own decision then stands.
            return 1;
        }
    }

    internal const int QuestionValues = 20;
    internal const int QuestionAmounts = 8;

    internal static bool ExtendEffect(EntityHandle h, string name, byte intensity, float duration)
    {
        EnsureGameplayApi();
        var bytes = System.Text.Encoding.UTF8.GetBytes(name);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.EffectExtend(Api.Ctx, h, p, bytes.Length, intensity, duration));
    }

    internal static bool RemoveItem(EntityHandle h, ushort serial)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ItemRemove(Api.Ctx, h, serial));
    }

    internal static bool SetCandies(EntityHandle h, ushort serial, ReadOnlySpan<byte> candies)
    {
        EnsureGameplayApi();
        fixed (byte* p = candies)
            return Accepted(gameplayApi.ItemCandies(Api.Ctx, h, serial, p, candies.Length));
    }

    internal static bool SetEnergy(EntityHandle h, ushort serial, float energy)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ItemEnergy(Api.Ctx, h, serial, energy));
    }

    internal static bool SpawnGrenade(EntityHandle owner, ItemTypeId type, Vector3 at, float fuse)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.GrenadeSpawn(Api.Ctx, owner, (int)type, at.X, at.Y, at.Z, fuse));
    }

    internal static bool SpawnTantrum(Vector3 at)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.TantrumSpawn(Api.Ctx, at.X, at.Y, at.Z));
    }

    internal static bool SpawnVase(ItemTypeId type, Vector3 at)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.VaseSpawn(Api.Ctx, (int)type, at.X, at.Y, at.Z));
    }

    internal static bool TryDoorTag(uint netId, uint component, out string tag)
    {
        EnsureGameplayApi();
        Span<byte> bytes = stackalloc byte[256];
        int count = 0;
        bool ok;
        fixed (byte* p = bytes)
            ok = Accepted(gameplayApi.DoorTag(Api.Ctx, netId, component, p, bytes.Length, &count));
        tag = ok ? System.Text.Encoding.UTF8.GetString(bytes[..count]) : string.Empty;
        return ok;
    }

    internal static bool TryPlayerStamina(EntityHandle h, out float stamina)
    {
        EnsureGameplayApi();
        float raw = 0;
        bool ok = Accepted(gameplayApi.PlayerStamina(Api.Ctx, h, &raw));
        stamina = raw;
        return ok;
    }

    internal static bool PlayerSetStamina(EntityHandle h, float stamina)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PlayerSetStamina(Api.Ctx, h, stamina));
    }

    internal static bool TryItemAccess(EntityHandle h, ushort serial, bool doorIsOpen, out int permissions, out int singleUse)
    {
        EnsureGameplayApi();
        int held = 0, single = 0;
        bool ok = Accepted(gameplayApi.ItemAccess(Api.Ctx, h, serial, doorIsOpen ? 1 : 0, &held, &single));
        (permissions, singleUse) = (held, single);
        return ok;
    }

    internal static bool ItemSpend(EntityHandle h, ushort serial)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ItemSpend(Api.Ctx, h, serial));
    }

    internal static bool TryPlayerFlags(EntityHandle h, out int flags)
    {
        EnsureGameplayApi();
        int raw = 0;
        bool ok = Accepted(gameplayApi.PlayerFlags(Api.Ctx, h, &raw));
        flags = raw;
        return ok;
    }

    internal static bool TryRoomRotation(ulong world, uint index, out Quaternion rotation)
    {
        EnsureGameplayApi();
        float* q = stackalloc float[4];
        bool ok = Accepted(gameplayApi.RoomRotation(Api.Ctx, world, index, q));
        rotation = ok ? new Quaternion(q[0], q[1], q[2], q[3]) : Quaternion.Identity;
        return ok;
    }

    internal static bool LaunchPlayer(EntityHandle h, float speed)
    {
        EnsureGameplayApi();
        if (!(speed > 0 && speed <= Features.Players.Movement.MaxLaunchSpeed))
            throw new ArgumentOutOfRangeException(nameof(speed));
        return Accepted(gameplayApi.PlayerLaunch(Api.Ctx, h, speed));
    }

    internal static bool ShowHitmarker(EntityHandle h, float size, bool audio, int kind)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(size)) throw new ArgumentOutOfRangeException(nameof(size));
        return Accepted(gameplayApi.PlayerHitmarker(Api.Ctx, h, size, audio ? 1 : 0, kind));
    }

    internal static bool TryRoomGravity(ulong world, uint index, out Vector3 gravity)
    {
        EnsureGameplayApi();
        float* v = stackalloc float[3];
        bool ok = Accepted(gameplayApi.RoomGravity(Api.Ctx, world, index, v));
        gravity = ok ? new Vector3(v[0], v[1], v[2]) : default;
        return ok;
    }

    internal static bool SetRoomGravity(ulong world, uint index, Vector3? gravity)
    {
        EnsureGameplayApi();
        if (gravity is not { } g) return Accepted(gameplayApi.RoomSetGravity(Api.Ctx, world, index, null));
        if (!float.IsFinite(g.X) || !float.IsFinite(g.Y) || !float.IsFinite(g.Z)
            || Math.Abs(g.X) > 100000 || Math.Abs(g.Y) > 100000 || Math.Abs(g.Z) > 100000)
            throw new ArgumentOutOfRangeException(nameof(gravity));
        float* v = stackalloc float[3] { g.X, g.Y, g.Z };
        return Accepted(gameplayApi.RoomSetGravity(Api.Ctx, world, index, v));
    }

    internal static bool TryDoorForward(uint netId, out Vector3 forward)
    {
        EnsureGameplayApi();
        float* v = stackalloc float[3];
        bool ok = Accepted(gameplayApi.DoorForward(Api.Ctx, netId, v));
        forward = ok ? new Vector3(v[0], v[1], v[2]) : Vector3.UnitZ;
        return ok;
    }

    private const int PlayerFactCount = 5;

    /// <summary>Round trip and silence in milliseconds, permissions, and the bits of the body's height.</summary>
    internal static bool TryPlayerFacts(EntityHandle h, out int rtt, out int idle, out ulong permissions, out float height)
    {
        EnsureGameplayApi();
        int* values = stackalloc int[PlayerFactCount];
        int count = 0;
        bool ok = Accepted(gameplayApi.PlayerFacts(Api.Ctx, h, values, PlayerFactCount, &count)) && count == PlayerFactCount;
        (rtt, idle, permissions, height) = ok
            ? (values[0], values[1], (uint)values[2] | (ulong)(uint)values[3] << 32, BitConverter.Int32BitsToSingle(values[4]))
            : default;
        return ok;
    }

    internal static bool TryPlayerAddress(EntityHandle h, out string address)
    {
        EnsureGameplayApi();
        Span<byte> bytes = stackalloc byte[256];
        int count = 0;
        bool ok;
        fixed (byte* p = bytes)
            ok = Accepted(gameplayApi.PlayerAddress(Api.Ctx, h, p, bytes.Length, &count));
        address = ok ? System.Text.Encoding.UTF8.GetString(bytes[..count]) : string.Empty;
        return ok;
    }

    /// <summary>The key of the player's Remote Admin group, empty without one.</summary>
    internal static bool TryPlayerGroup(EntityHandle h, out string group)
    {
        EnsureGameplayApi();
        Span<byte> bytes = stackalloc byte[256];
        int count = 0;
        bool ok;
        fixed (byte* p = bytes)
            ok = Accepted(gameplayApi.PlayerGroup(Api.Ctx, h, p, bytes.Length, &count));
        group = ok ? System.Text.Encoding.UTF8.GetString(bytes[..count]) : string.Empty;
        return ok;
    }

    /// <param name="who">One of the constants of <see cref="Plugin.PermissionRequest"/>.</param>
    internal static bool PermissionCheck(int who, EntityHandle h, string asked)
    {
        EnsureGameplayApi();
        ArgumentException.ThrowIfNullOrWhiteSpace(asked);
        byte[] bytes = GameText.Encode(asked.Trim(), 4096, nameof(asked));
        int given = 0;
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.PermissionCheck(Api.Ctx, who, h, p, bytes.Length, &given)) && given != 0;
    }

    /// <summary>"+" and JSON, or "-" and what is wrong. Null when the server has no permissions to ask.</summary>
    internal static string? PermissionRequest(EntityHandle h, string request)
    {
        EnsureGameplayApi();
        byte[] bytes = GameText.Encode(request, 4096, nameof(request));
        const int tooSmall = 4, mostBytes = 16 * 1024 * 1024;
        byte[] reply = new byte[4096];
        int count = 0, status;
        fixed (byte* p = bytes)
        {
            fixed (byte* r = reply) status = gameplayApi.PermissionRequest(Api.Ctx, h, p, bytes.Length, r, reply.Length, &count);
            // Only questions get long replies, so asking again changes nothing twice.
            if (status == tooSmall && count is > 0 and <= mostBytes)
            {
                reply = new byte[count];
                fixed (byte* r = reply) status = gameplayApi.PermissionRequest(Api.Ctx, h, p, bytes.Length, r, reply.Length, &count);
            }
        }
        return status == 0 && count > 0 && count <= reply.Length ? System.Text.Encoding.UTF8.GetString(reply, 0, count) : null;
    }

    /// <summary>"+" and JSON, or "-" and what is wrong. Null while the game cannot be used or when the player is gone.</summary>
    internal static string? WorldRequest(EntityHandle h, string request)
    {
        EnsureGameplayApi();
        byte[] bytes = GameText.Encode(request, 64 * 1024, nameof(request));
        const int tooSmall = 4, mostBytes = 16 * 1024 * 1024;
        byte[] reply = new byte[16 * 1024];
        int count = 0, status;
        fixed (byte* p = bytes)
        {
            fixed (byte* r = reply) status = gameplayApi.WorldRequest(Api.Ctx, h, p, bytes.Length, r, reply.Length, &count);
            // Only questions get long replies, so asking again changes nothing twice.
            if (status == tooSmall && count is > 0 and <= mostBytes)
            {
                reply = new byte[count];
                fixed (byte* r = reply) status = gameplayApi.WorldRequest(Api.Ctx, h, p, bytes.Length, r, reply.Length, &count);
            }
        }
        return status == 0 && count > 0 && count <= reply.Length ? System.Text.Encoding.UTF8.GetString(reply, 0, count) : null;
    }

    internal static bool ServerCommand(string line)
    {
        EnsureGameplayApi();
        byte[] bytes = BroadcastText(line);
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.ServerCommand(Api.Ctx, p, bytes.Length));
    }

    internal static bool TryMapInfo(out int seed, out int holiday)
    {
        EnsureGameplayApi();
        int s = 0, active = 0;
        bool ok = Accepted(gameplayApi.MapInfo(Api.Ctx, &s, &active));
        (seed, holiday) = (s, active);
        return ok;
    }

    internal static bool TryRoomPrefab(ulong world, uint index, out string name)
    {
        EnsureGameplayApi();
        Span<byte> bytes = stackalloc byte[256];
        int count = 0;
        bool ok;
        fixed (byte* p = bytes)
            ok = Accepted(gameplayApi.RoomPrefab(Api.Ctx, world, index, p, bytes.Length, &count));
        name = ok ? System.Text.Encoding.UTF8.GetString(bytes[..count]) : string.Empty;
        return ok;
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

    internal static bool PlayerDropItem(EntityHandle h, uint serial, ulong generation = 0)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.DropItem(Api.Ctx, h, serial, generation));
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
