using System.Globalization;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// C# counterpart of the language-neutral differential fixtures under
/// <c>tools/slforge-nextgen/differential/fixtures</c>. Every fixture is parsed from
/// disk and executed against the real <see cref="EventBus"/> and
/// <see cref="DamagePipeline"/> with the deterministic test-only
/// <see cref="FakeDamageWorld"/>. The same fixture is executed by the Rust runner, so
/// a mismatch means the two implementations disagree on observable behaviour.
/// </summary>
/// <remarks>
/// <para>
/// The fixtures are the oracle. This test never generates expectations from the
/// implementation under test, never edits fixtures, and compares only the documented
/// observable fields: outcome/status/error code, the exact error-detail map, handler
/// and fault traces (including sequence numbers), and the final world state and call
/// counters. Human-readable error messages and exception objects are intentionally
/// not compared.
/// </para>
/// <para>
/// Known out-of-scope cases are documented in the differential README (D1, D2, D8):
/// owner-thread enforcement, reentrancy, post-dispatch truncation and dispatch-time
/// revocation are not expressible as portable fixtures. Those remain covered by the
/// dedicated runtime test suites instead.
/// </para>
/// <para>
/// The test requires the source tree because it locates the fixture directory via
/// <see cref="TestPaths"/>; running the test assembly from outside a checkout fails
/// with an explicit message instead of silently skipping every fixture.
/// </para>
/// </remarks>
public sealed class DifferentialFixtureTests
{
    private const string FixtureRelativeDirectory = "tools/slforge-nextgen/differential/fixtures";

    private static readonly string[] AlwaysRequiredOutcomeFields =
    {
        "damageId",
        "originalAmount",
        "appliedAmount",
        "killed",
        "committed",
        "wasCancelled",
        "cancelReason",
        "expectedRevision",
        "revision",
        "roundEpoch",
        "postDispatchTruncated",
    };

    private static readonly string[] TracePrefixes = { "before.", "after.", "fault." };

    [Test("Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture")]
    public void EveryFixtureMatchesTheCanonicalExpectation()
    {
        string directory = Path.Combine(TestPaths.RepoRoot, "tools", "slforge-nextgen", "differential", "fixtures");
        if (!Directory.Exists(directory))
        {
            throw new InvalidOperationException(
                $"Differential fixture directory is missing: {directory}. The C# counterpart requires the " +
                "checked-out fixture set; it does not skip when fixtures are absent.");
        }

        string[] files = Directory.GetFiles(directory, "*.fixture");
        Array.Sort(files, StringComparer.Ordinal);
        Assert.True(files.Length > 0, $"at least one differential fixture exists under {FixtureRelativeDirectory}");

        var failures = new List<string>();
        foreach (string file in files)
        {
            try
            {
                RunFixture(file);
            }
            catch (Exception error)
            {
                failures.Add($"{Path.GetFileNameWithoutExtension(file)}: {error.Message}");
            }
        }

        if (failures.Count > 0)
        {
            throw new AssertionException(
                $"Differential mismatch in {failures.Count}/{files.Length} C# fixture run(s):{Environment.NewLine} - " +
                string.Join($"{Environment.NewLine} - ", failures));
        }
    }

