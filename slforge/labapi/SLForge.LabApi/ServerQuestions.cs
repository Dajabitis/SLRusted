extern alias sdk;
using System.Text.Json.Nodes;
using CommandSystem;
using InventorySystem.Items;
using LabApi.Events;
using LabApi.Events.Arguments.Interfaces;
using LabApi.Events.Arguments.ObjectiveEvents;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Enums;
using LabApi.Features.Wrappers;
using PlayerRoles;
using RemoteAdmin;
using sdk::SLForge.SDK.World;
using VoiceChat;
using VoiceChat.Networking;

namespace SLForge.LabApi;

/// <summary>Asks the plugins about commands, the admin chat, bans, objectives and voices.</summary>
internal static class ServerQuestions
{
    /// <summary>Between the words of a command.</summary>
    private const char Word = '\u001f';
    /// <summary>Between a command and its answer.</summary>
    private const char Answer = '\u001e';

    public static readonly IHandlers[] Events =
    [
        ServerEvents.CommandExecuting, ServerEvents.CommandExecuted, ServerEvents.SendingAdminChat, ServerEvents.SentAdminChat,
        ServerEvents.BanIssuing, ServerEvents.BanIssued, ServerEvents.BanUpdating, ServerEvents.BanUpdated, ServerEvents.BanRevoking,
        ServerEvents.BanRevoked, ServerEvents.ModifyingFactionInfluence, ServerEvents.AchievingMilestone, ServerEvents.AchievedMilestone,
        ObjectiveEvents.Completing, ObjectiveEvents.Completed, ObjectiveEvents.KillingEnemyCompleting, ObjectiveEvents.KilledEnemyCompleted,
        ObjectiveEvents.EscapingCompleting, ObjectiveEvents.EscapedCompleted, ObjectiveEvents.ActivatingGeneratorCompleting,
        ObjectiveEvents.ActivatedGeneratorCompleted, ObjectiveEvents.DamagingScpCompleting, ObjectiveEvents.DamagedScpCompleted,
        ObjectiveEvents.PickingScpItemCompleting, ObjectiveEvents.PickedScpItemCompleted,
    ];

    public static bool HearsVoices => PlayerEvents.SendingVoiceMessage.IsUsed || PlayerEvents.ReceivingVoiceMessage.IsUsed;

    /// <summary>Null for an action that is not one of these.</summary>
    /// <param name="player">Null for the server.</param>
    public static bool? Judge(Question question, Player? player) => question.Action switch
    {
        DecisionActions.Command => Starts(question, player),
        DecisionActions.CommandDone => Done(question, player),
        DecisionActions.AdminChat => Chats(question, player),
        DecisionActions.BanIssue => Issues(question),
        DecisionActions.BanUpdate => Updates(question),
        DecisionActions.BanRevoke => Revokes(question),
        DecisionActions.Influence => Influences(question),
        DecisionActions.Milestone => Achieves(question.Subject),
        DecisionActions.Objective => player is null || Completes(question, player),
        _ => null,
    };

    private static T Raise<T>(LabEvent<T> labEvent, T args) where T : EventArgs
    {
        labEvent.Invoke(args);
        return args;
    }

    private static CommandSender SenderOf(Player? player) => player is null
        ? new ServerConsoleSender() : new PlayerCommandSender(player.ReferenceHub, player.ReferenceHub.serverRoles.Permissions);

    private static bool Starts(Question question, Player? player)
    {
        if (!ServerEvents.CommandExecuting.IsUsed)
            return true;
        string[] words = question.Effect.Split(Word);
        CommandType type = (CommandType)question.Subject.ItemType;
        ICommand? command = LabCommand.Find(words[0], type);
        bool isFound = question.Subject.IsSet || command is not null;
        command ??= isFound ? new ServerCommand(words[0]) : null;
        CommandExecutingEventArgs args = Raise(ServerEvents.CommandExecuting, new(SenderOf(player), type, isFound, command, words));
        string name = args.Command is { } other && other != command ? other.Command : words[0];
        question.Effect = string.Join(Word, args.Arguments.Prepend(name));
        return args.IsAllowed;
    }

