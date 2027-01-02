using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    /// <summary>What the simulated server listens to, holds back and gets as answers.</summary>
    static int listenedTo;
    static bool hasJudge;
    static readonly List<int[]> heldActions = [];
    static readonly List<(int Id, bool Allow, bool Grant, int Scenario, int Role)> answers = [];

    static int[] Held(int id, DecisionKinds kind, bool canOpen = false, int role = -1, int scenario = 0, int newRole = -1, int target = 7) =>
        [id, (int)kind, (int)NetId, target, 2, 16, 0, canOpen ? 1 : 0, 0, 0, role, scenario, newRole];

    static Question Asked(DecisionKinds kind, QuestionSubject subject, DecisionActions action = DecisionActions.None, float damage = 0, string text = "") =>
        new(kind, NetId, default(HitReport) with { Damage = damage }, text, subject) { Action = action, Damage = damage };

    static void ActionHookTests()
    {
        SlForgeGame.SetApi(CreateTable());
        SetGameplayTable();
        var turns = new Queue<Action>();
        var errors = new List<string>();
        PluginEventSubscriptions Plugin() => new(turns.Enqueue, (name, _) => errors.Add(name));
        void RunTurns() { while (turns.TryDequeue(out Action? turn)) turn(); }
        PluginEventSubscriptions first = Plugin(), second = Plugin();

        QuestionSubject item = new(0, 5, (int)ItemTypeId.Medkit, 0, -1, 0, false, default);
        var heard = new List<string>();
        ItemDroppingEvent? late = null;
        IDisposable throws = first.Inventory.DroppingItem(e => { e.IsThrown = true; throw new InvalidOperationException(); }, 10);
        first.Inventory.DroppingItem(e => heard.Add($"first {e.IsThrown} {e.Serial} {e.ItemType}"));
        second.Inventory.DroppingItem(e => e.IsThrown = true);
        second.Inventory.DroppedItem(e => { late = e; heard.Add($"after {e.IsThrown}"); });
        ActionHub.Turn();
        Check(listenedTo == (int)DecisionKinds.DropItem && hasJudge, "the server asks about what plugins subscribe to");

        Question drop = Asked(DecisionKinds.DropItem, item);
        ActionHub.Judge(drop);
        Check(drop.IsThrown && drop.IsAllowed && errors.SequenceEqual(["DropItem"]), "a change counts, and one that throws does not");
        Check(heard.SequenceEqual(["first False 5 Medkit"]), "nobody hears that it happened during the question");
        RunTurns();
        Check(heard.Last() == "after True" && heard.Count == 2, "it is told in the plugin's own turn, as it turned out");
        Expect<InvalidOperationException>(() => late!.Cancel());
        throws.Dispose();

        // The bridge uses the direct listener.
        var direct = new List<string>();
        Decisions.TryListen(DecisionKinds.DropItem | DecisionKinds.Dying);
        Decisions.TrySetJudge(question =>
        {
            direct.Add($"{question.Kind} {question.IsThrown} {question.Subject.IsSet}");
            question.IsThrown = false;
        });
        Check(listenedTo == (int)(DecisionKinds.DropItem | DecisionKinds.Dying), "both are listened for");
        drop = Asked(DecisionKinds.DropItem, item);
        ActionHub.Judge(drop);
        RunTurns();
        Check(direct.SequenceEqual(["DropItem True True"]) && !drop.IsThrown && heard.Last() == "after False",
            "the direct listener gets what the plugins left, and has the last word");
        int before = heard.Count;
        IDisposable refuses = first.Inventory.DroppingItem(e => e.IsAllowed = false, 5);
        second.Inventory.DroppingItem(e => e.IsAllowed = true, -5);
        drop = Asked(DecisionKinds.DropItem, item);
        ActionHub.Judge(drop);
        RunTurns();
        Check(!drop.IsAllowed && direct.Count == 1 && !heard.Skip(before).Any(line => line.StartsWith("after")),
            "what is refused stays refused, and neither the direct listener nor the event after it hears of it");
        refuses.Dispose();

        ActionHub.Judge(Asked(DecisionKinds.ChangeItem, item));
        Check(direct.Count == 1, "the direct listener is only asked about its own kinds");
        Decisions.TrySetJudge(_ => throw new InvalidOperationException());
        drop = Asked(DecisionKinds.DropItem, item);
        ActionHub.Judge(drop);
        Check(drop.IsAllowed && drop.IsThrown, "a direct listener that fails does not undo the plugins");
        Decisions.TrySetJudge(null);
        Decisions.TryListen(DecisionKinds.None);

        TypedActions(first);
        ServerActions(first, RunTurns);
        first.Clear();
        second.Clear();
        ActionHub.Turn();
        Check(listenedTo == 0 && !hasJudge && !ActionHub.NeedsTurn, "nothing is left of plugins that are gone");
        Expect<ObjectDisposedException>(() => first.Player.Dying(static _ => { }));
        WaitingActions(Plugin(), RunTurns);
    }

    static void TypedActions(PluginEventSubscriptions plugin)
    {
        string? cuffed = null, freed = null;
        plugin.Player.Cuffing(e => cuffed = $"{e.PlayerNetId} {e.TargetNetId}");
        plugin.Player.Uncuffing(e => freed = $"{e.TargetNetId}");
        ActionHub.Judge(Asked(DecisionKinds.Cuff, new(9, 0, -1, 0, -1, 1, true, default)));
        Check(cuffed == $"{NetId} 9" && freed is null, "cuffing is not uncuffing");

        plugin.Player.Spawning(e => (e.UsesSpawnPoint, e.Position, e.Rotation) = (false, new(1, 2, 3), 90));
        Question spawn = Asked(DecisionKinds.Action, new(0, 0, (int)RoleTypeId.ClassD, 0, -1, 1, true, default), DecisionActions.Spawn);
        ActionHub.Judge(spawn);
        Check(spawn.Detail == 0 && spawn.Position == new Vector3(1, 2, 3) && spawn.Duration == 90, "a spawn can be moved");
        plugin.Player.Spawning(e => e.Position = new(float.NaN, 0, 0), -1);
        ActionHub.Judge(spawn);
        Check(spawn.Position == new Vector3(1, 2, 3), "a place that is no number does not count");

        LoadoutReceivingEvent? loadout = null;
        plugin.Player.ReceivingLoadout(e => loadout = e);
        ActionHub.Judge(Asked(DecisionKinds.Action, new(0, 0, (int)RoleTypeId.ClassD, 0, -1, 1, true, default), DecisionActions.Loadout, text: "14 0 22:30"));
        Check(loadout!.Items.SequenceEqual([(ItemTypeId)14, (ItemTypeId)0]) && loadout.Ammo.Single() is { Key: (ItemTypeId)22, Value: 30 }, "a loadout is read");

        plugin.Player.Banning(e => (e.Reason, e.Seconds) = ("other", 60));
        Question ban = Asked(DecisionKinds.Action, new(3, 0, 0, 0, -1, 600, true, default), DecisionActions.Ban, text: "why");
        ActionHub.Judge(ban);
        Check(ban.Effect == "other" && ban.Detail == 60, "a ban can be changed");

        ActionHub.SetPlayersForTests(new KnownPlayer(NetId, PlayerId, "Someone", RoleTypeId.Scp173));
        KnownPlayer known = default;
        plugin.Scp.Scp173Snapping(e => e.TryGetPlayer(out known));
        ActionHub.Judge(Asked(DecisionKinds.Action, new(9, 0, -1, 0, -1, 0, false, default), DecisionActions.Scp173Snap));
        Check(known is { Nickname: "Someone", Role: RoleTypeId.Scp173 }, "players are known during a question");
    }

    static Question AskedOfServer(DecisionActions action, int item, int detail, string text, ushort serial = 0) =>
        new(action is DecisionActions.Voice or DecisionActions.VoiceHeard ? DecisionKinds.Voice : DecisionKinds.Action, NetId, default, text,
            new(9, serial, item, 0, -1, detail, detail != 0, default)) { Action = action };

    static void ServerActions(PluginEventSubscriptions plugin, Action runTurns)
    {
        var heard = new List<string>();
        plugin.Server.ExecutingCommand(e =>
        {
            heard.Add($"{e.Place} {e.Name} {string.Join(',', e.Arguments)} {e.Exists}");
            (e.Name, e.Arguments) = ("kick", ["5", "a\u001fb"]);
        });
        Question command = AskedOfServer(DecisionActions.Command, 1, 1, "ban\u001f5\u001fbad");
        ActionHub.Judge(command);
        Check(heard.SequenceEqual(["RemoteAdmin ban 5,bad True"]) && command.Effect == "kick\u001f5\u001fa b", "a command can become another one");

        heard.Clear();
        plugin.Server.ExecutedCommand(e => heard.Add($"{e.Name} {string.Join(',', e.Arguments)} {e.IsSuccess} {e.Answer}"));
        ActionHub.Judge(AskedOfServer(DecisionActions.CommandDone, 0, 1, "ban\u001f5\u001eDone!"));
        runTurns();
        Check(heard.SequenceEqual(["ban 5 True Done!"]), "a command that has run comes with its answer");

        plugin.Communication.SendingAdminChat(e => e.Message += "!");
        Question chat = AskedOfServer(DecisionActions.AdminChat, -1, 0, "hi");
        ActionHub.Judge(chat);
        Check(chat.Effect == "hi!", "the admin chat can be changed");

        const string Ban = "Ann;5@steam;638000000000000000;bad;Bob;637000000000000000";
        plugin.Server.IssuingBan(e => e.Ban = e.Ban with { Reason = "a;b\nc", EndsAt = e.Ban.EndsAt.AddTicks(1) });
        Question ban = AskedOfServer(DecisionActions.BanIssue, 0, 0, Ban);
        ActionHub.Judge(ban);
        Check(ban.Effect == "Ann;5@steam;638000000000000001;a:b c;Bob;637000000000000000", "a ban can be changed and stays one line");

        heard.Clear();
        plugin.Server.UpdatingBan(e => e.Ban = e.Ban with { Reason = "new" });
        plugin.Server.UpdatedBan(e => heard.Add($"{e.IsAddress} {e.OldBan.Reason} {e.Ban.Reason}"));
        ActionHub.Judge(AskedOfServer(DecisionActions.BanUpdate, 1, 0, $"{Ban}\n{Ban}"));
        plugin.Server.RevokedBan(e => heard.Add($"{e.Ban?.Id ?? "none"}"));
        ActionHub.Judge(AskedOfServer(DecisionActions.BanRevoke, 0, 0, ""));
        runTurns();
        Check(heard.SequenceEqual(["True bad new", "none"]), "a ban that replaces another one knows both, and one that is not there is null");

        const string Worth = """{"faction":1,"influence":15.0,"time":-10.0,"send":true,"item":-1,"old_role":-1,"new_role":-1}""";
        heard.Clear();
        plugin.Server.CompletingObjective(e => (e.Faction, e.Influence, e.Seconds, e.IsShown) = (WaveFaction.Insurgency, e.Influence * 2, -3, false));
        plugin.Server.CompletingObjective(e => e.Influence = float.NaN, -1);
        plugin.Server.CompletedObjective(e => heard.Add($"{e.Kind} {e.TargetNetId} {e.Faction} {e.Influence} {e.Seconds} {e.IsShown} {e.Item} {e.OldRole is null}"));
        ActionHub.Judge(AskedOfServer(DecisionActions.Objective, 0, 0, Worth));
        runTurns();
        Check(heard.SequenceEqual(["KillEnemy 9 Insurgency 30 -3 False None True"]), "the reward of an objective can be changed");

        plugin.Server.ChangingInfluence(e => (e.Faction, e.Influence) = (WaveFaction.Insurgency, e.Influence + 1));
        Question influence = AskedOfServer(DecisionActions.Influence, 1, 0, "");
        influence.Duration = 4;
        ActionHub.Judge(influence);
        Check(influence.Changed == 2 && influence.Duration == 5, "influence can go to the other faction");
        plugin.Server.ReachingMilestone(e => e.IsAllowed = (e.Faction, e.Threshold, e.Index) != (WaveFaction.Foundation, 80, 1));
        Question milestone = AskedOfServer(DecisionActions.Milestone, 1, 80, "", 1);
        ActionHub.Judge(milestone);
        Check(!milestone.IsAllowed, "a milestone can be refused");

        IDisposable sending = plugin.Communication.SendingVoice(e => e.Channel = VoiceChannel.Radio);
        ActionHub.Turn();
        Check((listenedTo & (int)DecisionKinds.Voice) != 0, "voices are listened for");
        Question voice = AskedOfServer(DecisionActions.Voice, 1, 0, "AQID");
        ActionHub.Judge(voice);
        Check(voice.Changed == (int)VoiceChannel.Radio && voice.Detail == 0, "nobody asks about listeners");
        IDisposable receiving = plugin.Communication.ReceivingVoice(e =>
        {
            Check(e.Channel is null && e.ListenerNetId == 9 && e.Sound.SequenceEqual(new byte[] { 1, 2, 3 }), "who does not hear it has no channel");
            (e.Channel, e.Sound) = (VoiceChannel.Proximity, [4, 5]);
        });
        ActionHub.Judge(voice);
        Check(voice.Detail == 1, "a plugin asks about listeners");
        Question listener = AskedOfServer(DecisionActions.VoiceHeard, 0, 0, "AQID");
        ActionHub.Judge(listener);
        Check(listener.Changed == 1 && listener.Effect == "BAU=", "a listener can be made to hear it");
        sending.Dispose();
        receiving.Dispose();
        ActionHub.Turn();
        Check((listenedTo & (int)DecisionKinds.Voice) == 0, "voices cost nothing without a plugin for them");
    }

    static void WaitingActions(PluginEventSubscriptions plugin, Action runTurns)
    {
        var told = new List<string>();
        int asked = 0;
        plugin.Facility.InteractingDoor(e =>
        {
            asked++;
            if (e.ObjectNetId == 1) e.Cancel();
            else e.CanOpen = true;
        });
        plugin.Facility.InteractedDoor(e => told.Add($"door {e.ObjectNetId} {e.RequiredPermissions}"));
        plugin.Player.Escaping(e => (e.Scenario, e.NewRole) = (EscapeScenario.Scientist, RoleTypeId.Tutorial));
        heldActions.AddRange([Held(1, DecisionKinds.Door, target: 1), Held(2, DecisionKinds.Door), Held(3, DecisionKinds.Escape, role: 1)]);
        ActionHub.Turn();
        Check(answers.SequenceEqual([(1, false, false, 0, -1), (2, true, true, 0, -1), (3, true, false, 3, (int)RoleTypeId.Tutorial)]),
            "doors and escapes are answered without a direct listener");
        runTurns();
        Check(told.SequenceEqual(["door 7 16"]), "only the door that opens is told");

        answers.Clear();
        asked = 0;
        Decisions.TryListen(DecisionKinds.Door);
        heldActions.AddRange([Held(4, DecisionKinds.Door), Held(5, DecisionKinds.Door, target: 1), Held(6, DecisionKinds.Escape, role: 1)]);
        ActionHub.Turn();
        ActionHub.Turn();
        Check(asked == 2 && answers.Select(answer => answer.Id).SequenceEqual([5, 6]), "what the direct listener wants waits for it, and is asked about once");
        Check(Decisions.TryNext(0, out PendingDecision next) && next is { Id: 4, CanOpen: true } && !Decisions.TryNext(4, out _),
            "the direct listener sees what the plugin allowed");
        Check(Decisions.TryAnswer(4, true) && answers.Last() == (4, true, true, 0, -1), "and its answer keeps the plugin's permission");
        runTurns();
        Check(told.Count == 2, "it is told after the last answer");
        // A new round counts from the start again.
        heldActions.Add(Held(1, DecisionKinds.Door));
        Check(Decisions.TryNext(0, out next) && next.Id == 1 && asked == 3, "ids may start again");
        Decisions.TryAnswer(1, false);
        runTurns();
        Check(told.Count == 2, "nothing is told about what the direct listener refuses");
        Decisions.TryListen(DecisionKinds.None);
        plugin.Clear();
        ActionHub.Turn();
        SlForgeGame.Reset();
    }
}
