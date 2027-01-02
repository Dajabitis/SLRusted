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
    /// <summary>A hit before it does damage. Asked through <see cref="Decisions.TrySetJudge"/>, like the next two.</summary>
    Hurting = 128,
    /// <summary>A player who has no health left.</summary>
    Dying = 256,
    /// <summary>An effect that starts, changes or ends.</summary>
    Effects = 512,
    /// <summary>Flipping the held coin.</summary>
    Coin = 1024,
    /// <summary>Starting to use the held item.</summary>
    UseItem = 2048,
    /// <summary>Picking up an item, but not armor, ammo or candies. Asked through
    /// <see cref="Decisions.TrySetJudge"/>, like the next three. See <see cref="Question.Subject"/>.</summary>
    PickUp = 4096,
    /// <summary>Taking another item in hand, or none.</summary>
    ChangeItem = 8192,
    /// <summary>A player who becomes a target of SCP-096.</summary>
    Scp096Target = 16384,
    /// <summary>A grenade, SCP-018 or SCP-2176 that goes off. When refused, it is gone without an effect.</summary>
    Explode = 32768,
    /// <summary>A role change, asked like all that follow. <see cref="Question.NewRole"/> and
    /// <see cref="Question.SpawnFlags"/> may be changed, but after a death nothing can.</summary>
    ChangeRole = 1 << 16,
    /// <summary>Dropping or throwing an item, see <see cref="Question.IsThrown"/>.</summary>
    DropItem = 1 << 17,
    /// <summary>A player who cuffs another one or, without <see cref="QuestionSubject.IsSet"/>, frees them.</summary>
    Cuff = 1 << 18,
    /// <summary>A shot, when the weapon is ready.</summary>
    Shoot = 1 << 19,
    /// <summary>A reload or, with <see cref="QuestionSubject.IsSet"/>, an unload that the game allows.</summary>
    Reload = 1 << 20,
    /// <summary>Throwing a grenade or the like, with <see cref="QuestionSubject.IsSet"/> at full force.</summary>
    Throw = 1 << 21,
    /// <summary>Taking a candy. <see cref="QuestionSubject.Detail"/> is its kind, the serial how many were taken before.</summary>
    Candy = 1 << 22,
    /// <summary>A player who sets off a Tesla gate.</summary>
    Tesla = 1 << 23,
    /// <summary>A player whom SCP-106 takes to its pocket dimension.</summary>
    Pocket = 1 << 24,
    /// <summary>The start of the Alpha Warhead, with <see cref="QuestionSubject.IsSet"/> by itself. Without a player for the server.</summary>
    WarheadStart = 1 << 25,
    WarheadStop = 1 << 26,
    /// <summary>A respawn wave: the item is the <c>WaveKind</c>, the detail its size.</summary>
    Wave = 1 << 27,
    /// <summary>The end of the round. <see cref="Question.Winner"/> may be changed.</summary>
    RoundEnd = 1 << 28,
    /// <summary>Everything in <see cref="DecisionActions"/>, asked like the ones above.</summary>
    Action = 1 << 29,
    /// <summary><see cref="DecisionActions.Voice"/> and what follows from it: up to 50 a second for each speaker.</summary>
    Voice = 1 << 30,
}

/// <summary>What a question of <see cref="DecisionKinds.Action"/> is about. <c>action</c> in the server's
/// <c>session/plugins/decisions/kinds.rs</c> has the same numbers and says what the subject holds.</summary>
public enum DecisionActions
{
    None = 0,
    DropAmmo = 1,
    DroppedAmmo = 2,
    Search = 3,
    PickUpAmmo = 4,
    PickUpArmor = 5,
    PickUpCandy = 6,
    ToggleRadio = 7,
    RadioRange = 8,
    ToggleLight = 9,
    ToggleWeaponLight = 10,
    Attachments = 11,
    Elevator = 12,
    Generator = 13,
    WarheadLever = 14,
    Scp914Knob = 15,
    Scp914Start = 16,
    DryFire = 17,
    Noclip = 18,
    Spawn = 19,
    Loadout = 20,
    Kick = 21,
    Ban = 22,
    Mute = 23,
    Decontaminated = 24,
    Announcement = 25,
    ReportPlayer = 26,
    ReportCheater = 27,
    /// <summary>Only tells: the command <c>cleanup corpses</c> is done.</summary>
    CleanedCorpses = 28,
    /// <summary>Somebody steps into a sinkhole.</summary>
    Sinkhole = 29,
    /// <summary>A command is about to run.</summary>
    Command = 30,
    /// <summary>A command has run and its answer may be changed.</summary>
    CommandDone = 31,
    AdminChat = 32,
    BanIssue = 33,
    BanUpdate = 34,
    BanRevoke = 35,
    /// <summary>Somebody speaks. Comes as <see cref="DecisionKinds.Voice"/>, like the next one.</summary>
    Voice = 36,
    /// <summary>One listener is about to hear it.</summary>
    VoiceHeard = 37,
    Objective = 38,
    /// <summary>The influence of a faction.</summary>
    Influence = 39,
    Scp049Attack = 40,
    Scp049Sense = 41,
    Scp049Call = 42,
    Scp079Camera = 43,
    Scp079BlackoutRoom = 44,
    Scp079BlackoutZone = 45,
    Scp079Lockdown = 46,
    Scp079LockDoor = 47,
    Scp079UnlockDoor = 48,
    Scp079Tesla = 49,
    Scp096Charge = 50,
    Scp096PryGate = 51,
    Scp096TryNotToCry = 52,
    Scp106Attack = 53,
    Scp106Stalk = 54,
    Scp106Atlas = 55,
    Scp173Breakneck = 56,
    Scp173Tantrum = 57,
    Scp173Snap = 58,
    Scp173Teleport = 59,
    Scp939Attack = 60,
    Scp939Lunge = 61,
    Scp939Cloud = 62,
    Scp3114Disguise = 63,
    Scp3114Reveal = 64,
    Scp3114Strangle = 65,
    Scp3114Dance = 66,
    Milestone = 70,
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
    int Role, int EscapeScenario, int EscapeRole)
{
    /// <summary>For <see cref="DecisionKinds.Coin"/> and <see cref="DecisionKinds.UseItem"/>.</summary>
    public ushort ItemSerial => (ushort)TargetNetId;
    /// <summary>For <see cref="DecisionKinds.Coin"/> and <see cref="DecisionKinds.UseItem"/>.</summary>
    public int ItemType => Role;
    /// <summary>For <see cref="DecisionKinds.Locker"/>: one of the pedestals that hold SCP items.</summary>
    public bool IsScpPedestal => Kind == DecisionKinds.Locker && EscapeScenario != 0;
}