    private static bool Done(Question question, Player? player)
    {
        if (!ServerEvents.CommandExecuted.IsUsed)
            return true;
        int end = question.Effect.IndexOf(Answer);
        string[] words = question.Effect[..end].Split(Word);
        CommandType type = (CommandType)question.Subject.ItemType;
        CommandExecutedEventArgs args = Raise(ServerEvents.CommandExecuted, new(SenderOf(player), type,
            LabCommand.Find(words[0], type) ?? new ServerCommand(words[0]), words, question.Subject.IsSet, question.Effect[(end + 1)..]));
        question.Effect = $"{question.Effect[..end]}{Answer}{args.Response}";
        question.Detail = args.ExecutedSuccessfully ? 1 : 0;
        return true;
    }

    private static bool Chats(Question question, Player? player)
    {
        CommandSender sender = SenderOf(player);
        SendingAdminChatEventArgs args = Raise(ServerEvents.SendingAdminChat, new(sender, question.Effect));
        question.Effect = args.Message ?? string.Empty;
        return PlayerActions.Told(args.IsAllowed, ServerEvents.SentAdminChat, () => new(sender, question.Effect));
    }

    private static bool Issues(Question question)
    {
        if (BanDetails.Read(question.Effect) is not { } ban)
            return true;
        BanIssuingEventArgs args = Raise(ServerEvents.BanIssuing, new((BanHandler.BanType)question.Subject.ItemType, ban));
        (question.Changed, question.Effect) = ((int)args.BanType, $"{args.BanDetails}");
        return PlayerActions.Told(args.IsAllowed, ServerEvents.BanIssued, () => new(args.BanType, args.BanDetails));
    }

    private static bool Updates(Question question)
    {
        string[] lines = question.Effect.Split('\n');
        if (lines.Length != 2 || BanDetails.Read(lines[0]) is not { } ban || BanDetails.Read(lines[1]) is not { } old)
            return true;
        BanUpdatingEventArgs args = Raise(ServerEvents.BanUpdating, new((BanHandler.BanType)question.Subject.ItemType, ban, old));
        (question.Changed, question.Effect) = ((int)args.BanType, $"{args.BanDetails}\n{lines[1]}");
        return PlayerActions.Told(args.IsAllowed, ServerEvents.BanUpdated, () => new(args.BanType, args.BanDetails, old));
    }

    private static bool Revokes(Question question)
    {
        BanHandler.BanType type = (BanHandler.BanType)question.Subject.ItemType;
        BanDetails? ban = BanDetails.Read(question.Effect);
        return PlayerActions.Told(Raise(ServerEvents.BanRevoking, new(type, ban)).IsAllowed, ServerEvents.BanRevoked, () => new(type, ban));
    }

    private static bool Influences(Question question)
    {
        ModifyingFactionInfluenceEventArgs args = Raise(ServerEvents.ModifyingFactionInfluence, new((Faction)question.Subject.ItemType, question.Duration));
        (question.Changed, question.Duration) = ((int)args.Faction, args.Influence);
        return args.IsAllowed;
    }

    private static bool Achieves(QuestionSubject subject)
    {
        (Faction faction, int threshold, int index) = ((Faction)subject.ItemType, subject.Detail, subject.Serial);
        return PlayerActions.Told(Raise(ServerEvents.AchievingMilestone, new(faction, threshold, index)).IsAllowed,
            ServerEvents.AchievedMilestone, () => new(faction, threshold, index));
    }

    /// <summary>The server's <c>ObjectiveIndex</c>.</summary>
    private enum Objective { HumanKill, Escape, Generator, ScpItemPickup, HumanDamage }

