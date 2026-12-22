# Local ordinary gameplay projection

Use the existing extractor with the explicit optional selector on pinned, same-build ordinary geometry leaves:

```text
python -I -B extract.py <SCPSL_Data> <fresh-private-output> local-identities <mapgen.json> <colliders.json> <elevators.json>
```

Record the game version, original inventory SHA-256, source commit, executable and script hashes, input geometry hashes, elapsed time, exit code, output SHA-256 and original stdout/stderr separately. Verify those pins before invoking. The output directory must be new and private; never choose the default data directory.

The local projection looks up exact source keys already observed by the map extractor. Source file, component identity, actual owner path and object must agree. Only directly attached explicit ordinary door, elevator, airlock, room-light and NTF animation/placement components are decoded. Composite doors require exact same-room child component and animation joins; delegated elevator doors require the actual group and separate chamber motion record. Roller drivers remain an explicit solver gap, not an Animator clip. Other room identity sources are explicitly excluded. No generic runtime behaviour/schema discovery happens in this mode. The normal exporter path remains unchanged.

`local_gameplay_identities.json` is a local content fixture, not a production identities file. It records room-relative source poses, actual prefab asset IDs, selected local settings, exact owner/collider-source joins, full cohort size, exclusions and missing fields. Missing selected fields or typetree failures leave a recorded partial result and nonzero status; the supplemental integrity audit cannot by itself prove full cohort coverage. Selection or join inconsistencies abort. Never treat this artifact as a complete runtime schema, use it to start the stock server, or install it into the default data tree.

Continue to use the existing scoped map/colliders, role, item, locker, CASSIE, disguise and seasonal extractors for their existing formats. Exact same-build ordinary enum, item weight/holiday metadata remain required as verified inputs for their consumers. The production schema and complete runtime identities remain separately unavailable. Do not copy stale or invented data to fill missing sections or bypass runtime loader requirements.

The optional separate ordinary supplement consumes an exact prior local projection and independently pinned category/source/owner/path cohort digest. Only direct exact glass, landline local authored timing/range curve, workstation local collider reference pose, and audio log duration/skip classes are eligible. No communication data or access state. It writes only a new private local_gameplay_supplement.json with explicit cohort count, outside-scope count, exclusions and missing fields. Invoke with `local-identities-supplement <mapgen.json> <colliders.json> <elevators.json> <prior local projection.json> <cohort SHA-256>` instead of local-identities. Prior output and original room denominator unchanged. Any direct class mismatch remains an explicit exclusion and nonzero result.

A further fixed ordinary cohort accepts the previous successful supplement in addition to the prior local projection and pinned residual cohort digest. Selector `local-identities-supplement-next <mapgen.json> <colliders.json> <elevators.json> <prior local projection.json> <cohort SHA-256> <accepted supplement.json>` subtracts exact accepted source/owner/path rows, then reads only direct TeslaGate, SCP914 local timing/chamber references and SCP330 pinned bowl collider joins (no bowl script field decoding). Genuine SCP914 door component/path/room refs must join an already accepted local component. Output `local_gameplay_supplement_next.json`, with category cohort hashes and no runtime completeness claim. Prior two local outputs unchanged.

Run the synthetic projection checks with `python -I -B test_local_gameplay_identities.py`.
