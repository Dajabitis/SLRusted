# Real projects: preliminary observations

None of these projects has been rebuilt against SLForge or run in its host. Their current
compatibility status is **UNSUPPORTED**; these observations are not a complete audit.

- AnacondaFullRP is a large modular .NET Framework plugin with both LabAPI and EXILED
  references, numerous event handlers and Harmony patches, and direct game dependencies.
  A managed SDK base class alone cannot preserve its business logic.
- ProjectMERO Optimazier has code for per-client toy spawn messages and cached serialized
  state. Compatibility requires server-side object lifecycle, observer selection, updates,
  cleanup and late-join behavior, not merely a primitive creation method.
- RaCustomMenu has LabAPI and EXILED projects. Its LabAPI version builds dynamic dummy-action
  providers and updates per-player cached actions; a practical adapter must preserve these
  routes and permissions through the actual Remote Admin implementation.
- AnacondaWardrobe's bone resolver looks up the server role's character model, Unity humanoid
  animator bones and hitbox transforms. This demonstrates its source of bone transforms on
  its original host, not that SLRusted has equivalent animated poses. The availability and
  fidelity of server-reconstructible versus client-only pose data have not been established.

No original DLL, decompiled game code or game-derived asset is copied into the repository.
Further work must trace actual call signatures, versions and patches, then test isolated copies
of the projects with real server behavior before assigning a higher compatibility level.
