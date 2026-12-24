# Five ordinary authored Mirror identity envelopes (PB2)

The tool accepts only five previously validated Windows component source keys at build 27538155. It reads two SHA-pinned Unity serialized files and six explicitly pinned publicly distributed runtime references (no game assembly, woven serialization methods, auth, connection, network traffic, alternate format fallback or automatic assembly directory walk). It asks TypeTreeGeneratorAPI for one ordinary Mirror.NetworkIdentity definition, requires the pinned names/order/types of its nine fields, splices UnityPy's native four-field MonoBehaviour header for the actual asset version, then requires exact byte consumption and checks both PPtrs against the independently parsed native head, the owned GameObject and the exact MonoScript class. The standard UInt8 enabled prefix needs padding before the script reference. Without the proper native header even the nominally successful managed tree read gives the wrong script PPtr.

Run locally in the versioned Python environment with UnityPy 1.25.0 and TypeTreeGeneratorAPI 0.0.10:

    python -I -B authored_mirror_five.py PB2_REFERENCE V3_ORDINARY_WORLD46_JSON NEW_PRIVATE_OUTPUT
    python -I -B test_authored_mirror_five.py -v

These are authored prefab copies, not shipped Linux path IDs, runtime registered asset IDs, network object IDs, serialized initial states, ordered behaviour slots, spawned templates, input to the full runtime, or a full world certificate. Repeating an authored AssetID across different owned objects is not an alias resolution. The stock run, time and platform of any subsequent runtime comparison must be recorded separately. No stock data or original assets are checked in.

## Sealed non-seasonal room ledger

`authored_room_envelopes.py REFERENCE LEDGER PREVIOUS_FIVE NEW_PRIVATE_OUTPUT` accepts only the digest-bound 828-key source ledger and an exact SHA-256 set commitment for 396 keys across 75 non-seasonal room roots. 432 entries belonging to Christmas/Halloween root variants remain out of scope. The previous five rows are imported unchanged with explicit provenance (their sealed owner paths are checked); each of the 391 new entries resolves one specified identity and verifies its parent-linked native hierarchy back to its room root. No global scene/prefab discovery or neighbouring script bodies. Every eligible key must be represented or the entire export fails without a result. In the actual scoped dataset one authored AssetID maps to one room root, not to an individual child under that root; it is not the live spawn asset ID. An absent seasonal or unlisted source is not inferred to be absent in stock.

## Authored component order (build 27538155)

Run from this directory using the pinned reference and private inputs. Use fresh output names.

    python -I -B room_script_order.py REFERENCE nonseasonal-room-mirror.json order02.json
    ./room_slots.ps1 MANAGED Mono.Cecil.dll order02.json room-registration-07.json WINDOWS_WAVE13_JSON slots13.json
    python -I -B test_room_slots.py slots13.json known-room-contract-memberships-wave3.json

The pinned Mirror NetworkIdentity.InitializeNetworkBehaviours calls
GetComponentsInChildren<NetworkBehaviour>(true). Traverse the object's native component
list followed by transform children in order, including disabled scripts. Paths start at
the owner. Keep nested identities visible and flag their parents for ownership review.
The script checks Northwood type ancestry and treats UI, TextMeshPro and HDRP as
presentation components. The three legacy scripts resolve via the pinned Assembly-CSharp module. Unbound types are flagged. Empty lists
need individual review. Reserved IDs are candidates for the registration model only.
The checks cover the authored order model and prior memberships, not runtime callbacks,
custom payloads, SyncVar values, or parity with a live client.

## Authored synchronization fields

    python -I -B room_sync.py REFERENCE slots13.json sync13.json
    python -I -B room_values.py REFERENCE sync13.json WINDOWS_WAVE13_JSON values13.json
    python -I -B test_room_values.py sync13.json values13.json WINDOWS_WAVE13_JSON

Use the same pinned environment and PowerShell 7 JSON serialization as above.
The first pass reads the common Mirror prefix, checking owner and script pointers.
The second pass requires full byte consumption for every selected script with
declared SyncVars and checks the prefix again. Unity field values are raw (including
UInt8 Booleans). Absent fields are recorded separately. Neither pass establishes
post-initialization values or on-wire encodings. Join by component ID within
sharedassets2.assets. Repeated subtree occurrences share one authored record.

## PB2 identity inventory

    python -I -B identity_catalog.py REFERENCE catalog02.json
    python -I -B test_identity_catalog.py catalog02.json nonseasonal-room-mirror.json

The catalog reads only Mirror identity envelopes, native object references and transforms
across the six levels, six shared asset files and resources. Grouping by authored asset
ID preserves every source. It includes seasonal content and 220 menu-background copies
in sharedassets5 for accounting. Do not select the first copy as a registered template.
An asset group is not proof of registration.

    python -I -B catalog_scripts.py REFERENCE catalog02.json scene-resources01.json

This inventory preserves native order for level2 and resources, including local
MonoScript references. Null references stay null and blank names remain unresolved.
It makes no assertion about behaviour inheritance or live activation.

    python -I -B scene_values.py REFERENCE catalog02.json scene-resources01.json WINDOWS_WAVE8_JSON scene08.json
    python -I -B test_scene_values.py scene08.json

The scene join uses seven observed behaviours. RespawnManager has one identity and
UnitNamingHud derives directly from UnityEngine.MonoBehaviour. AlphaWarheadController
has a trailing managed reference registry that the reader cannot resolve. Only the
preceding fields are read and registry_excluded is set. Other selected components
require exact byte consumption. No runtime callbacks or operator configuration run.

    python -I -B resource_values.py REFERENCE catalog02.json scene-resources01.json WINDOWS_WAVE11_JSON resources11.json
    python -I -B test_scene_values.py scene08.json resources11.json

The resource report covers matching types only. It retains all source keys, including
seasonal variants. A nested struct can have nonserialized members even when its
outer field exists. In particular PickupSyncInfo._flags is absent from authored Info.