    private static void RunFixture(string path)
    {
        Fixture fixture = ParseFixture(path);
        Assert.Equal(Path.GetFileNameWithoutExtension(path), fixture.Id, "scenario.id matches the fixture file name");

        var world = new FakeDamageWorld();
        if (fixture.WorldExists)
        {
            world.Seed(
                fixture.WorldVictim,
                health: fixture.WorldHealth,
                generation: fixture.WorldGeneration,
                revision: fixture.WorldRevision,
                roundEpoch: fixture.WorldRoundEpoch,
                alive: fixture.WorldAlive);
        }

        world.BeforeApply = BuildHook(fixture, world);

        var bus = new EventBus();
        var owners = new Dictionary<string, EventOwner>(StringComparer.Ordinal);
        var subscriptions = new List<EventSubscription>();
        var captures = new CaptureState();

        foreach (HandlerSpec spec in fixture.Handlers)
        {
            string ownerKey = OwnerKey(spec.PluginId, spec.Generation);
            if (!owners.TryGetValue(ownerKey, out EventOwner? owner))
            {
                owner = new EventOwner(spec.PluginId, spec.Generation);
                owners.Add(ownerKey, owner);
            }

            if (spec.IsAfter)
            {
                HandlerSpec captured = spec;
                subscriptions.Add(bus.SubscribeAfterDamage(
                    owner,
                    (_, args) => RunAfterActions(captured, args, captures),
                    spec.Priority,
                    spec.HandlerName));
            }
            else
            {
                HandlerSpec captured = spec;
                subscriptions.Add(bus.SubscribeBeforeDamage(
                    owner,
                    (_, args) => RunBeforeActions(captured, args, fixture, world),
                    spec.Priority,
                    spec.HandlerName));
            }
        }

        foreach (int revoked in fixture.RevokedSubscriptions)
        {
            Assert.True(
                revoked >= 1 && revoked <= subscriptions.Count,
                $"revokeSubscription {revoked} refers to a listed handler (1..{subscriptions.Count})");
            subscriptions[revoked - 1].Dispose();
        }

        foreach (string ownerDescription in fixture.DeactivatedOwners)
        {
            int separator = ownerDescription.LastIndexOf(':');
            if (separator <= 0 || separator == ownerDescription.Length - 1)
            {
                throw new InvalidDataException($"deactivateOwner must be 'pluginId:generation', got '{ownerDescription}'");
            }

            string pluginId = ownerDescription[..separator];
            long generation = long.Parse(
                ownerDescription[(separator + 1)..], NumberStyles.Integer, CultureInfo.InvariantCulture);
            Assert.True(
                owners.TryGetValue(OwnerKey(pluginId, generation), out EventOwner? owner),
                $"deactivateOwner '{ownerDescription}' refers to a listed handler owner");
            owner!.Deactivate();
        }

        var pipeline = new DamagePipeline(bus, world);
        OperationOutcome<DamageOutcome> outcome = pipeline.ApplyDamage(BuildRequest(fixture));

        AssertOutcome(fixture, outcome, world, captures);
    }

    private static void AssertOutcome(
        Fixture fixture,
        OperationOutcome<DamageOutcome> outcome,
        FakeDamageWorld world,
        CaptureState captures)
    {
        Dictionary<string, string> expected = fixture.Expected;

        ValidateExpectedKeys(fixture);

        bool expectedSuccess = ParseBool(Require(expected, "isSuccess"), "isSuccess");
        Assert.Equal(expectedSuccess, outcome.IsSuccess, "isSuccess");
        Assert.Equal(Require(expected, "status"), outcome.Status.ToString(), "status");
        Assert.NotNull(outcome.Value, "the pipeline reports a damage outcome value for every status");

        if (expectedSuccess)
        {
            Assert.Null(outcome.Error, "a successful outcome must not carry an error");
        }
        else
        {
            Assert.NotNull(outcome.Error, "a failed outcome must carry a typed error");
            Assert.Equal(
                Require(expected, "errorCode"),
                outcome.Error!.Code.ToString(),
                "errorCode");
        }

        DamageOutcome value = outcome.Value!;

        ExpectString(expected, "damageId", value.DamageId, "outcome");
        ExpectString(expected, "damageType", value.DamageType, "outcome");
        ExpectDouble(expected, "originalAmount", value.OriginalAmount, "outcome");
        ExpectDouble(expected, "appliedAmount", value.AppliedAmount, "outcome");
        ExpectBool(expected, "killed", value.Killed, "outcome");
        ExpectBool(expected, "committed", value.Committed, "outcome");
        ExpectBool(expected, "wasCancelled", value.WasCancelled, "outcome");
        ExpectString(expected, "cancelReason", value.CancelReason, "outcome");
        ExpectLong(expected, "expectedRevision", value.ExpectedRevision.Value, "outcome");
        ExpectLong(expected, "revision", value.Revision.Value, "outcome");
        ExpectLong(expected, "roundEpoch", value.RoundEpoch, "outcome");
        ExpectBool(expected, "postDispatchTruncated", value.PostDispatchTruncated, "outcome");

        AssertErrorDetails(fixture, outcome.Error);

        AssertTraces(
            "before",
            value.BeforeHandlers.Select(InvocationTrace),
            expected);
        AssertTraces(
            "after",
            value.AfterHandlers.Select(InvocationTrace),
            expected);
        AssertTraces(
            "fault",
            value.Faults.Select(FaultTrace),
            expected);

        AssertWorld(fixture, world, value);
        AssertPost(fixture, captures);
    }

