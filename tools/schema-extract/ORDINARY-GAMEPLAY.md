# Scoped ordinary gameplay metadata

The optional PB2 mode reads only explicitly named gameplay types using Mono.Cecil. It does not
execute game code, enumerate arbitrary contracts, or produce a complete runtime schema. The original
two-argument invocation is unaffected. Never use the scoped report as `schema/schema.json`.

Use the existing project with a verified `15.0-PB2` reference inventory and a new existing private
output directory outside the reference. The three arguments after the switch are the exact
`SCPSL_Data/Managed` directory, its reference root's `inventory.json`, and the fresh output filename
`ordinary-gameplay-metadata.json`. The adjacent version evidence and all 175 library bytes are pinned.
There is no fallback to another reference or automated game assembly execution.

The report covers twelve known gameplay enums, 31 ordinary item weight rules and five holiday item
rules, plus metadata presence/holiday rules for named existing game effects. A computed weight is
identified as computed, not assigned a guessed value. A serialized holiday rule requires the actual
asset. Class presence is not a prefab's effect list, runtime availability or ordering. Debug/test
items (including item 60's RagdollMover class), ambiguous effect classes, other types and complete
runtime contracts remain excluded. Unsupported known entries appear in `unavailable` and cause a
nonzero exit, while an invalid inventory or collision refuses the operation. The report always sets
`complete_runtime` to false. Successful output publication is atomic and never overwrites an existing
report.

Acceptance: use the same pinned PB2 reference as the earlier 9-enum / 33-item / 5-holiday report.
Compare the original nine enum types and values, the 31 shared weight records and five holiday rules (ignoring
other intentionally excluded types). Check known effect presence separately from authored asset
membership. Verify that a stock schema filename, existing output, changed inventory, and unrecognized
version evidence are refused. There is no full schema or game runtime execution in this check.

The tenth enum is the public InventorySystem.Items.Usables.Scp330.CandyKindID in Northwood.SCPSL.
Compare its names and numeric values with the independently retained same-build enum definition;
require System.Byte storage. The exported values describe candy kinds, not item availability or selection weights.

The two further public types are InventorySystem.Items.ItemFlags (System.UInt64, Flags) and
UnityEngine.PrimitiveType (System.Int32, not Flags). For PB2 compare the 17 flags and six shapes
by name and numeric value against their declaring modules; flag values are not ordinals.
Removing just those two enum rows must reproduce the ten-enum report semantically.
