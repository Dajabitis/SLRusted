# Night smoke report

The Commands branch reported a successful isolated smoke at commit `6738da7`.
The Effects branch reported a successful isolated smoke at commit `ccbf830`,
with both log and UDP readiness checks. These are historical branch results;
they do not establish the status of the integrated build. Run the smoke runner
on the integrated build and record its result separately.

The Client QA branch also reported a successful isolated smoke at its then-current
commit. Its runner used log readiness; this integrated runner retains the UDP probe.
