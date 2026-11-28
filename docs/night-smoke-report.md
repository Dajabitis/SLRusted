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
