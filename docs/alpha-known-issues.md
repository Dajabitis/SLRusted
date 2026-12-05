# Alpha known issues

- **PARITY_MISMATCH**. The largest SCP-018 position errors across six seconds
  for Oracle captures A, B and C are 11.0875 m, 0.3079 m and 7.4471 m. The module
  handoff and interpolation passed their replay checks. Further progress needs
  a new capture with Rigidbody contact points and impulses before the switch.
- **IMPLEMENTED_CLIENT_QA_REQUIRED**. Hitbox and animation timing, projectile
  effects, rare interactions, SCP-939 sound ripples and Mimicry still require
  the original client. PhysX and Rapier can disagree at compound contacts.
- **NOT_IMPLEMENTED**. Special SCP-1507 relocation footsteps remain open.
- **EXPERIMENTAL**. Elevated tick rates and SLForge Stage 1. The Alpha archive
  runs with SLForge disabled. Dynamic native modules, EXILED, LabAPI and
  Harmony compatibility are pending. See [SLForge installation](slforge-installation.md).
- **PARITY_MISMATCH**. The standalone gameplay template lists recognized
  keys with comments and uses built-in getter defaults. Some values differ
  from the official distribution's active template. See [configuration](vanilla-configuration.md).
- **BLOCKED_EXTERNAL**. Central Server listing, authentication and staff
  workflows have local test coverage. Official interoperability and Northwood
  verification remain pending. The Alpha configuration disables network
  authentication, key refresh and public listing.
