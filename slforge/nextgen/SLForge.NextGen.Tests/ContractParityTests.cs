using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Static C#/Rust contract-parity and golden checks. These tests read checked-in
/// files; they do not build, generate, or execute the Python validator. The
/// authoritative strict C#↔Rust identity gate remains the Python
/// contract_identity_gate.py invoked by tools/slforge-nextgen/validate_contracts.py
/// (run by validate.ps1 / BUILD-QUEUE Q-01); these checks are a second,
/// dependency-free guard for the implemented damage identities, the resolved
/// dry-fire collision and the golden hashes.
/// </summary>
public sealed class ContractParityTests
{
    private const string ContractPath = "slforge/nextgen/contracts/events.v3.json";
    private const string GoldenPath = "slforge/nextgen/contracts/event-identity.golden.json";
    private const string CSharpGeneratedPath = "slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs";
    private const string RustGeneratedPath = "crates/slforge-nextgen-contracts/src/generated.rs";
    private const string RustLibPath = "crates/slforge-nextgen-contracts/src/lib.rs";

    [Test("ContractParity_SourceDeclaresExactlyTwoImplementedDamageEvents")]
    public void ContractParity_SourceDeclaresExactlyTwoImplementedDamageEvents()
    {
        using var document = JsonDocument.Parse(TestPaths.ReadRequired(ContractPath));
        var root = document.RootElement;

        Assert.Equal(682, root.GetProperty("eventCount").GetInt32(), "schema eventCount is 682");
        Assert.Equal(3, root.GetProperty("schemaVersion").GetInt32(), "schema version is 3");

        var implemented = new List<JsonElement>();
        foreach (var item in root.GetProperty("events").EnumerateArray())
        {
            if (item.GetProperty("implemented").GetBoolean())
            {
                implemented.Add(item);
            }
        }

        Assert.Equal(2, implemented.Count, "exactly the two damage events are implemented in this increment");
        Assert.Equal(682, root.GetProperty("events").GetArrayLength(), "the catalog carries all 682 identities");

        // The serialized number in the contract JSON is a 32-bit registry identity,
        // not an EventKind field in the dedicated native AfterDamage callback payload.
        Assert.Equal(typeof(int), Enum.GetUnderlyingType(typeof(EventKind)), "EventKind uses Int32");
        var allocated = new HashSet<int>();
        foreach (var item in root.GetProperty("events").EnumerateArray())
        {
            var value = item.GetProperty("eventKind");
            if (value.ValueKind == JsonValueKind.Null) continue;
            int id = value.GetInt32();
            Assert.True(allocated.Add(id), $"source allocates EventKind {id} exactly once");
            Assert.True(Enum.IsDefined(typeof(EventKind), id), $"source EventKind {id} is defined");
            var kind = (EventKind)id;
            var descriptor = EventCatalog.GetByEventKind(kind);
            Assert.Equal((EventKind?)kind, descriptor.EventKind, $"kind {id} round-trips through the catalog");
            Assert.Equal(item.GetProperty("id").GetString(), descriptor.Id, $"kind {id} preserves identity");
            Assert.Equal(item.GetProperty("publicName").GetString(), descriptor.PublicName, $"kind {id} preserves name");
        }
        Assert.SequenceEqual(Enumerable.Range(1, 78), allocated.OrderBy(static id => id), "source kinds are exactly 1..78");
        Assert.SequenceEqual(Enumerable.Range(1, 78), Enum.GetValues<EventKind>().Select(static kind => (int)kind),
            "generated enum kinds are exactly 1..78, without duplicate aliases");
        Assert.False(EventCatalog.TryGetByEventKind((EventKind)0, out _), "unallocated zero is rejected");
        Assert.False(EventCatalog.TryGetByEventKind((EventKind)79, out _), "unallocated next value is rejected");

        var before = implemented.Single(e => e.GetProperty("publicName").GetString() == "BeforeDamage");
        var after = implemented.Single(e => e.GetProperty("publicName").GetString() == "AfterDamage");

        Assert.Equal("SLF3.PLAYER.DAMAGE.PRE", before.GetProperty("id").GetString(), "pre identity is the Phase 3 target id");
        Assert.Equal(5, before.GetProperty("eventKind").GetInt32(), "BeforeDamage keeps frozen EventKind 5");
        Assert.Equal("pre", before.GetProperty("phase").GetString(), "BeforeDamage is a pre event");
        Assert.True(before.GetProperty("cancellable").GetBoolean(), "BeforeDamage is cancellable");
        Assert.Equal("BeforeDamageArgs", before.GetProperty("payloadType").GetString(), "pre payload type");
        Assert.Equal("BeforeDamage", before.GetProperty("route").GetString(), "pre route");
        Assert.Equal("Hurting", before.GetProperty("publicMethod").GetString(), "pre legacy public method");

        Assert.Equal("SLF3.PLAYER.DAMAGE.POST", after.GetProperty("id").GetString(), "post identity is the Phase 3 target id");
        Assert.Equal(78, after.GetProperty("eventKind").GetInt32(), "AfterDamage is the additive EventKind 78");
        Assert.Equal("post", after.GetProperty("phase").GetString(), "AfterDamage is a post event");
        Assert.False(after.GetProperty("cancellable").GetBoolean(), "AfterDamage is not cancellable");
        Assert.Equal("AfterDamageArgs", after.GetProperty("payloadType").GetString(), "post payload type");
        Assert.Equal("AfterDamage", after.GetProperty("route").GetString(), "post route");

        foreach (var item in implemented)
        {
            var aliases = item.GetProperty("aliases").EnumerateArray().Select(a => a.GetString()).ToList();
            Assert.NotEmpty(aliases, $"{item.GetProperty("publicName").GetString()} keeps its alias identity");
        }
    }

