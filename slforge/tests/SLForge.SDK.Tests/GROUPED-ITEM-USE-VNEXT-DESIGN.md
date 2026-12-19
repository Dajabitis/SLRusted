# Direct item-use API vs optional migration adapter

Scope: source design only. a0b74b37 remains the concrete SDK experiment: the
existing IPluginEvents legacy spelling and the experimental optional facet use
the same generation-owned channels. Do not treat this note as integration,
binary-compatibility or runtime evidence.

## New SDK default

Expose ItemUse directly on the new-major IPluginEvents surface. A plugin uses
Events.ItemUse.Completed(OnCompleted); no cast, feature interface or reflection
is required for item-use-capable providers. Keep strongly typed methods for the
four semantically different phases. Keep the existing EventChannel implementation
as the sole registration, dispatch, token and drain owner. A view or adapter
must not allocate its own channel, retain handler delegates or escape generation
retirement. Preserve each phase's interest and the group OR; no public
arbitrary Publish/Subscribe-by-name, ABI slot assumptions or new generic bus.

Move the four historical names outside the default surface. For source
migration, an optional SLForge.Compatibility.LegacyEvents namespace/package
can expose SDK extension methods forwarding once to events.ItemUse. It must not
ship by default and must not hold handlers, proxy plugin generations, negotiate
ABI or duplicate activation. This helps code that is rebuilt with the explicit
import. It does NOT repair binaries already compiled to call the old interface
slots, or guarantee compatibility for custom implementations of IPluginEvents.
Keep those on the old SDK/host contract or rebuild and accept them separately.

## Cost and scope

The concrete optional-facet prototype adds 44 SDK lines: PluginEvents loses
eight lines and the explicit facet/group introduces 52. For a new-major
default surface, an inspection estimate removes 12 physical lines of old
interface methods/docs, 12 of forwarding bodies, and seven of the optional
interface declaration/separator; it adds about three lines for the direct
ItemUse contract. That means approximately +16 SDK physical lines versus
17fb1ea4, or -28 compared with the dual spelling prototype. These are source
estimates before changing code; no runtime allocation or throughput claim.
A separately opted-in adapter would add roughly 15–20 physical source lines
to that package, not the SDK.

Nine pre-prototype managed call sites use the named methods: PublicContent (two),
MedkitPulse (three), MedkitRefill (one), CustomItemsFixture (one), and SDK test
Program (two). The prototype adds one deliberate legacy call in its test.
The SDK test that maps EventKind.ToString() to IPluginEvents.GetMethod() must
be revised to check the four grouped names explicitly, without weakening it
for other events. Existing manager/FFI methods named ItemUseStarted/etc. are
ingress adapters, not these public subscriptions; renaming them saves no
registration work. Other programs may also implement/rely on the old
interface; repository-wide uses are not proof about external consumers.

Do not remove the two layers of leaf Has/Dispatch forwarding just to hit a
line target. The concrete Host currently consumes those SDK helpers and has
separate interest/legacy-override predicates. A later intentional SDK-Host
boundary redesign can use one typed internal ItemUse view to call the same
four leaves directly. First remove forwarding only if its replacement preserves
leaf gates, callback/error order, priorities, and generation-owned disposal,
and demonstrably removes more call-site complexity than it creates.

## Keep the proofs separate

Retain a prototype compatibility fixture showing old and optional spellings
share one channel and one generation. For a direct-default SDK, add or keep a
typed direct-only fixture for priority/ties, error isolation, cross-phase and
ordinary-event isolation, token disposal, aggregate interest, generation clear,
and refusal to subscribe through a stale saved facet. Compile source migration
against an explicitly imported adapter in a separate fixture. Old compiled
plugin compatibility, native ABI and real Host registration remain separate
checks, not inferences from the two C# spellings. No build or test run here.
