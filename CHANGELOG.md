# Changelog

## 0.1.0-alpha.2

- Bootstrap dedicated-server configuration on Windows, Linux and portable installs.
- Keep explicit TOML settings independent of neighboring vanilla settings and preserve BOM handling on reload.
- Initialize shared and per-port SLForge scopes and order managed plugins by their declared dependencies.
- Let managed plugins create default settings while preserving operator edits.

## 0.1.0-alpha.1

- Initial release candidate for the independent SCP: Secret Laboratory 14.2.9 server.
- Integrate gameplay, physics and security changes from the final parity branch.
- Add build version reporting and graceful Linux signal handling.
- Add native Windows and Linux packages with a loopback-only launch profile.
- Record remaining parity differences and the original-client acceptance checklist.
