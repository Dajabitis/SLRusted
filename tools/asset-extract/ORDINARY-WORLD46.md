# Ordinary PB2 room source extension

Use only with SCP:SL 15.0-public-beta-2, dedicated Steam Build 27538155, the exact versioned private reference inventory and prior pinned room export. Produces a new private ordinary_world46.json, **never** world/identities.json. No server, clients, DLL reflection, type-tree generator, game method, network or custom script fields are used.

From tools/asset-extract (Python 3.11+ and UnityPy 1.25.0):

    python -B -m unittest -v test_ordinary_world46
    python -I -B ordinary_world46.py --reference <PB2-root> --derived <sealed-ordinary-projections> --output <fresh-private-dir>/ordinary_world46.json

Ordinals are indices in the Unity GameObject's authored component list, **not** Mirror behaviour slots. Each row joins the object by source component ID, prefab, room source and full path, checks the original GameObject and transform ancestry, and verifies all direct-component counts against the earlier sealed inventory. Transforms here are local to the authored parent; the accumulated map placement may differ. Geometry here is the direct object's native Box/Sphere collider properties; descendant or associated colliders in mapgen are a different set and are not tallied as direct.

The extractor reads Unity's standard MonoBehaviour head and referenced MonoScript *type name*, not its class body, code, serialized state or network contract. Only explicitly named ordinary roles appear; other script names/values never enter the result. Known type and m_Enabled, owner and shape are evidence of **authored structure**, not initial sync values, interaction/damage/event behavior, a generated room instance, or client acceptance. Unity builtin native types other than Transform/Box/Sphere have presence only. all_direct_scripts_recognized denotes allowlist coverage, **not** completeness of an object's gameplay.

Role vocabulary: Northwood LabAPI public Warhead wrapper [source](https://github.com/northwood-studios/LabAPI/blob/master/LabApi/Features/Wrappers/Facility/Warhead.cs), and the SLRusted ordinary consumers warhead.rs, session/intercom.rs, pocket_dimension.rs, doors.rs and tools/asset-extract/identities.py. Public documentation supplies names/roles, not PB2 values; the exact build, owner and emitted data come from the hash-verified PB2 installation. No historical PB1 values, protected components, unknown fields or defaults are substituted. World boot still requires a genuine complete scene/prefab/nested catalog and matching schema.
