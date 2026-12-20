# Direct item-use API vs optional migration adapter

This is an experimental new-major SDK, not a released contract. The first
trial at a0b74b37 exposed both spellings over the same generation-owned
channels. The direct ItemUse and Reload views are now the SDK default on this
branch. The estimates below describe the earlier choice; the implemented
source checkpoints and their limits are recorded at the end.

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

## Implemented ownership and dispatch

One `PluginEventSubscriptions` owns one generation. It creates all 82 typed
channels in retirement order. ItemUse and Reload receive their four and
three typed channels from that owner; their public methods subscribe on the
existing instances, never create, publish or retire channels. Creation order
is observable: a synchronous interest callback can inspect the next channel
before it retires. Do not batch those notifications.

- `4b15a3f0`: 62 former capturing callbacks share the generation's existing
  interest notifier. Healed and the seven grouped phases already used it.
  The delegate reads the current observer on each notification. Exactly 70
  channel registrations notify; twelve remain silent.
- `2000a24d`: one private creation path records the ordered channel
  references. Clear iterates these references instead of maintaining a
  second root list and two separate family lists by hand. Comparing the old
  and new source by channel name, payload, notification mode and position
  matched all 82 entries, including the two ConnectionEvent channels and
  three PlayerEvent channels. The EventChannel<T> body did not change.
- `6601f4d4`: the ordinary SDK delivery path now accesses the actual typed
  channel. This removes 75 Has forwarders, their 75 Dispatch partners, and
  two forwarding properties for aggregate family interest. Four staged
  dispatches and kind-selected player lifecycle handling stay separate.
  Reversing the mapping reproduces the previous Plugin.cs, including its
  Host-facing members, exception callbacks and arguments.

For example, PlayerHealed previously needed a private channel *and* matching
HasHealedSubscribers/DispatchHealed wrappers inside the subscription scope,
as well as Plugin's ingress. Now its subscription, interest query and ingress
all select PlayerHealedChannel. New ordinary events no longer need a
handwritten retirement entry or an inner dispatch/interest pair. The event's
payload, public subscription and actual ingress still need explicit design;
this change does not remove Rust registration or native adaptation.

The two ownership/dispatch commits remove 54 and 272 production lines
respectively. The first adds a list of references at generation construction;
its backing storage may grow. Neither adds a per-event lookup, reflection
or new work to EventChannel<T>. No allocation, throughput or latency result
is claimed. Plugin.cs still contains 77 cached exception delegates; the
SCP-914 outcome, firearm ADS and SCP-049 conversion reporters instead use
capturing lambdas at the call site. Include a normal notification and one
of those three in future allocation measurements.

The existing SLFORGE_EVENT_CLEANUP_ONLY selector now enumerates the public
root and phase registration surfaces (75 + 7), checks retirement, rejects
stale registrations and preserves a neighboring generation. The full harness
also distinguishes opened/closed delivery and independent interest for the
shared ConnectionEvent payload. These are prepared sources, **not executed
tests**. The staged InFlight change and optional Host test overlay are separate.

## Shared subscriber diagnostics (source-only)

On `ff06fad4`, `Plugin` allocated and retained 77 error-reporting delegates per instance. Three further routes constructed a capturing delegate at each managed dispatch. The ordinary route now passes an explicit `(Plugin, eventName)` value to one noncapturing SDK reporter. The name is diagnostic text, never an event lookup key. Route selection remains statically typed, so two events using the same payload cannot collide through this change. Logger lookup and formatting still occur only when reporting an error, using the current plugin ID.

A static comparison matched all 75 affected SDK call sites by entry method, payload parameter, channel and exact log label. The loop retains the old snapshot, order, reentrancy, catch and finally; the four staged operations and the player-kind router retain their existing specialized reporters. There are now five per-instance reporter fields, with no change to public registration, ownership or the Host-facing Has/Dispatch entries. The two production files lose 140 physical lines relative to the prior commit. No throughput or allocation result follows from these counts.

`SLFORGE_SUBSCRIBER_DIAGNOSTICS_ONLY=1` selects four prepared assertions: continued delivery around throwing/nested handlers, exact per-owner/per-event errors, and warm allocation checks with zero and one subscriber for the three formerly allocating paths. The controlled allocation scope excludes event construction, registration and logging. The fixture has not been compiled or run; the standalone InFlight fix remains separate.
