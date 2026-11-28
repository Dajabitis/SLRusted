# Harmony status

No Harmony integration or project patch compatibility is implemented or tested. Harmony can
operate on supported managed methods, while SLRusted's Rust code has no managed IL for Harmony
to transpile. The Rust `BeforeDamage` event is an explicit hook, not a Harmony patch. Managed
facades, actual Prefix/Postfix behavior across a gameplay operation, finalizers, priorities,
unpatching and project-specific patch audits remain outstanding.
