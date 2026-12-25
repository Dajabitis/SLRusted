# Partial ordinary PB2 contracts

Run the offline `tools/schema-extract` executable with
`--ordinary-contracts <exact PB2 Dedicated Managed> <fresh directory>/ordinary-contracts.json`.
This mode opens only Northwood.SCPSL, Assembly-CSharp, Mirror and Unity core assemblies as data. It requires a matched set
of build-27538155 Windows/Linux hashes, uses no resolver, does not execute game code, never
starts a server and never opens a Central/authentication module. It cannot emit schema.json.

The class family manifest is in OrdinaryRoomContracts.cs. It includes the selected ordinary room behaviours and their declared parents. Only observed types were admitted; e.g. mapgen locker placement names alone do not prove their attached network class. UnityEngine.Color is qualified as a sequential r/g/b/a float structure and by the actual registered WriteColor method calling WriteBlittable<Color>. The exporter does not infer a per-object authored default from a class constructor or claim every attached component is present. For raw per-object state, join the world evidence separately.

The partial contract is nested under `contracts`; it is not a full runtime input. Doors and
generators are consumed in crates/sl-game/src/map.rs; decontamination in session/decontamination.rs;
canvas visibility/removal in displaykit.rs. Declared class hierarchy, SyncVar bits, the one
gameplay RPC registration, selected writer registrations and straight-line generated writer
steps come from the selected metadata. Unknown forms in this scope fail before output. This
does not certify every game's message, SyncObject, or custom serializer, native gameplay or client.

For the reproducible cross-input test:
`python tools/schema-extract/test_ordinary_contracts.py --extractor <absolute built schema-extract.dll> --linux-managed <dir> --windows-managed <dir> --scratch-root <private writable dir>`.
The test uses temporary inputs, validates source hashes and equal payloads, and rejects mixed
platforms, overwrite and the production filename. It does not need a stock game process.

The second group covers the nested map seed, respawn influence, radio status and flashlight state.
Nested metadata names use CLR "+" for message IDs and keys, not Cecil "/".
Generated enum writers are followed to their actual registered primitive writer. Flashlight and
radio have custom registrations. The latter dispatches to an instance method mixing an enum
written as SByte, a direct NetworkWriter.WriteByte call, and a UInt32 writer.
These two bodies belong in custom_writer_evidence, not in generated_writers.
The output is source/metadata evidence, not a packet capture or a server/client integration test.

The next cohort includes workstation, laboratory machine, candy bowl, and landline apparatus
type declarations. No phone call contents, player, live instance, or voice data is read. The
decontamination announcement enum and the rotation Vector2 message use the same qualified
registry, generated enum writer and sequential-layout paths as the earlier cohort. The Unity
value writer check verifies the registered method name, typed WriteBlittable<T> call and the
pinned Unity type's public instance field layout; it does not assert a live movement result.

The fifth cohort adds 18 room types including locker inheritance, emergency releases,
warhead panels, Tesla and intercom declarations. It binds the Tesla trigger enum and
Double writer. The helicopter spawner and legacy scripts remain outside this contract.

Wave 6 adds RoundStart, TeslaGateController, decontamination, two distributor
classes and the elevator spawn handler hierarchy. It uses the declared status enum.

Wave 7 checks the three SyncList registrations on ServerConfigSynchronizer in
constructor order. Only type declarations and writer instructions are used.
The AmmoLimit serializer narrows the item enum to a byte before writing the UInt16
limit. No operator data, list contents or active server settings are read.

Wave 8 binds the round summary, last human tracker and warhead declarations.
The warhead writer is conditional. The two scenario bytes are present only when
StartTime is nonzero. The nullable vector dispatch and conditional writer evidence
remain separate from linear generated steps.

Wave 9 adds pickup and projectile inheritance, the byte sync list and six RPCs.
The pickup serializer and physics segment dispatch are checked separately from
generated field sequences. These checks cover serialization declarations only.

Wave 10 covers the elevator family, additional locker types, hazards and toys.
Sync collections are validated in constructor order against declared generic types
and registered element writers. Quaternion and Vector3 use the pinned Unity layouts.

Wave 11 adds ragdolls, camera and light toys, shooting targets, hazards and
the helicopter spawner. Resource dispatch entries are call sites in method
order, including conditional paths. They are not linear packet definitions.
TargetRpc routing excludes the connection argument from payload writers.

Wave 12 adds message_catalog, a separate index of 96 game and 16 Mirror message
types, CLR names, IDs, field declarations and registered writers. The nine entries
in contracts.messages have additional writer checks. A registration alone does not
prove the payload layout. Generic definitions and protected channels are out of scope.

