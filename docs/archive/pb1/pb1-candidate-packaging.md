# PB1 Windows x64 candidate packaging

A staged Release executable is QA material, not a verified RC. Freeze a clean
integration commit only after the coordinator approves the focused regression
results. Record the full commit and tree IDs. Keep 977724a4 and its archive frozen;
use a new, empty staging directory named for the candidate commit.

## Provenance and resource gates

- One writer to D:/SLRusted-build-cache/target. Run the existing
  tools/run-locked.ps1 with BuildJobs=2 and that explicit TargetDirectory.
  Use the previously audited Windows release-proof.py from the owner's
  49c1d6d Release receipts, with its expected HEAD changed to the selected
  candidate. Keep the guard digest check intact. Do not copy proof from an older
  HEAD, and do not substitute a binary from the existing QA launcher.
- Its native build recipe is cargo build --release -p slrusted --bin slrusted
  --locked --offline --jobs 2 -vv --message-format=json-render-diagnostics.
  Before and during the build require free space above 25 GiB on C: and 50 GiB
  on D:. If the proof refuses any Fresh unit, stop rather than disabling the
  check; establish provenance through the guarded build flow.
- Require PE x64, opt-level 3, no debug assertions, no experimental network
  feature, and the intended full Git SHA embedded in the EXE. Save native-release.json,
  proof.json and log hashes; compare the staged EXE byte hash with the proof
  before publishing it to any local shortcut. Preserve receipts outside Cargo target.

## Staging and local readiness

- Preserve ABI22 and check the candidate table fingerprint against the managed
  Host/SDK pairing, including actual CoreCLR lifecycle verification. Stage the
  audited four-file managed host set and the matching generated ABI contracts;
  existing Host/SDK bytes can be reused only when proven compatible with this
  native image. Do not claim a rebuilt managed artifact on a reused receipt.
- Add BUILD.txt, GIT_SHA.txt, notices, prerequisites, and portable local QA
  profiles. Do not bundle Steam IDs, passwords, admin overrides, auth cache,
  private game data, original DLLs, test runs, raw logs, or absolute paths from
  this machine. Machine-specific launcher pins belong in a separate private
  companion, with online authentication intact, listing and Query off, and
  loopback binding. Keep baseline and SLForge runs separated on the same port.
- The package manifest lists profile, Git HEAD/tree, ABI and fingerprint,
  prerequisites, and SHA-256 plus byte length for each payload file. Exclude
  manifest.json and SHA256SUMS.txt from the manifest's own file map to avoid a
  circular digest; SHA256SUMS.txt also covers manifest.json, but not itself.
  Verify every file and path from a fresh extraction. Keep the final archive
  digest alongside the archive, not inside it.
- Run the focused regression checks on the final candidate HEAD and retain
  exact test IDs, counts, inputs and limitations. Complete packaging preflight
  on both launchers and verify a local boot of the exact staged EXE. Report
  synthetic and original-client results separately. The candidate may be
  handed off locally with explicitly pending original-client scenarios; full
  runtime workspace remains a gate before public release.

Present the stage path, archive path/hash, full HEAD, ABI fingerprint, and an
evidence matrix showing checked, failed, and pending entries. A successful
launch, a build receipt, and an original-client pass are separate claims.
