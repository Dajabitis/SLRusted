namespace SLForge.SDK.Events;

/// <summary>
/// Shares the server's one listener among all plugins. Those with <see cref="ActionHooks{T}"/> are asked first, then
/// the one that uses <see cref="Decisions"/> itself. Except for <see cref="Changed"/> only for the server's thread.
/// </summary>
internal static class ActionHub
{
    /// <summary>What waits for an answer. The server asks about the rest at once.</summary>
    private const DecisionKinds Waiting = DecisionKinds.Door | DecisionKinds.Locker | DecisionKinds.Generator
        | DecisionKinds.WarheadButton | DecisionKinds.Escape | DecisionKinds.Coin | DecisionKinds.UseItem;

    private const DecisionKinds Access = DecisionKinds.Door | DecisionKinds.Locker | DecisionKinds.Generator | DecisionKinds.WarheadButton;

    private static readonly object gate = new();
    private static volatile PluginActions[] plugins = [];
    private static volatile bool isDirty;

    private static DecisionKinds direct;
    private static Action<Question>? directJudge;
    private static DecisionKinds told;
    private static bool judges;

    /// <summary>What plugins have been asked about and somebody else has not answered yet.</summary>
    private static Dictionary<int, (PendingDecision Pending, Question Question)> asked = [];
    private static Dictionary<uint, KnownPlayer> players = [];

    private static DecisionKinds Hooked => plugins.Aggregate(DecisionKinds.None, (kinds, plugin) => kinds | plugin.Wanted);

    /// <summary>Whether <see cref="Turn"/> has something to do.</summary>
    internal static bool NeedsTurn => isDirty || plugins.Length != 0;

    internal static bool TryGetKnown(uint netId, out KnownPlayer player) => players.TryGetValue(netId, out player);

    internal static void Changed(PluginActions plugin)
    {
        lock (gate)
        {
            bool isKnown = plugins.Contains(plugin);
            if (plugin.Wanted != DecisionKinds.None && !isKnown) plugins = [.. plugins, plugin];
            else if (plugin.Wanted == DecisionKinds.None && isKnown) plugins = [.. plugins.Where(known => known != plugin)];
        }
        isDirty = true;
    }

    /// <summary>Once a tick, while the game can be used.</summary>
    internal static void Turn()
    {
        if (!SlForgeGame.HasGameplayApiV1) return;
        if (isDirty)
        {
            isDirty = false;
            if (!Listen()) isDirty = true;
        }
        DecisionKinds hooked = Hooked;
        if (hooked == DecisionKinds.None)
        {
            players = [];
            return;
        }
        if (SlForgeGame.HasPlayerApiV1) LookAtPlayers();
        if ((hooked & Waiting) != 0) AskWaiting(hooked);
    }

    private static bool Listen()
    {
        DecisionKinds all = Hooked | direct;
        bool needsJudge = all != DecisionKinds.None || directJudge is not null;
        if (needsJudge != judges)
        {
            if (!Decisions.SetServerJudge(needsJudge ? Judge : null)) return false;
            judges = needsJudge;
        }
        if (all == told) return true;
        if (!SlForgeGame.DecisionsListen((int)all)) return false;
        // The server lets everything go on that has been waiting.
        asked.Clear();
        told = all;
        return true;
    }

    private static void LookAtPlayers()
    {
        Dictionary<uint, KnownPlayer> now = [];
        foreach (Player player in Players.List.Concat(Players.Dummies))
        {
            // Someone may leave in between, and a name comes only after the login.
            try
            {
                string name = players.TryGetValue(player.NetId, out KnownPlayer known) && known.Nickname.Length != 0
                    ? known.Nickname : player.Nickname;
                now[player.NetId] = new(player.NetId, player.PlayerId, name, player.RoleType);
            }
            catch (GameEntityUnavailableException) { }
        }
        players = now;
    }

    internal static void SetPlayersForTests(params KnownPlayer[] known) => players = known.ToDictionary(player => player.NetId);

    /// <summary>Asks the plugins about what waits, and answers unless the direct listener does.</summary>
    private static void AskWaiting(DecisionKinds hooked)
    {
        Dictionary<int, (PendingDecision Pending, Question Question)> still = [];
        for (int last = 0; Decisions.TryNextOfAll(last, out PendingDecision pending); last = pending.Id)
        {
            if ((pending.Kind & hooked & Waiting) == 0) continue;
            // A new round counts from the start again.
            if (asked.TryGetValue(pending.Id, out var known) && IsSame(known.Pending, pending))
            {
                still[pending.Id] = known;
                continue;
            }
            Question question = QuestionOf(pending);
            Ask(question);
            if (!question.IsAllowed || (pending.CanOpen && question.Detail == 0 && (pending.Kind & Access) != 0))
                Decisions.AnswerServer(pending.Id, false);
            else if ((pending.Kind & direct) != 0)
                still[pending.Id] = (pending, question);
            else
                Answer(pending, question);
        }
        asked = still;
    }