Wave 13 adds the separately pinned Assembly-CSharp component SqueakSpawner and
its targeted notification. A cross-platform mixture of this module is rejected.

Wave 14 binds 15 ordinary Player behaviours. Seven gameplay commands must register
with authority required. Only a TargetRpc with an explicit initial NetworkConnection
omits that parameter from its payload. The remaining Player slots are not inferred.

Wave 15 adds declarations for six service slots. It checks generated registration
metadata and does not read their instance values or constructor defaults. In
particular, no badges, signatures, credentials or operator settings are exported.
Authentication, encryption and rate-limit behaviour definitions remain excluded.

Wave 16 qualifies the three remaining Player declarations using Mirror metadata
and generated registrations. Existing host and channel fields are checked by name,
type and dirty bit. The credential command must require authority. No Central key,
channel secret, application method implementation or operator credentials are exported.

Wave 17 extends only the selected ordinary generated-writer allowlist with the
already-catalogued canvas acknowledgement, outline removal and escape notification.
The existing PB2 catalog establishes their declaration names and field types, not
the actual writer bodies. The same pinned metadata-only producer must qualify each
actual generated method and its primitive field-writer calls in declared order;
unknown forms fail. The expected partial output is 12 selected messages, 130
behaviours, 71 selected writers and 37 generated writers on each platform.
These are source expectations until the exact cross-input test runs; the 112-entry
message catalog is unchanged. This wave gives no live gameplay, initial object
state, complete serializer closure, full schema or authority admission.

## Wave18 bounded public ordinary messages (source-only until acceptance)

Four additional same-build directly consumed ordinary declarations were independently observed public on both Linux and Windows stock reference modules: SCP1576 spectator warning (Boolean ordinary status only), server scene progress (Byte), HumeShield break (UInt32), and spectated net ID (UInt32). Their exact declared fields must remain public and unchanged before the existing strict generated-writer qualification runs. No new custom/opaque/voice/auth or nonpublic body is inspected. Five nominations remain catalog-only: AntiScp207 and Prismatic break, Deadman sequence, LockerWaypoint assignment (nested type not public), and SCP953 SimulatorSpawn (nonpublic instance field). No guessed writer, visibility bypass or schema authority promotion.

Expected after actual acceptance only: 16 selected messages / 130 behaviours / 75 writers / 41 generated writers; same existing 8 strict positive/negative controls and exact platform equality. Partial metadata only; complete_runtime remains false. No actual count increase is claimed from source edits.

Wave 19 proposes exactly five independently matched public empty-declaration
message types: DisplayKit AddElement, RemoveElement and UpdateCanvas;
SCP-244 HumeBlockMsg; and SCP-049 ScpReviveBlockMessage. It uses the
same-build grouped public declaration receipt and previous explicit W/L
`Mirror.GeneratedNetworkCode` registrations as nomination only. A separate
closed allowlist requires effective public direct message/value declarations,
zero declared instance fields, an exact static generated signature/name and
exact game-module registration with the same exact local message TypeDef and
pinned Mirror assembly identity for the NetworkWriter parameter (no external
resolution), no duplicates (including between modules),
and complete registration of the five. Only the exact public generated method
can reach the body gate: zero locals, zero exception handlers, and precisely
`Ret` after removing Nops. The existing nonempty generated gate and all prior
selected types are unchanged. The custom empty-declared AttachmentCodePack
message is explicitly still catalog-only, not an empty writer candidate.

The existing harness invokes an in-memory synthetic Cecil selftest exercising
the actual new predicates: valid sole-ret/Nop plus refusal of an unlisted empty
type, nonpublic declaration, additional instance field, nonpublic writer,
additional opcode, local, exception handler, missing/duplicate registration,
wrong registration module and wrong writer name, plus homonymous external message/NetworkWriter types and wrong Mirror assembly identity. The selftest never opens a
stock module or emits a game file. All five exact stock body qualifications
still must pass independently on both pinned build/platform inputs. If a method
is not the exact supported public generated form, the ordinary projection fails;
no fallback, no body speculation or generalized empty-message rule.

Expected **partial** cardinality after actual qualification: 21 selected
messages, 130 behaviours, 80 writer mappings, 46 generated writer evidence
entries; 112 catalog declarations and prior selected rows unchanged. Empty
`write_steps` are evidence of the qualified writer's exact known body only,
not proof of reader, complete network payload, runtime, complete registration
scope, original-client behavior, FullParity or authority. The source-only
Wave19 candidate is not a PASS until both exact stock checks and the synthetic
controls actually run and pass.