/// <summary>
/// Something the server asks about in the middle of it. The game cannot be used until the answer,
/// which is given by changing the question.
/// </summary>
public sealed class Question(DecisionKinds kind, uint playerNetId, HitReport hit, string effect, QuestionSubject subject)
{
    public DecisionKinds Kind { get; } = kind;
    /// <summary>For <see cref="DecisionKinds.Explode"/> 0 when the thrower is gone.</summary>
    public uint PlayerNetId { get; } = playerNetId;
    public QuestionSubject Subject { get; } = subject;
    /// <summary>For hits and deaths. <c>Health</c> is what the victim has, and nothing is absorbed yet.</summary>
    public HitReport Hit { get; } = hit;
    /// <summary>For hits: before armor. -1 kills.</summary>
    public float Damage { get; set; }
    /// <summary>For effects: the full name of the game's class. For a role change its reason. For an action its
    /// text, which can be changed for kicks, bans and reports.</summary>
    public string Effect { get; set; } = effect;
    /// <summary>For effects. 0 ends the effect, and then stays 0.</summary>
    public byte Intensity { get; set; }
    /// <summary>For effects, in seconds. 0 is without an end. For a spawn the rotation.</summary>
    public float Duration { get; set; }
    public bool IsAllowed { get; set; } = true;

    public DecisionActions Action { get; init; }
    /// <summary>For actions that let it be changed.</summary>
    public Vector3 Position { get; set; } = subject.Position;
    internal int Item { get; private set; } = subject.ItemType;
    /// <summary>For actions that let what <see cref="QuestionSubject.ItemType"/> holds be changed, such as a voice channel.</summary>
    public int Changed { get => Item; set => Item = value; }
    /// <summary>For actions that let it be changed.</summary>
    public int Detail { get; set; } = subject.Detail;
    /// <summary>For <see cref="DecisionKinds.ChangeRole"/>. The role so far is <see cref="QuestionSubject.OldItemType"/>.</summary>
    public int NewRole { get => Item; set => Item = value; }
    /// <summary>For <see cref="DecisionKinds.ChangeRole"/>.</summary>
    public int SpawnFlags { get => Detail; set => Detail = value; }
    /// <summary>For <see cref="DecisionKinds.DropItem"/>.</summary>
    public bool IsThrown { get => Detail != 0; set => Detail = value ? 1 : 0; }
    /// <summary>For <see cref="DecisionKinds.RoundEnd"/>: the game's <c>LeadingTeam</c>.</summary>
    public int Winner { get => Item; set => Item = value; }

    /// <summary>For what waits for an answer.</summary>
    internal PendingDecision Pending { get; init; }

    internal readonly record struct Changes(bool IsAllowed, float Damage, string Effect, byte Intensity, float Duration,
        Vector3 Position, int Item, int Detail)
    {
        internal bool IsValid => float.IsFinite(Damage) && float.IsFinite(Duration) && Effect is not null
            && float.IsFinite(Position.X) && float.IsFinite(Position.Y) && float.IsFinite(Position.Z);
    }

    /// <summary>Everything that an answer can change.</summary>
    internal Changes State
    {
        get => new(IsAllowed, Damage, Effect, Intensity, Duration, Position, Item, Detail);
        set => (IsAllowed, Damage, Effect, Intensity, Duration, Position, Item, Detail) =
            (value.IsAllowed, value.Damage, value.Effect, value.Intensity, value.Duration, value.Position, value.Item, value.Detail);
    }