    private static void ValidateExpectedKeys(Fixture fixture)
    {
        foreach (string key in fixture.Expected.Keys)
        {
            bool known = key is "status" or "isSuccess" or "errorCode" or "damageType"
                || Array.IndexOf(AlwaysRequiredOutcomeFields, key) >= 0
                || key.StartsWith("errorDetail.", StringComparison.Ordinal)
                || key.StartsWith("world.", StringComparison.Ordinal)
                || key.StartsWith("post.", StringComparison.Ordinal)
                || TracePrefixes.Any(prefix => key.StartsWith(prefix, StringComparison.Ordinal));
            if (!known)
            {
                throw new InvalidDataException($"[expected] contains an unsupported key '{key}'");
            }
        }

        // Post-event assertions are opt-in per fixture, but the capture count is
        // the anchor for all of them: it distinguishes "no event" from "the last
        // snapshot" and must be present whenever any other post.* field is used.
        bool anyPostField = fixture.Expected.Keys.Any(key => key.StartsWith("post.", StringComparison.Ordinal));
        if (anyPostField && !fixture.Expected.ContainsKey("post.count"))
        {
            throw new InvalidDataException("[expected] uses post.* fields without the required post.count anchor");
        }

        foreach (string required in AlwaysRequiredOutcomeFields)
        {
            Require(fixture.Expected, required);
        }

        if (fixture.Expected.TryGetValue("isSuccess", out string? success) &&
            success == "false" && !fixture.Expected.ContainsKey("errorCode"))
        {
            throw new InvalidDataException("a failed fixture must state [expected] errorCode");
        }
    }

    private static void AssertErrorDetails(Fixture fixture, OperationError? error)
    {
        var expectedDetails = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (KeyValuePair<string, string> pair in fixture.Expected)
        {
            if (pair.Key.StartsWith("errorDetail.", StringComparison.Ordinal))
            {
                expectedDetails[pair.Key["errorDetail.".Length..]] = pair.Value;
            }
        }

        IReadOnlyDictionary<string, string> actualDetails =
            error?.Details ?? new Dictionary<string, string>(StringComparer.Ordinal);

        var differences = new List<string>();
        foreach (string key in expectedDetails.Keys.OrderBy(k => k, StringComparer.Ordinal))
        {
            if (!actualDetails.TryGetValue(key, out string? actual))
            {
                differences.Add($"missing '{key}' (expected '{expectedDetails[key]}')");
            }
            else if (!string.Equals(expectedDetails[key], actual, StringComparison.Ordinal))
            {
                differences.Add($"'{key}' expected '{expectedDetails[key]}' but was '{actual}'");
            }
        }

        foreach (string key in actualDetails.Keys.OrderBy(k => k, StringComparer.Ordinal))
        {
            if (!expectedDetails.ContainsKey(key))
            {
                differences.Add($"unexpected '{key}' = '{actualDetails[key]}'");
            }
        }

        Assert.True(
            differences.Count == 0,
            "the error-detail map must match exactly: " + string.Join("; ", differences));
    }