    private static bool IsSame(in PendingDecision a, in PendingDecision b) =>
        (a.Kind, a.PlayerNetId, a.TargetNetId) == (b.Kind, b.PlayerNetId, b.TargetNetId);

    internal static Question QuestionOf(in PendingDecision pending)
    {
        QuestionSubject subject = pending.Kind switch
        {
            DecisionKinds.Escape => new(0, 0, pending.EscapeRole, 0, pending.Role, pending.EscapeScenario, pending.EscapeScenario != 0, default),
            DecisionKinds.Coin or DecisionKinds.UseItem => new(0, pending.ItemSerial, pending.ItemType, 0, -1, 0, false, default),
            _ => new(pending.TargetNetId, 0, -1, 0, -1, pending.CanOpen ? 1 : 0, pending.CanOpen, default),
        };
        return new(pending.Kind, pending.PlayerNetId, default, "", subject) { Pending = pending };
    }

    private static void Answer(in PendingDecision pending, Question question)
    {
        bool isDone = pending.Kind == DecisionKinds.Escape
            ? question.Detail != 0 && Decisions.AnswerServer(pending.Id, true, false, question.Detail, question.NewRole)
            : Decisions.AnswerServer(pending.Id, true, question.Detail != 0 && !pending.CanOpen);
        if (!isDone)
            Decisions.AnswerServer(pending.Id, false);
        else if ((pending.Kind & Access) == 0 || question.Detail != 0)
            Tell(question);
    }

    /// <summary>The next one for the direct listener, as the plugins have left it.</summary>
    internal static bool TryNextForDirect(int after, out PendingDecision pending)
    {
        DecisionKinds hooked = Hooked & Waiting;
        if (after == 0 && hooked != 0) AskWaiting(hooked);
        while (Decisions.TryNextOfAll(after, out pending))
        {
            after = pending.Id;
            if ((pending.Kind & direct) == 0) continue;
            if (asked.TryGetValue(pending.Id, out var known))
                pending = pending.Kind == DecisionKinds.Escape
                    ? pending with { EscapeScenario = known.Question.Detail, EscapeRole = known.Question.NewRole }
                    : pending with { CanOpen = pending.CanOpen || known.Question.Detail != 0 };
            return true;
        }
        pending = default;
        return false;
    }

    internal static bool AnswerForDirect(int id, bool allow, bool grant, int scenario, int role)
    {
        if (!asked.Remove(id, out var known))
            return Decisions.AnswerServer(id, allow, grant, scenario, role);
        (PendingDecision pending, Question question) = known;
        bool isEscape = pending.Kind == DecisionKinds.Escape;
        bool isGranted = (pending.Kind & Access) != 0 && !pending.CanOpen && (grant || question.Detail != 0);
        if (!Decisions.AnswerServer(id, allow, isGranted, scenario, role))
        {
            asked[id] = known;
            return false;
        }
        if (!allow || ((pending.Kind & Access) != 0 && !pending.CanOpen && !isGranted)) return true;
        if (isEscape) (question.Detail, question.NewRole) = (scenario, role);
        Tell(question);
        return true;
    }

    internal static bool ListenDirect(DecisionKinds kinds)
    {
        direct = kinds;
        if (Listen()) return true;
        isDirty = true;
        return false;
    }

    internal static bool SetDirectJudge(Action<Question>? judge)
    {
        directJudge = judge;
        if (Listen()) return true;
        isDirty = true;
        return false;
    }

    internal static void Judge(Question question)
    {
        Ask(question);
        if (question.IsAllowed && directJudge is { } judge && (question.Kind & direct) != 0)
        {
            Question left = question.Again();
            // One that fails has no say, as if it had not been asked.
            try
            {
                judge(left);
                question.State = left.State;
            }
            catch (Exception) { }
        }
        if (question.IsAllowed) Tell(question);
    }

    private static void Ask(Question question)
    {
        foreach (PluginActions plugin in plugins)
            plugin.Ask(question);
    }

    private static void Tell(Question question)
    {
        PluginActions[] all = plugins;
        if (all.Length == 0) return;
        // Everyone hears how it has turned out.
        Question settled = question.Again();
        foreach (PluginActions plugin in all)
            plugin.Tell(settled);
    }
}