    private static bool Completes(Question question, Player player)
    {
        if (JsonNode.Parse(question.Effect) is not JsonObject worth)
            return true;
        Reward reward = new(player, (Faction)worth["faction"]!.GetValue<int>(), worth["influence"]!.GetValue<float>(),
            worth["time"]!.GetValue<float>(), worth["send"]!.GetValue<bool>());
        uint target = question.Subject.NetId;
        RoleTypeId RoleIn(string name) => (RoleTypeId)worth[name]!.GetValue<int>();
        switch ((Objective)question.Subject.ItemType)
        {
            case Objective.HumanKill:
                return Player.Find(target) is not { } killed || Complete(ObjectiveEvents.KillingEnemyCompleting,
                    new(reward, killed), ObjectiveEvents.KilledEnemyCompleted, left => new(left, killed));
            case Objective.HumanDamage:
                return Player.Find(target) is not { } hurt || Complete(ObjectiveEvents.DamagingScpCompleting,
                    new(reward, hurt), ObjectiveEvents.DamagedScpCompleted, left => new(left, hurt));
            case Objective.Escape:
                (RoleTypeId before, RoleTypeId after) = (RoleIn("old_role"), RoleIn("new_role"));
                return Complete(ObjectiveEvents.EscapingCompleting, new(reward, before, after),
                    ObjectiveEvents.EscapedCompleted, left => new(left, before, after));
            case Objective.Generator:
                Generator generator = Generator.Of(target);
                return Complete(ObjectiveEvents.ActivatingGeneratorCompleting, new(reward, generator),
                    ObjectiveEvents.ActivatedGeneratorCompleted, left => new(left, generator));
            default:
                ItemType type = (ItemType)worth["item"]!.GetValue<int>();
                Item? item = player.Items.LastOrDefault(item => item.Type == type);
                return Complete(ObjectiveEvents.PickingScpItemCompleting, new(reward, item),
                    ObjectiveEvents.PickedScpItemCompleted, left => new(left, item));
        }

        bool Complete<TBefore, TAfter>(LabEvent<TBefore> completing, TBefore args, LabEvent<TAfter> completed, Func<Reward, TAfter> then)
            where TBefore : ObjectiveCompletingBaseEventArgs where TAfter : ObjectiveCompletedBaseEventArgs
        {
            if (!Raise(completing, args).IsAllowed)
                return false;
            ObjectiveEvents.Completing.Invoke(args);
            if (!args.IsAllowed)
                return false;
            Reward left = args.Reward;
            worth["faction"] = (int)left.Faction;
            worth["influence"] = left.Influence;
            worth["time"] = left.Time;
            worth["send"] = left.IsShown;
            question.Effect = worth.ToJsonString();
            ServerTurn.Later(() =>
            {
                TAfter told = then(left);
                completed.Invoke(told);
                ObjectiveEvents.Completed.Invoke(told);
            });
            return true;
        }
    }

    /// <summary>A voice that the server is about to send on, or about to send to one listener.</summary>
    public static bool JudgeVoice(Question question, Player speaker)
    {
        QuestionSubject subject = question.Subject;
        byte[] data = Convert.FromBase64String(question.Effect);
        VoiceMessage message = new(speaker.ReferenceHub, (VoiceChatChannel)subject.ItemType, data, data.Length, false);
        if (question.Action == DecisionActions.Voice)
        {
            // Left as it is, as other plugins may want it too.
            if (PlayerEvents.ReceivingVoiceMessage.IsUsed)
                question.Detail = 1;
            if (!PlayerEvents.SendingVoiceMessage.IsUsed)
                return true;
            PlayerSendingVoiceMessageEventArgs sending = Raise(PlayerEvents.SendingVoiceMessage, new(speaker, message));
            Keep(sending.Message);
            return sending.IsAllowed;
        }
        if (Player.Find(subject.NetId) is not { } listener)
            return true;
        PlayerReceivingVoiceMessageEventArgs receiving = Raise(PlayerEvents.ReceivingVoiceMessage, new(listener, message));
        Keep(receiving.Message);
        return receiving.IsAllowed;

        void Keep(in VoiceMessage left)
        {
            question.Changed = (int)left.Channel;
            string sound = Convert.ToBase64String(left.Data, 0, Math.Clamp(left.DataLength, 0, left.Data.Length));
            if (sound != question.Effect)
                question.Effect = sound;
        }
    }
}

/// <summary>A command of the server, of which plugins only see the name.</summary>
internal sealed class ServerCommand(string name) : ICommand
{
    public string Command { get; } = name;
    public string[] Aliases => [];
    public string Description => string.Empty;

    public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response) =>
        throw new NotSupportedException("Use Server.RunCommand to run a command of the server");
}