    private static void AssertTraces(
        string kind,
        IEnumerable<string> actualTraces,
        Dictionary<string, string> expected)
    {
        string prefix = kind + ".";
        var expectedEntries = expected
            .Where(pair => pair.Key.StartsWith(prefix, StringComparison.Ordinal))
            .Select(pair => new
            {
                Index = int.Parse(pair.Key[prefix.Length..], NumberStyles.Integer, CultureInfo.InvariantCulture),
                Text = pair.Value,
            })
            .OrderBy(entry => entry.Index)
            .ToList();

        for (int i = 0; i < expectedEntries.Count; i++)
        {
            Assert.True(
                expectedEntries[i].Index == i + 1,
                $"{kind} trace indices must be contiguous from 1; found {string.Join(",", expectedEntries.Select(e => e.Index))}");
        }

        List<string> actual = actualTraces.ToList();
        Assert.Equal(expectedEntries.Count, actual.Count, $"{kind} trace count");
        for (int i = 0; i < actual.Count; i++)
        {
            Assert.Equal(
                expectedEntries[i].Text,
                actual[i],
                $"{kind}.{i + 1} identity string (kind|plugin|generation|priority|sequence|handlerName[|outcome])");
        }
    }

    private static void AssertWorld(Fixture fixture, FakeDamageWorld world, DamageOutcome value)
    {
        Dictionary<string, string> expected = fixture.Expected;
        bool present = world.Contains(fixture.WorldVictim);

        if (expected.TryGetValue("world.exists", out string? exists))
        {
            Assert.Equal(ParseBool(exists, "world.exists"), present, "world.exists");
        }

        if (present)
        {
            ExpectDouble(expected, "world.health", world.HealthOf(fixture.WorldVictim), "world");
            ExpectLong(expected, "world.revision", world.RevisionOf(fixture.WorldVictim).Value, "world");
            ExpectBool(expected, "world.alive", world.IsAlive(fixture.WorldVictim), "world");
            ExpectLong(expected, "world.roundEpoch", world.RoundEpochOf(fixture.WorldVictim), "world");
            ExpectLong(expected, "world.generation", world.GenerationOf(fixture.WorldVictim), "world");
        }
        else
        {
            foreach (string key in new[] { "world.health", "world.revision", "world.alive", "world.roundEpoch", "world.generation" })
            {
                Assert.False(
                    expected.ContainsKey(key),
                    $"fixture expects {key} but the world entity does not exist");
            }
        }

        ExpectInt(expected, "world.readCalls", world.ReadCount, "world");
        ExpectInt(expected, "world.applyCalls", world.ApplyAttempts, "world");
        ExpectInt(expected, "world.committedCount", value.Committed ? 1 : 0, "world");

        foreach (string key in expected.Keys)
        {
            if (key.StartsWith("world.", StringComparison.Ordinal) &&
                key is not "world.exists" and not "world.health" and not "world.revision" and
                    not "world.alive" and not "world.roundEpoch" and not "world.generation" and
                    not "world.readCalls" and not "world.applyCalls" and not "world.committedCount")
            {
                throw new InvalidDataException($"[expected] contains an unsupported world field '{key}'");
            }
        }
    }

