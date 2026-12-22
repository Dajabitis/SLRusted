# Qualified ordinary batch extraction

`batch_extract.py` orchestrates only explicit reviewed asset-extractor modes. It never invokes the
default/full exporter or produces a runtime schema. The currently qualified adapter is exact PB2
`78f82a89`, Build ID 27538155. Other versions need trusted evidence and reviewed stage policies;
they are refused rather than guessed. The full runtime acceptance is separate.

Create an existing private cache directory outside the reference and repository. For example:

```powershell
python tools/asset-extract/batch_extract.py run --reference D:\SCP-References\15.0-PB2 --cache D:\PrivatePB2Batch --ordinary-metadata D:\PrivatePB2Meta\ordinary-gameplay-metadata.json --stage items --stage roles --stage lockers --workers 1
```

Other registered modes are `chopper`, `cassie`, `disguises`, and `seasonal`. They preserve their
existing scoped formats and are validated against the reviewed PB2 record counts and keys.
Roles require the exact verified ordinary metadata report. It is not a full schema; a private copy
of extractor source prevents fallback to another checkout's data. Geometry/colliders and the
local-identity residual chain stay HOLD until their exact reviewed input bindings are registered.
No arbitrary type discovery, full schema generation or sensitive contracts are added.

A cache key includes the complete sealed reference inventory and verified leaf hashes, exact version
evidence, source/tool dependencies, stage policy and prerequisite digest. Because Unity asset
references cross files, this adapter uses the entire manifest when narrower closure is not proven.
It does not reuse sub-file or partial stage results based on timestamps. Historical extracted files
without compatible provenance receipts are not automatically imported.

One worker is the default, two is the cap; the caller must reserve one aggregate build/asset slot.
Workers are separate processes, not shared UnityPy threads. The installed `psutil` resource check
enforces free-memory/disk floors; no package is installed. Each attempt keeps raw stdout/stderr,
exit code, input provenance, and output hashes. Only a scoped successful, shape-validated result is
published atomically under its content-addressed key. Failed attempts remain private and are never
accepted as complete. Reuse verifies scope, receipt, output members/hashes and logs. Existing
artifacts are not erased or overwritten.

`compare --stage roles --before <verified-stage-directory> --after <verified-stage-directory>
--output <fresh-private-report.json>` compares compatible scoped receipts by explicit gameplay keys,
not Unity cross-build path IDs. It reports added/removed/changed fields, unchanged keys, and ambiguous
duplicates. Runtime completeness is always false. A historical PB1 output needs its own qualified
adapter/receipt before cross-version comparison is accepted.

Synthetic checks: `python -B tools/asset-extract/test_batch_extract.py`. They exercise key stability,
changed dependencies, invalid JSON, missing/duplicate records, incomplete and tampered caches,
overwrite rejection and deterministic comparisons with no game assets or child extraction.
