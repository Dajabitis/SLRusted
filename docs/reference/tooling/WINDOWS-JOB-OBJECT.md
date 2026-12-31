# Experimental Windows Job Object process guard

`tools/build/windows_job.py` is an explicit opt-in Windows x64 stage launcher.
It does not replace existing build commands, install a compiler, change the
system environment, or relax the external process guard. The normal build
profile remains unchanged. This source is not an acceptance certificate for
any release or for a different source revision.

## Why two independent checks?

A process-tree snapshot can miss a short-lived child or lose its ancestry
when the parent exits between snapshots. A PID is not an identity. A private,
unnamed job establishes kernel containment from `CreateProcessW` creation,
using `PROC_THREAD_ATTRIBUTE_JOB_LIST`, `CREATE_SUSPENDED`, and a separate
explicit stdio handle list. The launcher verifies exact image, job membership,
root PID plus creation FILETIME, and the one-member initial job accounting
before resuming the root. Descendants inherit the job. The job handle is not
inheritable; the only configured limit is KILL_ON_JOB_CLOSE, with neither
breakaway flag enabled. Failure of assignment, nested admission, or a required
query is an error, never a fallback to an ordinary subprocess.

An independent caller guard is still required: resource/lock/foreign process
checks, a strict global named-process snapshot, exact native tool-origin
checks, and caller-defined source/toolchain byte pins. The job cannot prove
that an unrelated process outside it is authorized. Do not waive VCTIP,
MSVC fallbacks, foreign processes, PID reuse, or missing identity data.

The private IO completion-port reader listens before the root is created.
`NEW_PROCESS` supplies a numeric PID only. The reader immediately opens a
query/synchronize-only process handle, independently verifies current live
membership, filetime, name and image, and retains that exact handle. A named
row may use this previously established identity after natural process exit;
a lost notification or an unbound/vanished PID never proves ownership. IOCP
notifications are best effort; aggregate accounting is not a full identity or
module-load trace. Unbound notices remain in the raw log, and an independently
observed unknown named identity still fails.

When a parent exits, the first immutable handle/accounting/PID-list snapshot
is taken before slower external callbacks. An observed unsignaled survivor,
unknown listed identity, or ambiguous positive active count fails. Subsequent
exit cannot erase that finding. The reader also records a sticky failure if
it itself captures an exact live non-root child after parent exit. Natural
success requires exit 0, zero accounting, no listed PID, all exact retained
handles signaled, independently empty global roster, no reader error, and no
forced cleanup. After a negative outcome the launcher cleans only its own
unnamed job (or its exact unadmitted suspended root handle); it does not
terminate anything merely because its PID/name was observed globally.

## Caller contract

Import `GuardPolicy`, `run_stage`, and `JobStageError` from `windows_job` in an
explicitly selected Windows profile runner. The opt-in profile must supply a
recent supported x64 Windows environment and `psutil`. No credentials or
ambient child environment are discovered by the launcher.

* `argv`, `executable`, `cwd`, `env`: exact canonical root executable and
  explicit argv/environment. The executable must be covered by the image
  policy. A root proxy such as the selected Python runner must also be pinned.
* `stdout`, `stderr`, `iocp_log`, `identity_log`, `receipt_path`: distinct
  fresh paths under existing canonical caller-controlled directories.
* `timeout`: finite positive seconds.
* `GuardPolicy.named_snapshot(known)` returns an iterable of exact `(pid,
  name, creation_time)` tuples. `known` is a set of exact `(pid, creation_time)`
  pairs already proven live. Return every relevant independently observed row;
  never skip an unknown row just because it has vanished. Fail on incomplete
  data. Empty global rosters are required before the stage and after closure.
* `GuardPolicy.resource_check(phase, root_pid)` checks the caller's independent
  exclusivity, resources and other process/WSL rules; raise on violation.
* `GuardPolicy.observe_owned(pid, created)` applies the existing independent
  image/provenance checks to that exact identity; raise on violation. It must
  not match a newly reused PID. The launcher checks prior live identity too.
* `GuardPolicy.verify_tools()` verifies the caller's exact source and toolchain
  pins before admission and after natural closure. `expected_images` binds
  casefolded names to absolute canonical paths. `exact_arguments` binds any
  constrained tool to exact argv (without executable; compared, never logged).
  The V7 monitored names (`clang-cl.exe`, `llvm-lib.exe`, `lld-link.exe`,
  `rustup.exe`, `rustfmt.exe`, `cargo-fmt.exe`) always require explicit image
  pins when actually encountered, including IOCP-only fast captures. An
  encountered rustup.exe also requires its exact approved argument policy.
  Experimental
  forbidden fallback names are always included, even if the caller passes a
  narrower set. Explicitly extend the list for additional restrictions.

Use a separate independently guarded outer stage for nested full-pipeline
admission. This helper cannot certify the caller's global snapshot policy or
pin validation by itself. It intentionally provides no general-purpose shell
command, arbitrary process assignment API, or automatic fallback.

On stage failure, catch `JobStageError` only to report its receipt, not to
continue as if successful. The receipt binds raw output and identity/IOCP log
SHA-256, root identity, natural/cleanup accounting, reader state and named
rejections. Preflight validation errors before stage admission produce no
stage result. A failure to prove cleanup or to stop the reader remains a
failure requiring independent closure checks before another stage starts.

## Deterministic regression suite

Run from the repository root (no build, process launch, network, or Windows API
needed by these tests):

```text
python -B -m unittest discover -s tools/build/tests -p test_windows_job.py -v
```

The pure controls cover exact short-lived members, reused PID/FILETIME,
parent-exit disappearance, foreign process, survivor, inaccessible identity,
forbidden fallback, notification-only identity, late captures, and sticky
post-parent survivor rejection. These tests are not physical containment or
compiler qualification. Before using a new revision for full acceptance, run
independent bounded own-process natural/negative-survivor/nested/breakaway/
fast-child probes and the actual guarded compiler and package/E2E stages.
Never force OS PID reuse or interfere with user/foreign processes to test it.
