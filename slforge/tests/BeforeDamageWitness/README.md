# Installed private BeforeDamage witness (source only)

Build this DLL against the exact candidate SDK with /p:BeforeDamageSdkAssembly=<absolute DLL>.
Stage the DLL in a fresh test plugin scope with id conformance.damage, apiVersion 1,
entryAssembly BeforeDamageWitness.dll, and entryType BeforeDamageWitness (or
IdleBeforeDamageWitness for idle). Use the exact native BeforeDamage selector
and trusted offline fixture env in docs/slforge-before-damage-optin-586.md.

Run separately:
- current56-active/current96-active/current120-active: private flag on, respectively no cohort,
  generator only, or facility only. Require typed throw followed by virtual marker on hit 10
  and virtual throw marker on hit 99, exact native outcome, cost, and clean stop.
- current56-fault: private flag on; test corrupts two genuinely successful C# replies after
  return. Require two invalid-response diagnostics and unchanged native amount/veto.
- current56-idle: private flag on, idle entry type, no eligible plugin charges. The native
  route can still cross. current56/96/120-reserved: flag off, no crossings, marker, or cost.
- reject-old-provider: flag on with archived 40, genuine archived 48, and prior null 56/96/120
  under matching cohort flags. Require explicit unsupported rejection and clean teardown.
  The historical active 48 positive remains available only through the test bridge with flag off.

Use the same exact current managed product for all current arms. Clear all private opt-in flags
before setting each profile; do not infer ABI support from plugin loading. No tests were run.