    private static void AssertPost(Fixture fixture, CaptureState captures)
    {
        Dictionary<string, string> expected = fixture.Expected;
        if (!expected.TryGetValue("post.count", out string? rawCount))
        {
            return;
        }

        int expectedCount = (int)ParseLong(rawCount, "post.count");
        if (expectedCount < 0)
        {
            throw new InvalidDataException("post.count must not be negative");
        }

        string[] knownPostFields =
        {
            "post.count", "post.damageId", "post.victim", "post.attacker", "post.originalAmount",
            "post.appliedAmount", "post.damageType", "post.victimRevision", "post.killed",
        };
        foreach (string key in expected.Keys)
        {
            if (key.StartsWith("post.", StringComparison.Ordinal) && Array.IndexOf(knownPostFields, key) < 0)
            {
                throw new InvalidDataException($"[expected] contains an unsupported post field '{key}'");
            }
        }

        Assert.Equal(expectedCount, captures.Count, "post.count (capture invocations of the after handler)");
        if (expectedCount == 0)
        {
            foreach (string key in expected.Keys)
            {
                if (key.StartsWith("post.", StringComparison.Ordinal) && key != "post.count")
                {
                    throw new InvalidDataException(
                        $"'{key}' is set but post.count is 0; a fixture with no post event lists only post.count");
                }
            }

            return;
        }

        AfterDamageArgs snapshot = captures.Last
            ?? throw new AssertionException("post.count is non-zero but no AfterDamage snapshot was captured");

        ExpectString(expected, "post.damageId", snapshot.DamageId, "post");
        ExpectLong(expected, "post.victim", snapshot.Victim.Value, "post");
        ExpectLong(expected, "post.attacker", snapshot.Attacker.Value, "post");
        ExpectDouble(expected, "post.originalAmount", snapshot.OriginalAmount, "post");
        ExpectDouble(expected, "post.appliedAmount", snapshot.AppliedAmount, "post");
        ExpectString(expected, "post.damageType", snapshot.DamageType, "post");
        ExpectLong(expected, "post.victimRevision", snapshot.VictimRevision, "post");
        ExpectBool(expected, "post.killed", snapshot.Killed, "post");
    }

    private static Action? BuildHook(Fixture fixture, FakeDamageWorld world)
    {
        return fixture.Hook switch
        {
            "" or "none" => null,
            "bumpRevision" => () => world.BumpRevisionExternally(fixture.WorldVictim),
            "advanceRound" => () => world.SetRoundEpoch(
                fixture.WorldVictim, world.RoundEpochOf(fixture.WorldVictim) + 1),
            "killVictim" => () => world.Kill(fixture.WorldVictim),
            "advanceGeneration" => () => world.SetGeneration(
                fixture.WorldVictim, world.GenerationOf(fixture.WorldVictim) + 1),
            _ => throw new InvalidDataException($"unknown [hook] beforeApply value '{fixture.Hook}'"),
        };
    }

    private static void RunAfterActions(HandlerSpec spec, AfterDamageArgs args, CaptureState captures)
    {
        if (spec.Actions.Length == 0 || spec.Actions == "none")
        {
            return;
        }

        foreach (string rawAction in spec.Actions.Split(';'))
        {
            string action = rawAction.Trim();
            if (action.Length == 0)
            {
                continue;
            }

            switch (action)
            {
                case "none":
                    break;
                case "capture":
                    captures.Record(args);
                    break;
                case "panic":
                    throw new InvalidOperationException("fixture post-handler panic");
                default:
                    throw new InvalidDataException(
                        $"post-handler '{spec.HandlerName ?? "<unnamed>"}' has an unsupported action '{action}'");
            }
        }
    }

