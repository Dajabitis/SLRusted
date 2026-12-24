using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void EventKindSubscriptionContractTests()
    {
        // The frozen typed SDK subscriptions cover 1..77. D-017 adds only
        // AfterDamage = 78, registered through the separate NextGen surface.
        const int typedEventKindCount = 77;
        var eventKindValues = Enum.GetValues<EventKind>();
        var typedEventKindValues = eventKindValues.Take(typedEventKindCount).ToArray();
        var namesAndIds = string.Join("\n", typedEventKindValues.Select(static kind =>
            ((int)kind).ToString(System.Globalization.CultureInfo.InvariantCulture) + ":" + kind));
        var signature = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(
            System.Text.Encoding.UTF8.GetBytes(namesAndIds)));
        Check(signature == "D909D9E1F6BA1305581AD9FEF027A136DA9BC82C79910CC2F10F2A5CFA344221",
            $"stable EventKind 1..77 name-to-number mapping changed: {signature}");
        Check(eventKindValues.Length == typedEventKindCount + 1
            && (int)EventKind.AfterDamage == 78 && eventKindValues[^1] == EventKind.AfterDamage
            && eventKindValues.Select((kind, index) => (int)kind == index + 1).All(static ok => ok),
            "event kind registry preserves the sole D-017 append, AfterDamage = 78");
        foreach (var kind in typedEventKindValues)
        {
            var payload = kind switch
            {
                EventKind.PlayerAdded or EventKind.PlayerJoined or EventKind.PlayerLeaving => typeof(PlayerEvent),
                EventKind.ConnectionOpened or EventKind.ConnectionClosed => typeof(ConnectionEvent),
                _ => typeof(IPluginEvents).Assembly.GetType($"SLForge.SDK.Events.{kind}Event"),
            };
            var isDecision = kind is EventKind.BeforeDamage or EventKind.BeforeRoleChange
                or EventKind.ConnectionOpening or EventKind.BeforeCustomEffectApplied;
            Check(payload is not null && (payload.GetMethod("Cancel", Type.EmptyTypes)?.ReturnType == typeof(void)) == isDecision,
                $"{kind} preserves its numbered decision/notification distinction");
        }
        var missing = typedEventKindValues.Where(static kind => !HasTypedSubscription(kind)).ToArray();
        Check(typedEventKindValues.Length == typedEventKindCount && missing.Length == 0,
            $"typed SDK event registry complete; missing or changed subscriptions: {string.Join(", ", missing)}");

        var contract = typeof(IPluginEvents);
        Check(contract.Assembly.GetType("SLForge.SDK.Events.AfterDamageEvent") is null
            && contract.GetMethods().All(static method => method.Name != nameof(EventKind.AfterDamage))
            && contract.GetProperties().All(static group => group.PropertyType.GetMethods()
                .All(static method => method.Name != nameof(EventKind.AfterDamage))),
            "D-017 AfterDamage remains a NextGen-only post notification, not a legacy typed SDK subscription");
        var implementation = typeof(PluginEventSubscriptions);
        Check(contract.GetMethods().All(static method => method.IsAbstract),
            "typed SDK subscriptions and group getters are declarations, not default fallbacks");
        Check(implementation.GetInterfaceMap(contract).TargetMethods.All(method => method.DeclaringType == implementation),
            "the SDK subscription provider implements the complete interface");

        (string Name, Type Payload)[] unnumbered =
        [
            ("Scp914ItemOutcome", typeof(Scp914ItemOutcomeEvent)),
            ("FirearmAdsChanged", typeof(FirearmAdsChangedEvent)),
            ("Scp049ResurrectionCompleted", typeof(Scp049ResurrectionCompletedEvent)),
            ("WaitingForPlayersEntered", typeof(WaitingForPlayersEnteredEvent)),
            ("AudioLogPlaybackStarted", typeof(AudioLogPlaybackStartedEvent)),
        ];
        Check(unnumbered.All(static entry => HasDomainSubscription(entry.Name, entry.Payload)),
            "all unnumbered routes have exactly one typed domain subscription");
        Check(unnumbered.All(static item => !Enum.TryParse<EventKind>(item.Name, out _)
            && item.Payload.GetMethod("Cancel", Type.EmptyTypes) is null),
            "versioned notifications remain unnumbered and informational");
        Check(!HasDomainSubscription("ConnectionOpened", typeof(ConnectionOpeningEvent)) &&
              !HasDomainSubscription("ReloadStarted", typeof(ItemUseStartedEvent)),
            "a known method name is insufficient when the callback payload changes");
    }

    private static bool HasTypedSubscription(EventKind kind)
    {
        var payload = kind switch
        {
            EventKind.PlayerAdded or EventKind.PlayerJoined or EventKind.PlayerLeaving => typeof(PlayerEvent),
            EventKind.ConnectionOpened or EventKind.ConnectionClosed => typeof(ConnectionEvent),
            _ => typeof(IPluginEvents).Assembly.GetType($"SLForge.SDK.Events.{kind}Event"),
        };
        return payload is not null && HasDomainSubscription(kind.ToString(), payload);
    }

    private static bool HasDomainSubscription(string name, Type payload)
    {
        string member = name switch
        {
            "PlayerAdded" => "Added", "PlayerJoined" => "JoinedSnapshot", "PlayerLeaving" => "Leaving",
            "PlayerDied" => "Died", "PlayerHealed" => "Healed", "PlayerEscaped" => "Escaped",
            "PlayerTeleported" => "Teleported", "PlayerHandcuffed" => "Handcuffed",
            "PlayerHandcuffsRemoved" => "HandcuffsRemoved", "BeforeDamage" => "Hurting",
            "BeforeRoleChange" => "ChangingRole", _ => name,
        };
        return typeof(IPluginEvents).GetProperties().Count(group =>
            HasSubscriptionSignature(group.PropertyType, member, payload)) == 1;
    }

    private static bool HasSubscriptionSignature(Type surface, string memberName, Type payload)
    {
        var members = surface.GetMethods().Where(method => method.Name == memberName).ToArray();
        if (members.Length != 1) return false;
        var member = members[0];
        if (member.DeclaringType != surface || member.IsStatic || member.IsGenericMethod || member.ReturnType != typeof(IDisposable))
            return false;

        var parameters = member.GetParameters();
        return parameters.Length == 2 && parameters[0].ParameterType == typeof(Action<>).MakeGenericType(payload)
            && parameters[0] is { Name: "handler", IsOptional: false }
            && parameters[1].ParameterType == typeof(int)
            && parameters[1] is { Name: "priority", IsOptional: true, HasDefaultValue: true, DefaultValue: 0 };
    }
}
