# PB2 ordinary schema fragment

This is an offline conversion of two previously qualified, build-specific exports, **not**
a full schema exporter or a runnable data pack. No game code is executed. Do not copy its output
to `schema/schema.json`. It never invents messages, behaviours, serialization methods or object
templates. No output or closed game data belongs in Git.

```
python -I -B tools/schema-extract/ordinary_fragment.py <12-enum metadata report> <33-rule ordinary item projection> <existing private directory>
python -I -B tools/schema-extract/test_ordinary_fragment.py
```

The two inputs must match the pinned qualified bytes for Steam dedicated build 27538155.
The overlapping enum values, weights and holiday-item rules must agree. The producer emits
four sections matching ordinary Rust DTOs: enums (preserving declaration order and aliases),
item weight rules, holiday item rules and scoped status effects. Unconditional effects are JSON null.
Seasonal effects have an explicit holidays array, and are not flattened into unconditional records.
Computed weights remain rules, not observed values. Presence of an effect class is not the active
Player prefab membership/order.

The output has a fixed non-stock filename, a source-provenance envelope and complete_runtime=false.
The PB2 build label is not put into the runtime game_version field: the sl-bot expects numeric
major.minor.patch, and these two inputs are not an independent observation of the connection version.
One file is published atomically without overwriting existing results. Conversion doesn't require
new asset extraction or rerunning the production builds.