    private static void RunBeforeActions(
        HandlerSpec spec,
        BeforeDamageArgs args,
        Fixture fixture,
        FakeDamageWorld world)
    {
        if (spec.Actions.Length == 0 || spec.Actions == "none")
        {
            return;
        }

        foreach (string rawAction in spec.Actions.Split(';'))
        {
            string action = rawAction.Trim();
            if (action.Length == 0)
            {
                continue;
            }

            int colon = action.IndexOf(':');
            string verb = colon < 0 ? action : action[..colon];
            string operand = colon < 0 ? string.Empty : action[(colon + 1)..];

            switch (verb)
            {
                case "none":
                    break;
                case "setAmount":
                    args.Amount = double.Parse(operand, NumberStyles.Float, CultureInfo.InvariantCulture);
                    break;
                case "setType":
                    args.DamageType = operand;
                    break;
                case "cancel":
                    args.Cancel(colon < 0 ? null : operand);
                    break;
                case "allow":
                    args.IsAllowed = true;
                    break;
                case "deny":
                    args.IsAllowed = false;
                    break;
                case "panic":
                    throw new InvalidOperationException("fixture pre-handler panic");
                case "advanceRound":
                    world.SetRoundEpoch(fixture.WorldVictim, world.RoundEpochOf(fixture.WorldVictim) + 1);
                    break;
                case "bumpRevision":
                    world.BumpRevisionExternally(fixture.WorldVictim);
                    break;
                case "killVictim":
                    world.Kill(fixture.WorldVictim);
                    break;
                default:
                    throw new InvalidDataException(
                        $"handler '{spec.HandlerName ?? "<unnamed>"}' has an unsupported action '{action}'");
            }
        }
    }

    private static DamageRequest BuildRequest(Fixture fixture) => new()
    {
        DamageId = string.IsNullOrEmpty(fixture.DamageId) ? null : fixture.DamageId,
        Attacker = fixture.Attacker,
        Victim = fixture.RequestVictim,
        VictimGeneration = fixture.RequestGeneration,
        Amount = fixture.Amount,
        DamageType = fixture.DamageType ?? "generic",
        ExpectedRevision = fixture.ExpectedRevision is null ? null : new Revision(fixture.ExpectedRevision.Value),
        ExpectedRoundEpoch = fixture.ExpectedRoundEpoch,
    };

    private static string OwnerKey(string pluginId, long generation) =>
        pluginId + "\u0000" + generation.ToString(CultureInfo.InvariantCulture);

    private static string InvocationTrace(HandlerInvocation invocation) =>
        $"{KindToken(invocation.Kind)}|{invocation.PluginId}|" +
        $"{invocation.Generation.ToString(CultureInfo.InvariantCulture)}|{invocation.Priority.ToString(CultureInfo.InvariantCulture)}|" +
        $"{invocation.Sequence.ToString(CultureInfo.InvariantCulture)}|{invocation.HandlerName ?? "-"}|{invocation.Outcome}";

    private static string FaultTrace(EventFault fault) =>
        $"{KindToken(fault.Kind)}|{fault.PluginId}|" +
        $"{fault.Generation.ToString(CultureInfo.InvariantCulture)}|{fault.Priority.ToString(CultureInfo.InvariantCulture)}|" +
        $"{fault.Sequence.ToString(CultureInfo.InvariantCulture)}|{fault.HandlerName ?? "-"}";

    private static string KindToken(EventKind kind) => kind switch
    {
        EventKind.BeforeDamage => "before",
        EventKind.AfterDamage => "after",
        _ => throw new InvalidDataException($"fixture traces do not support EventKind.{kind}"),
    };

