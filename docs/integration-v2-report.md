# Integration v2 report

## Sources

Integration base: `integration/slrusted-all-20261127` at
`1ba09620ebebd5ba641bd8b994e0e6e4887ea7ed`. The source checkout was clean.
The staging checkout was based on the identical commit and tree.

| Branch | Source HEAD |
|---|---|
| `fix/commands-full-parity-1429` | `8c23a8129e2595ca8b2f5b9ac8f53e1544bb0c7b` |
| `fix/effects-full-parity-1429` | `3a69ef28fc0c53029a209c9c2c08deb7a70c4581` |
| `fix/client-qa-regressions` | `acf27203016e7ed54a038f37a0449ea4524e7e42` |
| `fix/scp-full-parity-1429` | `7f8c41ceabfa59f408b838dc7ad719a8260d3474` |

All four heads have the stated base as merge-base. The code merge is
`a4a92eade7811315e47f502a8fc9fa7d62b55897`; subsequent commits contain
validation and documentation updates. SLForge was not merged.

The four source branches and previous integration had clean tracked and
untracked status. The original `SLRusted` checkout had untracked local files;
they were not included. `SLRusted-PlusVibe-9` is an agent launcher, not a Git
repository. The preserved cleanup directory contains local data, logs, configs
and an archive; it was inspected read-only and not used as a source. A process
command-line audit found the AgentWatch watchdog; command lines alone cannot
prove every process's working directory. Neither AgentWatch nor SLForge was
modified. Extracted-data and backup directories were not used as Git sources.

## Conflicts and decisions

Commands merged without conflicts. Effects conflicted in
`docs/night-smoke-report.md` and `tools/smoke/server-smoke.ps1`; Client QA
conflicted in the same two files. The combined runner uses isolated loopback
ports and configuration, log and preauthentication readiness, five seconds
of service, a graceful console shutdown and exit-code/process checks. It
never forcibly stops a process. Historical reports are identified as branch
results rather than integrated results.

SCP conflicted in `cassie.rs`, `firearms/animator.rs`,
`firearms/automatic.rs`, `firearms/mod.rs`, `firearms/scp127.rs`,
`firearms/scp127_voice.rs`, `inventory.rs`, `pickups.rs`, `session.rs`,
`tests/firearms.rs`, `tests/scp127.rs`, and the two smoke files. The two
voice implementations are alternatives, so the Client QA implementation
was retained as one coherent path, including CASSIE completion, inventory,
owner tracking and its tests. The SCP audit and its smoke preauth challenge
were retained; equivalent trigger and locker-pickup paths were compared.
The SCP implementation encoded the network ID as a player ID for owner
registration; Client QA kept the required distinct IDs. Its late-join
registration was corrected to carry the weapon serial. Disconnect clears the
registered owner, and repeated registration is tested. Both branches sent a
kill line for low-reward zombie roles; the integrated version follows
`ServerTryProcessLethalDamageAward` and suppresses that event. Contrary to the
SCP branch's magazine check, the original action's `AmmoStored` is the
chamber, so the Client QA chamber check was retained. Client-side audio,
subtitles and spatial behaviour remain **CLIENT_QA_REQUIRED**.

The source SCP matrix is historical; its SCP-127 and Halloween-candy entries
were updated for these integration decisions. The source command matrix lists
215 registrations (186 implemented, 14 partial, 15 missing); the source effect
matrix lists 73 effects (45 implemented, 15 partial, 7 missing, 6 client QA).
These classifications are audit claims, not client acceptance results.

## Verification

- Commands, effects, motor, SCP-127 and merged RA/effects regression tests ran
  against local extracted data. The new RA tests exercise four spawn-flag
  combinations and effect cleanup across SCP role assignment, death and disconnect.
- SCP-127 tests verify one owner registration and greeting per observer, correct
  serial for late join, owner transfer, disconnect cleanup and no low-reward
  kill line. SCP-1509 immunity is exercised through the damage pipeline.
- The isolated release server smoke passed on loopback in offline mode: log
  and UDP preauth readiness, 5.25 seconds after readiness, console `quit`, exit
  code 0, no tracked child remaining. No official client was launched.
- All 9 `sl-bot` scenarios passed, including late join/reconnect, repeated
  Facility restart and TargetRPC recipient. The two- and five-client load
  tests and the multi-bot wait regression passed separately with local data.
  Synthetic `join-handshake` replay
  passed both records, also with seeded loss and jitter. The malformed-lengths
  replay reported its two expected violations and accepted its control record;
  the CLI returns nonzero for any violations. A separately captured local
  session of 185 sanitized control messages also replayed without violations.
  These do not replace official client verification.