    [Test("ContractParity_DryFireCollisionHasNeutralResolution")]
    public void ContractParity_DryFireCollisionHasNeutralResolution()
    {
        var canonical = EventCatalog.GetById("SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE");
        var duplicate = EventCatalog.GetById("SLF3.INVENTORY.DRYFIR_WEAPON.PRE");

        Assert.Equal("InventoryDryFiringWeapon", canonical.PublicName, "the source-confirmed LabAPI target keeps the canonical name");
        Assert.Equal("InventoryDryFireWeapon", duplicate.PublicName, "the EXILED duplicate has the neutral D-016 name");
        Assert.Equal("InventoryDryFiringWeaponArgs", canonical.PayloadType, "canonical payload type is unchanged");
        Assert.Equal("InventoryDryFireWeaponArgs", duplicate.PayloadType, "duplicate payload type has the neutral D-016 name");
        Assert.SequenceEqual(new[] { "labapi:PlayerEvents.DryFiringWeapon" }, canonical.Aliases, "canonical source alias is preserved");
        Assert.SequenceEqual(new[] { "exiled:Player.DryfiringWeapon" }, duplicate.Aliases, "duplicate source alias is preserved");
        Assert.Null(canonical.EventKind, "canonical dry-fire target allocates no EventKind");
        Assert.Null(duplicate.EventKind, "duplicate dry-fire target allocates no EventKind");
        Assert.Null(canonical.Route, "canonical dry-fire target allocates no route");
        Assert.Null(duplicate.Route, "duplicate dry-fire target allocates no route");
        Assert.Null(canonical.PublicMethod, "canonical dry-fire target allocates no public method");
        Assert.Null(duplicate.PublicMethod, "duplicate dry-fire target allocates no public method");
        Assert.False(canonical.Implemented, "canonical dry-fire target is not implemented");
        Assert.False(duplicate.Implemented, "duplicate dry-fire target is not implemented");
        Assert.Throws<KeyNotFoundException>(() => EventCatalog.GetByPublicName("InventoryDryfiringWeapon"),
            "the retired raw catalog spelling is not a live public name");
        Assert.Throws<KeyNotFoundException>(() => EventCatalog.GetByPublicName("ExiledInventoryDryFiringWeapon"),
            "the prior source-qualified public name is no longer live");
    }

    [Test("ContractParity_DamagePayloadsCoverTheStage3VerticalSlice")]
    public void ContractParity_DamagePayloadsCoverTheStage3VerticalSlice()
    {
        var before = new BeforeDamageArgs("dmg-correlation-1", new EntityId(42), new EntityId(7), 25d, "bullet");
        Assert.Equal("dmg-correlation-1", before.DamageId, "pre payload correlates back to the native damageId");
        Assert.Equal(42L, before.Victim.Value, "pre payload identifies the victim");
        Assert.Equal(7L, before.Attacker.Value, "pre payload identifies the attacker");
        Assert.Equal(25d, before.OriginalAmount, "pre payload keeps the original amount");
        Assert.Equal(25d, before.Amount, "pre payload starts at the original proposal");
        Assert.Equal("bullet", before.DamageType, "pre payload carries the damage type");
        before.Amount = 18d;
        before.DamageType = "fall";
        Assert.Equal(18d, before.Amount, "pre payload exposes the current proposed amount");
        Assert.Equal("fall", before.DamageType, "pre payload exposes a mutable damage type");
        before.Cancel("blocked");
        Assert.True(before.IsCancelled, "pre payload exposes cancellation state");
        Assert.False(before.IsAllowed, "pre payload canonical allowed view reflects cancellation");
        Assert.Equal("blocked", before.CancelReason, "pre payload preserves the cancel reason");
        before.Cancel("second");
        Assert.Equal("blocked", before.CancelReason, "the first non-empty cancel reason remains sticky");

        var after = new AfterDamageArgs(
            "dmg-correlation-1", new EntityId(42), new EntityId(7), 25d, 18d, "bullet", 3, killed: true);
        Assert.Equal("dmg-correlation-1", after.DamageId, "post payload correlates to the pre payload");
        Assert.Equal(42L, after.Victim.Value, "post payload identifies the victim");
        Assert.Equal(7L, after.Attacker.Value, "post payload identifies the attacker");
        Assert.Equal(25d, after.OriginalAmount, "post payload keeps the original amount");
        Assert.Equal(18d, after.AppliedAmount, "post payload carries the authoritative applied amount");
        Assert.Equal("bullet", after.DamageType, "post payload carries the committed damage type");
        Assert.Equal(3L, after.VictimRevision, "post payload carries the committed victim revision");
        Assert.True(after.Killed, "post payload carries the committed killed flag");
    }

