# Actual installed private BeforeCustomEffectApplied witness (unrun)

Build against exact candidate SDK with /p:BeforeCustomEffectSdkAssembly=<DLL>.
Each case uses a fresh plugin scope and the same exact product SDK, the
ignored native selector installed_before_custom_effect_applied_preserves_real_commit,
and known SLFORGE fixture/Host/nethost/data variables. Set absolute fresh
SLFORGE_BEFORE_CUSTOM_EFFECT_LOG and SLFORGE_BEFORE_CUSTOM_EFFECT_CASE.
Stage plugins/witness.local.before-custom-effect with manifest and DLL,
empty configs and data. For idle use plugin-idle.json as plugin.json.

Clear all private flags. Named/off retain both flags off; green/fault/idle
set SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT=1; green-item also sets
SLFORGE_PRIVATE_ITEM_USE_COMPLETED=1. Use exact archived pre-304 Game for
old-off and old-requested (set only custom effect flag for old-requested).
Score old explicit diagnostic, not just a failed startup: expected negotiated
>=304 and non-null +296. Fault must produce exactly two invalid managed
response diagnostics after legitimate managed vetoed replies.

Native register/application is actual Session state; this is not approval for
Greenfield public CustomEffects.Apply. It compares both existing SDK lookup
responses in the exercised native Session callback (a proposed expected
denial, not an already recorded result). Nested Named API invocation is a
separate test path, not covered by this fixture. No new read or mutator access.
