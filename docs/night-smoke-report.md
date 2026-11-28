# Private server smoke test

On 2026-11-28, the release server was run offline on loopback with isolated configuration
and application data. The second run used PID 2224 and UDP port 51951. It reported both its
loaded configuration and listening endpoint at 03:12:58.580 +03:00. Shutdown began at
03:13:03.594, 5.015 seconds later; `quit` completed with exit code 0 at 03:13:03.668.
The test process exited. Other agents' server processes were not touched.

The local, uncommitted report and logs are under
`%TEMP%/slforge-smoke-71ef41f4-efe8-435e-be8e-2b43231248f2/`. This checks server startup
and graceful shutdown, not a client handshake or visual gameplay. The repeatable Windows
runner is `tools/smoke/server-smoke.ps1`; it needs a release binary and locally extracted data.

After the damage-hook change, a fresh release build was tested on UDP port 51676 with PID
28864. Readiness was observed at 03:25:23.864, `quit` was sent at 03:25:28.923 (5.060
seconds later), and the process exited normally with code 0 at 03:25:29.053. Its report and
logs remain under `%TEMP%/slforge-smoke-96d93fc8-c54e-43d6-8412-a950a4f07600/`. No owned
server process remained after the run.

The workspace test suite also launches servers through its existing integration-test harness.
One such server (PID 28940) exceeded the five-second post-readiness limit because that harness
does not use the runner above. The owned `cargo test` process tree was terminated; the full
workspace run is therefore **incomplete**, not a pass. Its server and test processes were gone
afterwards. Future full-suite runs need a test harness compatible with the five-second rule,
or a separately authorized test policy for scenarios that necessarily take longer.
