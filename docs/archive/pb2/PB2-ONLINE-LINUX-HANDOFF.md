# SLRusted PB2 Online Mode Linux handoff

The Linux x86-64 candidate passed live token-key acquisition, restart with the
signed cache, registration using the operator's existing verification, and
public in-game listing. The short deployment on the operator host at 7779/UDP has ended.
The temporary installation was removed and 7779/UDP was left free at the
owner's request.

## Source and build

| Reference | Purpose |
| --- | --- |
| 01e793b407800287ed9a8bf1a8c92d9feed47f10 | Defensive audit baseline |
| ea08591e9922aff8bc285e8227ccd94a65ea080b | Authentication rejection, ban-store failure, and privacy fixes |
| d1d864922778f82ce87aa7415b2fe905bfa4b6dc | Audit branch tip with four vanilla PB2 wire-vector checks |
| b241e07de975bd4d144d134d918895b760cb75a0 | Exact Linux executable source in package/pb2-online-linux-glibc230 |
| b1064d0cfcc3e6088c7e2e4655e1c56af801039a | Linux package and isolated runtime validation record |
| 0a553357f66e306a51b8b2e7981df52a9331e5bf | Live Central token-key smoke result |

The original audit branch is audit/pb2-auth-01e793b4. The packaging branch
removes the local-only startup guard. The audit and gameplay branches retain
it. The Linux executable was built on the workstation in WSL using Rust
1.99.1 and Zig 0.17.1. The SSH host received only the prebuilt archive.

    cargo zigbuild --release --locked --offline --jobs 2 -p slrusted --features rapier-parallel --target x86_64-unknown-linux-gnu.2.30

The 59,676,500-byte archive is SLRusted-PB2-Online-Linux-x86_64-glibc2.30.tar.gz.
Its SHA-256 is 08f82fa7b89b4447038f2aedc1eab68e1f7de4988c67a78f13c913f9f063b1e5.

The private operator archive includes PB2 Steam Build 27538155 runtime
data, the public PB2 trust key, SLForge and .NET 8.0.34. The archive profile
starts in Online Mode with global bans enabled and listing disabled. The live
test enabled listing only in the temporary remote copy.

## Evidence and limits

| Check | Result | Evidence file in the handoff bundle |
| --- | --- | --- |
| Defensive authentication and fixture checks | PASS, 40 local tests plus 4 vanilla PB2 checks | defensive-audit-test-summary.log, vanilla-vectors-tests.log |
| ELF compatibility | PASS, 17 ELF objects within GLIBC_2.30 | elf-abi.txt |
| Runtime on glibc 2.30 | PASS, corrupt signature refused before UDP bind, two starts with signed synthetic cache | verify-release.log |
| Real Central token key on glibc 2.30 | PASS, fetched from SBG1, exact PEM signature also verified with OpenSSL, network-isolated restart loaded an unchanged cache | central-live-verification.log |
| Existing verified registration on the operator host at 7779/UDP, glibc 2.31 | PASS, heartbeat returned verified=true and the official same-IP API reported 15.0.0-public-beta-2-78f82a89 | remote-listing-selected.log |
| Public listing in the original client's Internet tab | PASS, operator screenshot shows the test server, verification badge, description, and 0/35 slots | pb2-client-public-list.png |
| Player entry | Operator reported joining. No matching authentication trace was retained for independent confirmation. | Operator conversation |
| New registration with a new verification credential, long-running gameplay and production-load acceptance | HOLD | Outside the completed test scope |

The first run's in-process owner API queries failed and were recorded as
such. The separate documented same-IP API query succeeded. That owner API
response confirms the reported port and PB2 version. The original-client
screenshot independently establishes visibility in the public list.

The first live test returned the port to LocalAdmin 14.2.9. The socket and
Central version initially recovered, but the LocalAdmin heartbeat watchdog
subsequently restarted the stock game process. Observing a socket and the API
version once did not establish a stable rollback. The operator then ran the
PB2 candidate and confirmed its public listing.

## Final cleanup

At 2026-12-30 19:06:19 +03:00 the scoped test process was gone and
the temporary operator deployment directory had been removed.
7779/UDP was free, and 7777/UDP still had its existing listeners. The original
registration file was unchanged. Per the owner's final instruction, the
stock instance on 7779 was not restarted. See remote-cleanup.log.

The repository carries this report and STATUS only. Runtime data, raw logs,
credentials, and generated vectors remain outside Git. The evidence bundle
contains selected logs, the operator screenshot, and the archive checksum.