    [Test("ContractParity_CSharpAndRustGeneratedViewsMatchSource")]
    public void ContractParity_CSharpAndRustGeneratedViewsMatchSource()
    {
        var csharp = TestPaths.ReadRequired(CSharpGeneratedPath);
        var rust = TestPaths.ReadRequired(RustGeneratedPath);

        Assert.Contains("public enum EventKind", csharp, "C# view declares EventKind");
        Assert.Contains("BeforeDamage = 5,", csharp, "C# view keeps BeforeDamage = 5");
        Assert.Contains("AfterDamage = 78,", csharp, "C# view allocates AfterDamage = 78");
        Assert.Contains("class BeforeDamageArgs", csharp, "C# view declares the pre payload");
        Assert.Contains("class AfterDamageArgs", csharp, "C# view declares the post payload");
        Assert.Contains("\"SLF3.PLAYER.DAMAGE.PRE\"", csharp, "C# view carries the pre target id");
        Assert.Contains("\"SLF3.PLAYER.DAMAGE.POST\"", csharp, "C# view carries the post target id");

        Assert.Contains("pub enum EventKind", rust, "Rust view declares EventKind");
        Assert.Contains("BeforeDamage = 5,", rust, "Rust view keeps BeforeDamage = 5");
        Assert.Contains("AfterDamage = 78,", rust, "Rust view allocates AfterDamage = 78");
        Assert.Contains("SLF3.PLAYER.DAMAGE.PRE", rust, "Rust view carries the pre target id");
        Assert.Contains("SLF3.PLAYER.DAMAGE.POST", rust, "Rust view carries the post target id");
        Assert.Contains("BeforeDamageArgs", rust, "Rust view names the pre payload");
        Assert.Contains("AfterDamageArgs", rust, "Rust view names the post payload");

        // Both generated views must agree on every implemented identity.
        using var document = JsonDocument.Parse(TestPaths.ReadRequired(ContractPath));
        foreach (var item in document.RootElement.GetProperty("events").EnumerateArray())
        {
            if (!item.GetProperty("implemented").GetBoolean())
            {
                continue;
            }

            var id = item.GetProperty("id").GetString()!;
            Assert.Contains(id, csharp, $"C# view contains implemented id {id}");
            Assert.Contains(id, rust, $"Rust view contains implemented id {id}");
        }
    }

    [Test("ContractParity_GoldenHashesMatchCheckedInFiles")]
    public void ContractParity_GoldenHashesMatchCheckedInFiles()
    {
        using var golden = JsonDocument.Parse(TestPaths.ReadRequired(GoldenPath));
        var hashes = golden.RootElement.GetProperty("hashes");

        Assert.Equal(golden.RootElement.GetProperty("eventCount").GetInt32(), 682, "golden records 682 events");
        Assert.Equal(2, golden.RootElement.GetProperty("counts").GetProperty("implemented").GetInt32(),
            "golden records exactly two implemented events");

        Assert.Equal(hashes.GetProperty("contract").GetString(), Sha256OfText(TestPaths.ReadRequired(ContractPath)),
            "golden.contract matches events.v3.json");
        Assert.Equal(hashes.GetProperty("csharp").GetString(), Sha256OfText(TestPaths.ReadRequired(CSharpGeneratedPath)),
            "golden.csharp matches the generated C# view");
        Assert.Equal(hashes.GetProperty("rustGenerated").GetString(), Sha256OfText(TestPaths.ReadRequired(RustGeneratedPath)),
            "golden.rustGenerated matches the generated Rust view");
        Assert.Equal(hashes.GetProperty("rustLib").GetString(), Sha256OfText(TestPaths.ReadRequired(RustLibPath)),
            "golden.rustLib matches the Rust contracts lib.rs");

        var goldenImplemented = golden.RootElement.GetProperty("implemented").EnumerateArray()
            .Select(e => e.GetProperty("publicName").GetString())
            .OrderBy(n => n, StringComparer.Ordinal)
            .ToList();
        Assert.SequenceEqual(new[] { "AfterDamage", "BeforeDamage" }, goldenImplemented,
            "golden implemented list is the damage pre/post pair");
    }

