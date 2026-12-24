using System.Text.Json;
using SLForge.Benchmarks.Measurement;
using SLForge.Benchmarks.NotRun;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;

namespace SLForge.Benchmarks.Event;

/// <summary>
/// Real standalone NextGen event measurement. Dispatch goes through the public
/// EventBus subscription API and the production ProposalOnlyBeforeDamageBridge.
/// The legacy lane has no supported standalone dispatch boundary, so a legacy
/// request still emits NOT RUN through NotRunHarness; no reflection, host
/// internals or surrogate dispatch is used.
/// </summary>
internal static class EventMeasurement
{
    public static int Run(string[] args, IReadOnlyDictionary<string, string> recordedTypes)
    {
        if (BenchmarkSupport.PeekOption(args, "--lane") != "nextgen")
            return NotRunHarness.Run(args, "event", recordedTypes);

        try
        {
            BenchmarkContext context = BenchmarkSupport.Load(args, "event");
            (Action<int> runBatch, Func<Dictionary<string, object?>> buildChecks) = BuildWorkload(context);
            Sample[] samples = BenchmarkSupport.Measure(
                context.WarmupOps,
                context.MeasuredOps,
                context.BatchOps,
                context.Repetitions,
                runBatch);
            Dictionary<string, object?> checks = buildChecks();

            return BenchmarkSupport.WriteMeasured(
                context,
                samples,
                recordedTypes,
                checks,
                "Real NextGen EventBus dispatch through the public ProposalOnlyBeforeDamageBridge. " +
                "This is a standalone-lane measurement: the scenario pair remains NOT COMPARABLE because " +
                "the legacy managed dispatch loop has no supported standalone public boundary. " +
                "No pair comparison or performance claim is valid from this file alone.");
        }
        catch (BenchmarkConfigurationException error)
        {
            Console.Error.WriteLine($"Configuration error: {error.Message}");
            return 2;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"Benchmark harness failed: {error.Message}");
            return 1;
        }
    }

    private static (Action<int> RunBatch, Func<Dictionary<string, object?>> BuildChecks) BuildWorkload(BenchmarkContext context)
    {
        JsonElement inputs = context.Inputs;
        string category = GetString(context.CaseRoot, "category");
        int handlerCount = GetInputInt(inputs, "handlerCount");
        int payloadBytes = GetInputInt(inputs, "payloadBytes");
        int seed = GetInputInt(inputs, "seed");
        string priorityMix = GetInputString(inputs, "priorityMix");
        bool cancellation = GetInputBool(inputs, "cancellation");
        if (handlerCount <= 0)
            throw new InvalidOperationException($"{context.CaseId}: handlerCount must be positive.");

        string damageType = BuildDamageType(seed, payloadBytes);
        int[] priorities = ParsePriorities(priorityMix, handlerCount);
        long invocations = 0;
        long cancelledEvents = 0;
        long totalDispatches = (long)(context.WarmupOps + context.MeasuredOps) * context.Repetitions;

        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        var victim = new EntityId(seed);
        var attacker = new EntityId(seed + 1L);

        if (category == "subscribe-revoke")
        {
            var owner = new EventOwner("bench-subscribe-revoke", 1);
            SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler = _ => invocations++;

            void RunCycle(int ops)
            {
                for (int index = 0; index < ops; index++)
                {
                    bus.SubscribeBeforeDamage(owner, handler, 0, "bench-subscribe");
                    BeforeDamageProposalResult result = bridge.Propose(
                        victim, attacker, 100d, false, damageType, "bench-subscribe-" + index);
                    Observe(result, cancellation, ref cancelledEvents);
                    bus.RevokeOwner(owner);
                }
            }

            bus.RevokeOwner(owner);
            return (RunCycle, () => Verify(context, invocations, totalDispatches, cancelledEvents,
                expectedSubscriptions: 0, expectedHandlers: 1, subscriptionsAfterRun: bus.SubscriptionCount, ownerRevocations: true));
        }

        if (category is not ("dispatch" or "cancellation"))
            throw new InvalidOperationException(
                $"{context.CaseId}: unsupported event category '{category}' for real measurement.");

        int cancelIndex = -1;
        if (cancellation)
        {
            int highest = priorities.Max();
            cancelIndex = Array.IndexOf(priorities, highest);
        }

        var dispatchOwner = new EventOwner("bench-dispatch", 1);
        for (int index = 0; index < handlerCount; index++)
        {
            int slot = index;
            SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler;
            if (slot == cancelIndex)
            {
                handler = args =>
                {
                    invocations++;
                    args.Cancel("benchmark-cancel");
                };
            }
            else
            {
                handler = _ => invocations++;
            }

            bridge.Register(dispatchOwner, handler, priorities[slot], $"bench-handler-{slot}", "benchmark");
        }

        void RunDispatch(int ops)
        {
            for (int index = 0; index < ops; index++)
            {
                BeforeDamageProposalResult result = bridge.Propose(
                    victim, attacker, 100d, false, damageType, null);
                Observe(result, cancellation, ref cancelledEvents);
            }
        }

        Dictionary<string, object?> BuildChecks()
        {
            Dictionary<string, object?> checks = Verify(
                context,
                invocations,
                totalDispatches * handlerCount,
                cancelledEvents,
                expectedSubscriptions: handlerCount,
                expectedHandlers: handlerCount,
                subscriptionsAfterRun: bus.SubscriptionCount,
                ownerRevocations: false);
            checks["handlerCount"] = handlerCount;
            checks["priorityMix"] = priorityMix;
            checks["payloadBytes"] = payloadBytes;
            checks["payloadEncoding"] = "ASCII damageType filler of the declared payloadBytes length; no game data";
            return checks;
        }

        return (RunDispatch, BuildChecks);
    }

    private static Dictionary<string, object?> Verify(
        BenchmarkContext context,
        long invocations,
        long expectedInvocations,
        long cancelledEvents,
        int expectedSubscriptions,
        int expectedHandlers,
        int subscriptionsAfterRun,
        bool ownerRevocations)
    {
        long expectedDispatches = (long)(context.WarmupOps + context.MeasuredOps) * context.Repetitions;
        if (invocations != expectedInvocations)
            throw new InvalidOperationException(
                $"{context.CaseId}: handler invocation count {invocations} != expected {expectedInvocations}.");
        if (cancelledEvents != (GetInputBool(context.Inputs, "cancellation") ? expectedDispatches : 0L))
            throw new InvalidOperationException(
                $"{context.CaseId}: cancelled event count {cancelledEvents} did not match the fixed input.");
        if (subscriptionsAfterRun != expectedSubscriptions)
            throw new InvalidOperationException(
                $"{context.CaseId}: subscription count after the run was {subscriptionsAfterRun}; expected {expectedSubscriptions}.");

        return new Dictionary<string, object?>
        {
            ["handlerInvocations"] = invocations,
            ["expectedHandlerInvocations"] = expectedInvocations,
            ["cancelledEvents"] = cancelledEvents,
            ["expectedDispatches"] = expectedDispatches,
            ["subscriptionsAfterRun"] = subscriptionsAfterRun,
            ["subscriptionsBeforeRun"] = expectedSubscriptions,
            ["handlersRegistered"] = expectedHandlers,
            ["ownerRevocationPath"] = ownerRevocations
        };
    }

    private static void Observe(BeforeDamageProposalResult result, bool cancellation, ref long cancelledEvents)
    {
        if (!result.Succeeded)
            throw new InvalidOperationException(
                $"Bridge proposal failed: status={result.Status}; error={result.Error}");
        if (cancellation)
        {
            if (!result.Cancelled)
                throw new InvalidOperationException("Bridge proposal was not cancelled while cancellation was requested.");
            cancelledEvents++;
        }
        else if (result.Cancelled)
        {
            throw new InvalidOperationException("Bridge proposal was cancelled while the fixed input forbids cancellation.");
        }
    }

    private static string BuildDamageType(int seed, int payloadBytes)
    {
        string prefix = "bench-" + seed.ToString(System.Globalization.CultureInfo.InvariantCulture) + "-";
        if (prefix.Length >= payloadBytes)
            return prefix;
        return prefix + new string('x', payloadBytes - prefix.Length);
    }

    private static int[] ParsePriorities(string priorityMix, int handlerCount)
    {
        int[] priorities;
        if (priorityMix == "all-0")
        {
            priorities = new int[handlerCount];
        }
        else
        {
            priorities = priorityMix
                .Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                .Select(value => int.Parse(value, System.Globalization.CultureInfo.InvariantCulture))
                .ToArray();
            if (priorities.Length == 0)
                throw new InvalidOperationException("priorityMix must contain at least one priority.");
        }

        int[] result = new int[handlerCount];
        for (int index = 0; index < handlerCount; index++)
            result[index] = priorities[index % priorities.Length];
        return result;
    }

    private static int GetInputInt(JsonElement inputs, string name) =>
        GetRequiredProperty(inputs, name).GetInt32();

    private static bool GetInputBool(JsonElement inputs, string name) =>
        GetRequiredProperty(inputs, name).GetBoolean();

    private static string GetInputString(JsonElement inputs, string name)
    {
        JsonElement value = GetRequiredProperty(inputs, name);
        return value.GetString() ?? throw new InvalidOperationException($"Input '{name}' must be a string.");
    }

    private static string GetString(JsonElement element, string name)
    {
        JsonElement value = GetRequiredProperty(element, name);
        return value.GetString() ?? throw new InvalidOperationException($"Property '{name}' must be a string.");
    }

    private static JsonElement GetRequiredProperty(JsonElement element, string name)
    {
        if (element.ValueKind != JsonValueKind.Object || !element.TryGetProperty(name, out JsonElement value))
            throw new InvalidOperationException($"Missing required JSON property '{name}'.");
        return value;
    }
}