    /// <summary>The question as it stands now, for the next one to ask.</summary>
    internal Question Again() => new(Kind, PlayerNetId, Hit with { Damage = Damage }, Effect,
        Subject with { ItemType = Item, Detail = Detail, IsSet = Detail != 0, Position = Position })
    {
        Action = Action, Pending = Pending, State = State,
    };
}

/// <summary>What a question from <see cref="DecisionKinds.PickUp"/> on is about.</summary>
/// <param name="NetId">The pickup, the projectile, the Tesla gate, or the player it is done to.</param>
/// <param name="Serial">Of the item, 0 for none.</param>
/// <param name="ItemType">Of the item, -1 for none.</param>
/// <param name="OldSerial">Of the item in hand so far.</param>
/// <param name="OldItemType">Of the item in hand so far.</param>
/// <param name="Detail">See the kinds. For a Jailbird that is picked up or taken in hand, the charges it has made.</param>
/// <param name="IsSet">The detail is not 0. For SCP-096 the target looked, rather than hurt it.</param>
/// <param name="Position">Of the pickup or the projectile.</param>
public readonly record struct QuestionSubject(uint NetId, ushort Serial, int ItemType, ushort OldSerial, int OldItemType,
    int Detail, bool IsSet, Vector3 Position);

/// <summary>A hit the game accepted. Ids of 0 stand for nobody, a weapon or room of -1 for none.</summary>
public readonly record struct HitReport(uint VictimNetId, uint AttackerNetId, int Kind, int Translation, int Subtype,
    int Weapon, int Hitbox, bool Killed, int VictimRole, int VictimRoom, float Damage, float Health, float ArtificialHealth,
    float HumeShield, Vector3 VictimPosition);

/// <summary>
/// Lets a plugin decide about actions by itself. Only one can at a time, the last to call <see cref="TryListen"/>, and
/// it is asked after the handlers of events such as <see cref="InventorySubscriptions.DroppingItem"/>, which most
/// plugins should use instead.
/// </summary>
public static class Decisions
{
    /// <summary>What waits from now on. <see cref="DecisionKinds.None"/> lets everything go on.</summary>
    public static bool TryListen(DecisionKinds kinds) => ActionHub.ListenDirect(kinds);

    /// <summary>The first waiting action after the one with the id <paramref name="after"/>.</summary>
    public static bool TryNext(int after, out PendingDecision pending) => ActionHub.TryNextForDirect(after, out pending);

    internal static bool TryNextOfAll(int after, out PendingDecision pending)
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
        ActionHub.AnswerForDirect(id, allow, grant, escapeScenario, escapeRole);

    internal static bool AnswerServer(int id, bool allow, bool grant = false, int escapeScenario = 0, int escapeRole = -1) =>
        SlForgeGame.DecisionAnswer(id, allow, grant, escapeScenario, escapeRole);

    /// <summary>Takes the oldest hit that has not been taken yet.</summary>
    public static bool TryTakeHit(out HitReport hit)
    {
        Span<int> raw = stackalloc int[10];
        Span<float> amounts = stackalloc float[7];
        bool ok = SlForgeGame.TryHitNext(raw, amounts);
        hit = ok ? HitOf(raw, amounts) : default;
        return ok;
    }

    private static HitReport HitOf(ReadOnlySpan<int> raw, ReadOnlySpan<float> amounts) =>
        new((uint)raw[0], (uint)raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7] != 0, raw[8], raw[9],
            amounts[0], amounts[1], amounts[2], amounts[3], new(amounts[4], amounts[5], amounts[6]));

    /// <summary>
    /// Who answers questions of the kinds given to <see cref="TryListen"/>; null for nobody. The server
    /// waits meanwhile, so answer quickly. If the judge throws, the server goes on by itself.
    /// </summary>
    public static bool TrySetJudge(Action<Question>? judge) => ActionHub.SetDirectJudge(judge);

    internal static bool SetServerJudge(Action<Question>? judge)
    {
        if (judge is null)
            return SlForgeGame.SetJudge(null);
        return SlForgeGame.SetJudge((values, amounts, effect) =>
        {
            HitReport hit = HitOf(values.AsSpan(3), amounts.AsSpan(1));
            ReadOnlySpan<int> about = values.AsSpan(13);
            QuestionSubject subject = new((uint)about[0], (ushort)about[1], about[2], (ushort)about[3], about[4], about[5],
                about[5] != 0, hit.VictimPosition);
            Question question = new((DecisionKinds)values[0], (uint)values[1], hit, effect, subject)
            {
                Intensity = (byte)values[2],
                Duration = amounts[0],
                Damage = amounts[1],
                Action = (DecisionActions)about[6],
            };
            judge(question);
            (values[2], amounts[0], amounts[1]) = (question.Intensity, question.Duration, question.Damage);
            (values[15], values[18]) = (question.Item, question.Detail);
            (amounts[5], amounts[6], amounts[7]) = (question.Position.X, question.Position.Y, question.Position.Z);
            if (question.Effect != effect)
                SlForgeGame.ChangeQuestionText(question.Effect);
            return question.IsAllowed;
        });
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