    [Test("ContractParity_GeneratedCatalogLookupsAgree")]
    public void ContractParity_GeneratedCatalogLookupsAgree()
    {
        Assert.Equal(682, EventCatalog.Count, "generated catalog count");
        Assert.Equal(2, EventCatalog.Implemented.Count, "generated catalog marks two implemented events");

        var pre = EventCatalog.GetByPublicName("BeforeDamage");
        var post = EventCatalog.GetByPublicName("AfterDamage");
        Assert.Equal("SLF3.PLAYER.DAMAGE.PRE", pre.Id, "pre id");
        Assert.Equal("SLF3.PLAYER.DAMAGE.POST", post.Id, "post id");
        Assert.Equal(EventKind.BeforeDamage, pre.EventKind, "pre allocated kind");
        Assert.Equal(EventKind.AfterDamage, post.EventKind, "post allocated kind");
        Assert.Equal(78, (int)EventKind.AfterDamage, "AfterDamage enum value is 78");
        Assert.True(pre.Cancellable, "pre is cancellable");
        Assert.False(post.Cancellable, "post is not cancellable");
        Assert.Equal("BeforeDamageArgs", pre.PayloadType, "pre payload type");
        Assert.Equal("AfterDamageArgs", post.PayloadType, "post payload type");

        Assert.Equal("BeforeDamage", EventCatalog.Resolve("Hurting").PublicName, "alias Hurting resolves to the pre identity");
        Assert.Equal("AfterDamage", EventCatalog.Resolve("PlayerHurt").PublicName, "alias PlayerHurt resolves to the post identity");
        Assert.Equal("BeforeDamage", EventCatalog.Resolve("slforge:PlayerSubscriptions.Hurting").PublicName,
            "legacy SLForge alias resolves to the pre identity");
        Assert.Equal("AfterDamage", EventCatalog.Resolve("labapi:PlayerEvents.Hurt").PublicName,
            "LabAPI alias resolves to the post identity");
        Assert.Same(post, EventCatalog.GetByEventKind(EventKind.AfterDamage), "kind 78 lookup returns the post identity");
        Assert.Same(pre, EventCatalog.GetByRoute("BeforeDamage"), "route lookup returns the pre identity");

        // The catalog must stay append-only: every frozen SLForge value 1..77 is present.
        for (var value = 1; value <= 77; value++)
        {
            Assert.True(Enum.IsDefined(typeof(EventKind), value),
                $"frozen existing EventKind value {value} remains allocated");
        }
    }

    [Test("ContractParity_RustRuntimeTestsArePresentAndNotIgnored")]
    public void ContractParity_RustRuntimeTestsArePresentAndNotIgnored()
    {
        var testsRoot = Path.Combine(TestPaths.RepoRoot, "crates", "slforge-nextgen-runtime", "tests");
        Assert.True(Directory.Exists(testsRoot),
            "Rust runtime tests directory exists (documented mirror tests are the other half of parity)");

        var files = Directory.GetFiles(testsRoot, "*.rs", SearchOption.AllDirectories);
        Assert.NotEmpty(files, "Rust runtime tests exist");

        var combined = string.Join("\n", files.Select(File.ReadAllText));
        Assert.Contains("#[test]", combined, "Rust runtime tests contain real #[test] cases");
        Assert.False(combined.Contains("#[ignore]", StringComparison.Ordinal),
            "Rust runtime tests do not ignore critical cases");

        var expectedTokens = new[]
        {
            "veto", "stale", "revision", "immutable", "rollback", "isolation", "deterministic"
        };

        foreach (var token in expectedTokens)
        {
            Assert.Contains(token, combined.ToLowerInvariant(),
                $"Rust parity tests cover '{token}' semantics");
        }
    }

    private static string Sha256OfText(string text)
    {
        // The golden hashes are written by generate_contracts.py from LF text. A
        // Windows checkout with core.autocrlf=true returns CRLF from ReadAllText;
        // normalise so the same commit hashes identically on every platform.
        var normalized = text.Replace("\r\n", "\n", StringComparison.Ordinal).Replace('\r', '\n');
        var bytes = Encoding.UTF8.GetBytes(normalized);
        return Convert.ToHexString(SHA256.HashData(bytes)).ToLowerInvariant();
    }
}
