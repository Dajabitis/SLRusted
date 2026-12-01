# Round 4.5 real runtime correction

Status: **INCOMPLETE**. The production-loop diagnostics below do not constitute performance
acceptance or establish the cause of the owner's 19.64-second frame or memory peak. The
phase-aware budget, equivalent-work comparisons, physics stress and full validation remain open.

The original executable's SHA-256 matched the earlier acceptance binary. It did not include
`physics-profiler`; `profiling` alone also does not collect spans unless `SLRUSTED_PROFILE_OUT`
is set. The Monitor timeline had a concrete defect: nine preparation counters were converted
to an array of seven, always failing the conversion. The corrected bridge records nine and
preserves missing samples. Motor eligibility now records early exits before scheduler admission;
existing fallback counters start only after batch preparation.

Local diagnostic tests used the production server loop, the experimental network thread,
one offline protocol client, seeded Dummy, a locked round, and the diagnostic server with
Rapier counters enabled. Data and reports are private local files in
`D:/SLRusted-night/18-round45-final-target/real-runtime/`; snapshots are alongside that folder.
No original game client was launched. These are isolated functional observations, not paired
performance comparisons and do not establish deterministic equivalence.

* 37 stationary Dummy at 255 TPS: one snapshot showed 3,206 movement checks with no eligible
  inputs, 109 without physics and zero pool tasks. This does not prove what happened in the
  owner's different session.
* 37 following Dummy at 255 TPS: one snapshot showed 3,424 ready updates and 6,848 tasks
  submitted and executed. A prior run ended its round early; it is not a full-window result.
* 100 following Dummy at 120 TPS: one snapshot showed 3,260 submitted and executed tasks.
* 200 following Dummy at 255 TPS: one snapshot showed 203 submitted and executed tasks,
  1,655 admission fallbacks, 126 observed TPS, 87.3% owner CPU and 88.8% process CPU, each
  percent relative to one logical CPU. These samples are not a CPU occupancy measurement.

The load fixture uses real offline RA authentication, the ordinary dummy follow command and
client FPC inputs. It records requested and spawned Dummy and locks the round. It does not yet
verify identical per-player output, sustained follower count or background CPU isolation.
Rapier last-step stage times and contact counts are available with `physics-profiler` and
`SLRUSTED_RAPIER_PROFILE=1`; last-step timing is not a latency distribution. The diagnostic
snapshot for 37 stationary Dummy showed 1,544 contact pairs, not proof of a leak. The reported
extreme frame and 3.34 GiB peak were not reproduced or explained.

`Start-SLRusted.ps1` resolves the selected TOML and data paths without writing AppData; TOML
sections take precedence over gameplay overlay settings and command-line flags take precedence
over both. `-Diagnostic` selects the separately built diagnostic executable and enables Rapier
timers and span export. `Start-Monitor.ps1` connects to loopback telemetry. Both scripts need
their default paths and binaries verified on the target installation.

The existing CPU reservation remains conservative. Gameplay batches join synchronously and
physics steps are synchronous, but background collision-world construction runs on another
thread and a complete overlap and lifetime proof plus regression tests are still required.
No phase-aware implementation or performance recommendation is claimed here.