- The final `cargo test --workspace --no-fail-fast` returned success: 1327
  `ok`, 0 failed, 1 ignored across 166 suites. A separate `--nocapture` run
  returned the same totals and emitted 29 explicit skip messages. Four of the
  affected tests (two load tests, one multi-bot wait and one local replay)
  were subsequently run successfully with the required local setup; 25 skip
  messages remain unresolved. Some tests can return early without a message,
  so 1327 must not be presented as the number of fully exercised tests.
  The LiteNetLib reference harness was not built, and no `data/oracle/map_*.json`
  files were found, so those data-dependent comparisons are not established.
  `data/world/seasonal.json` was absent; five seasonal-object tests returned
  early, including the SCP-559 cake scenarios.
- The first run used the pre-existing test wrappers, which called `Child::kill`
  on their own test servers. This was discovered after starting the run; the
  wrappers now request `quit`, wait for exit and do not force-stop processes.
- Formatting, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo build --release -p slrusted` and `git diff --check` passed.

## Known boundaries

SCP-096 PryGate, an SCP-106 precondition, `SubroutineMessage.target`
validation and some disconnect-table cleanup remain incomplete as documented
in the SCP matrix. Halloween candy integration has server tests, but its visual
and sound behaviour requires client QA. Motor jump, slopes, teleports and
lift scenarios have tests; ladder behaviour needs further client validation.
No blanket SCP parity claim is made. Extracted data and game code are local,
ignored inputs and are not part of the snapshot.
Two previously tracked reference-vector files were generated by the game's
assemblies; they are excluded from the clean snapshot. Their comparison tests
now read optional, git-ignored local vectors. Generation instructions are in
`docs/local-reference-vectors.md`.
The harness and oracle project files use `SlManaged` or `SL_MANAGED` instead of
an absolute machine-specific build path. MSBuild property selection and the
missing-path error were checked; their full C# builds require local game DLLs,
which were not available at the configured installation path.

## Source commits

### Commands

- `7114768` Fix dummy key registration lifecycle
- `5167cef` Share query feed subscriptions with command handlers
- `07acac9` Correct executeas permissions and elevator aliases
- `3a354c4` Add command parity regression tests
- `76dfaf7` Document full 14.2.9 command parity
- `f09b9ab` Honor RoleSpawnFlags in forcerole
- `cdc14cb` Fix data-dependent RA regression tests
- `287bcc2` Match line and FFD command responses
- `735c192` Match config, wave and remoteconsole command semantics
- `47b64a2` Update matrix for config, wave and remoteconsole
- `3b56f86` Port id and prr game console commands
- `901842d` Port externallookup config modes
- `374bb4b` Update matrix for id, prr and externallookup
- `ac09999` Port buffer console response
- `96a9cd6` Finalize command parity matrix counts
- `0a10522` Document final command parity results
- `3dc96ab` Refresh autonomous server smoke test
- `de4d63e` Align server-ops config value tests with 14.2.9
- `a2f3124` Verify RA spawn flags end to end
- `65423f2` Implement SCP-1509 status console command
- `53454e9` Implement collider visualization command
- `c4e24f3` Clean up stale dummy key registrations
- `6738da7` Implement dummy role subroutine keys
- `8c23a81` Refresh autonomous server smoke report

### Effects

- `d1e481e` Port all 73 effects and their lifecycle rules
- `8530187` Add isolated server smoke watchdog with automatic shutdown
- `54b268b` Use additive effect durations at the vanilla call sites
- `bd7461d` Apply effect damage, jump and movement modifiers
- `05d0d60` Document full effects parity and network behavior
- `1c64ae1` Record post-change smoke test result
- `ccbf830` Resolve effect script names and fix seasonal effect tests
- `684c989` Record final smoke test after name fix
- `f4aa710` Write final effects parity report
- `d937f2b` Port core effect lifecycle and modifier hooks
- `1db1139` Wire session damage, role and door effect hooks
- `d301291` Implement 14.2.9 Halloween candy effects
- `1265f72` Stabilize the SSS null-plaintext bot scenario
- `2343858` Update effect parity docs for the second pass
- `3a69ef2` Write second-pass effects parity report

### Client QA

- `3c76649` fix(motor): use stick-to-ground speed for grounded follow
- `e9ae327` tools: add isolated server smoke runner
- `c021d10` fix(motor): reject upward teleports while grounded
- `acf2720` feat(firearms): port SCP-127 voice manager events

### SCP

- `e6c1ac1` Document SCP 14.2.9 parity audit and smoke test
- `7162209` Add native SCP-127 voice triggers
- `7f8c41c` Record post-voice server smoke