    private static Fixture ParseFixture(string path)
    {
        var fixture = new Fixture();
        string section = string.Empty;

        foreach (string rawLine in File.ReadAllLines(path))
        {
            string line = rawLine.Trim();
            if (line.Length == 0 || line.StartsWith('#'))
            {
                continue;
            }

            if (line.StartsWith('[') && line.EndsWith(']'))
            {
                section = line[1..^1];
                continue;
            }

            int equals = line.IndexOf('=');
            if (equals < 0)
            {
                throw new InvalidDataException($"{path}: expected 'key = value', got '{line}'");
            }

            string key = line[..equals].Trim();
            string value = line[(equals + 1)..].Trim();

            switch (section)
            {
                case "scenario":
                    if (key == "id")
                    {
                        fixture.Id = value;
                    }
                    else if (key != "description")
                    {
                        throw new InvalidDataException($"{path}: unsupported [scenario] key '{key}'");
                    }

                    break;

                case "world":
                    switch (key)
                    {
                        case "exists": fixture.WorldExists = ParseBool(value, "world.exists"); break;
                        case "victim": fixture.WorldVictim = new EntityId(ParseLong(value, "world.victim")); break;
                        case "generation": fixture.WorldGeneration = ParseLong(value, "world.generation"); break;
                        case "revision": fixture.WorldRevision = ParseLong(value, "world.revision"); break;
                        case "health": fixture.WorldHealth = ParseDouble(value, "world.health"); break;
                        case "alive": fixture.WorldAlive = ParseBool(value, "world.alive"); break;
                        case "roundEpoch": fixture.WorldRoundEpoch = ParseLong(value, "world.roundEpoch"); break;
                        default: throw new InvalidDataException($"{path}: unsupported [world] key '{key}'");
                    }

                    break;

                case "request":
                    switch (key)
                    {
                        case "damageId": fixture.DamageId = value.Length == 0 ? null : value; break;
                        case "attacker": fixture.Attacker = new EntityId(ParseLong(value, "request.attacker")); break;
                        case "victim": fixture.RequestVictim = new EntityId(ParseLong(value, "request.victim")); break;
                        case "generation": fixture.RequestGeneration = ParseLong(value, "request.generation"); break;
                        case "amount": fixture.Amount = ParseDouble(value, "request.amount"); break;
                        case "damageType": fixture.DamageType = value.Length == 0 ? null : value; break;
                        case "expectedRevision": fixture.ExpectedRevision = ParseLong(value, "request.expectedRevision"); break;
                        case "expectedRoundEpoch": fixture.ExpectedRoundEpoch = ParseLong(value, "request.expectedRoundEpoch"); break;
                        default: throw new InvalidDataException($"{path}: unsupported [request] key '{key}'");
                    }

                    break;

                case "hook":
                    if (key != "beforeApply")
                    {
                        throw new InvalidDataException($"{path}: unsupported [hook] key '{key}'");
                    }

                    fixture.Hook = value;
                    break;

                case "revocations":
                    if (key == "revokeSubscription")
                    {
                        fixture.RevokedSubscriptions.Add((int)ParseLong(value, "revokeSubscription"));
                    }
                    else if (key == "deactivateOwner")
                    {
                        fixture.DeactivatedOwners.Add(value);
                    }
                    else
                    {
                        throw new InvalidDataException($"{path}: unsupported [revocations] key '{key}'");
                    }

                    break;

                case "handlers":
                {
                    int index = (int)ParseLong(key, "handlers index");
                    if (index != fixture.Handlers.Count + 1)
                    {
                        throw new InvalidDataException(
                            $"{path}: handler indices must be contiguous from 1; expected {fixture.Handlers.Count + 1}, got {index}");
                    }

                    string[] parts = value.Split('|').Select(part => part.Trim()).ToArray();
                    if (parts.Length != 6)
                    {
                        throw new InvalidDataException(
                            $"{path}: handler {index} must be 'before|after | plugin | generation | priority | name | actions'");
                    }

                    bool isAfter = parts[0] switch
                    {
                        "before" => false,
                        "after" => true,
                        _ => throw new InvalidDataException($"{path}: handler {index} phase must be before or after"),
                    };

                    fixture.Handlers.Add(new HandlerSpec(
                        isAfter,
                        parts[1],
                        ParseLong(parts[2], $"handler {index} generation"),
                        (int)ParseLong(parts[3], $"handler {index} priority"),
                        parts[4].Length == 0 ? null : parts[4],
                        parts[5]));
                    break;
                }

                case "expected":
                    fixture.Expected[key] = value;
                    break;

                default:
                    throw new InvalidDataException($"{path}: content outside a known section ('{line}')");
            }
        }

        if (string.IsNullOrEmpty(fixture.Id))
        {
            throw new InvalidDataException($"{path}: [scenario] id is required");
        }

        return fixture;
    }

    private static string Require(Dictionary<string, string> expected, string key)
    {
        if (!expected.TryGetValue(key, out string? value))
        {
            throw new InvalidDataException($"fixture is missing [expected] {key}");
        }

        return value;
    }

    private static void ExpectString(
        Dictionary<string, string> expected,
        string key,
        string? actual,
        string where)
    {
        if (!expected.TryGetValue(key, out string? raw))
        {
            return;
        }

        string? wanted = raw == "-" ? null : raw;
        Assert.Equal(wanted, actual, $"{where}.{key}");
    }

    private static void ExpectDouble(
        Dictionary<string, string> expected,
        string key,
        double actual,
        string where,
        bool skip = false)
    {
        if (skip || !expected.TryGetValue(key, out string? raw))
        {
            return;
        }

        Assert.Equal(ParseDouble(raw, $"{where}.{key}"), actual, $"{where}.{key}");
    }

    private static void ExpectLong(
        Dictionary<string, string> expected,
        string key,
        long actual,
        string where,
        bool skip = false)
    {
        if (skip || !expected.TryGetValue(key, out string? raw))
        {
            return;
        }

        Assert.Equal(ParseLong(raw, $"{where}.{key}"), actual, $"{where}.{key}");
    }

    private static void ExpectInt(Dictionary<string, string> expected, string key, int actual, string where)
    {
        if (!expected.TryGetValue(key, out string? raw))
        {
            return;
        }

        Assert.Equal(ParseLong(raw, $"{where}.{key}"), actual, $"{where}.{key}");
    }

    private static void ExpectBool(Dictionary<string, string> expected, string key, bool actual, string where, bool skip = false)
    {
        if (skip || !expected.TryGetValue(key, out string? raw))
        {
            return;
        }

        Assert.Equal(ParseBool(raw, $"{where}.{key}"), actual, $"{where}.{key}");
    }

    private static bool ParseBool(string value, string label) => value switch
    {
        "true" => true,
        "false" => false,
        _ => throw new InvalidDataException($"{label} must be true or false, got '{value}'"),
    };

    private static long ParseLong(string value, string label)
    {
        if (!long.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out long parsed))
        {
            throw new InvalidDataException($"{label} must be an integer, got '{value}'");
        }

        return parsed;
    }

    private static double ParseDouble(string value, string label)
    {
        if (!double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out double parsed))
        {
            throw new InvalidDataException($"{label} must be a number, got '{value}'");
        }

        return parsed;
    }

    private sealed class Fixture
    {
        public string Id { get; set; } = string.Empty;
        public bool WorldExists { get; set; } = true;
        public EntityId WorldVictim { get; set; }
        public long WorldGeneration { get; set; }
        public long WorldRevision { get; set; }
        public long WorldRoundEpoch { get; set; }
        public double WorldHealth { get; set; }
        public bool WorldAlive { get; set; } = true;
        public string? DamageId { get; set; }
        public EntityId Attacker { get; set; }
        public EntityId RequestVictim { get; set; }
        public long RequestGeneration { get; set; }
        public double Amount { get; set; }
        public string? DamageType { get; set; }
        public long? ExpectedRevision { get; set; }
        public long? ExpectedRoundEpoch { get; set; }
        public string Hook { get; set; } = "none";
        public List<HandlerSpec> Handlers { get; } = new();
        public List<int> RevokedSubscriptions { get; } = new();
        public List<string> DeactivatedOwners { get; } = new();
        public Dictionary<string, string> Expected { get; } = new(StringComparer.Ordinal);
    }

    private sealed record HandlerSpec(
        bool IsAfter,
        string PluginId,
        long Generation,
        int Priority,
        string? HandlerName,
        string Actions);

    private sealed class CaptureState
    {
        public int Count { get; private set; }

        public AfterDamageArgs? Last { get; private set; }

        public void Record(AfterDamageArgs args)
        {
            Count++;
            Last = args;
        }
    }
}
