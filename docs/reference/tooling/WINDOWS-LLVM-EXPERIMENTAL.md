# Experimental Windows LLVM profile (MSVC ABI)

This is an **opt-in local tooling profile**, not a change to the default
Windows build, Cargo release profile, Linux build, or hosted CI. It does
not install tools, download dependencies, modify the registry, or launch a
compiler. Do not select it automatically when the ordinary MSVC build fails.

## Fixed scope

The profile describes native Windows x86-64, Rust target
x86_64-pc-windows-msvc, with:

- LLVM 23.1.7 Windows x64: exact qualified clang-cl, llvm-lib and lld-link
  executable SHA-256 pins, using Microsoft headers and libraries.
- Rust 1.99.1 native MSVC toolchain and its installed rustfmt/clippy. Use
  the direct toolchain executables, not Rustup proxy fallback. The existing
  SDK generator may invoke the installed exact Rustup channel for rustfmt;
  no install/update is authorized.
- MSVC 14.44.35207 x64 headers/libraries and Windows SDK 10.0.26100.0
  x64/UCRT. The MSVC executable directory is deliberately not on PATH.
- .NET SDK 8.0.428, matching the source's strict
  slforge/global.json. Explicit local NuGet cache and restore sources only.

This version-specific profile is intentionally fail-closed. Qualify changes
to compiler, SDK, target, toolchain, inputs or command scope independently;
do not change the pins merely to make a run pass.

## Prepare a local manifest

1. Obtain the exact official LLVM archive and verify its publisher-supplied
   integrity/authenticity metadata before using its contents. Obtain the
   matching installed Rust, MSVC/SDK, .NET and Python/Git tools through
   their normal supported distribution channels. Do not auto-download from
   this profile.
2. Copy tools/build/windows_llvm_profile.example.json to a **private
   local file outside Git**. Replace all example roots/paths and placeholder
   SHA-256 values with locally approved canonical absolute paths and verified
   SHA-256 pins. The example is not an executable profile: placeholders
   deliberately fail validation.
3. Populate the explicit local NuGet cache with the independently approved
   package inputs, and enter their relative file SHA-256 pins in
   nuget_files. Use a dedicated approved cache; do not silently select the
   account's default cache or a remote feed. Preserve package provenance and
   actual restore graph evidence separately. The manifest file pins express
   the fixture's approved subset; they do not prove complete dependency
   closure or publisher trust by themselves.
4. Save the independently reviewed manifest's SHA-256 before use. The
   caller supplies that digest explicitly. A digest calculated from an
   unreviewed download or unreviewed local file is not independent approval.
   No local manifest, real machine paths, credentials, protected assets,
   original game material or private acceptance receipts belong in Git.

Paths must be canonical, absolute, local drive paths, non-reparse, and
match the exact configured layout. The selected MSVC and SDK files include
pinned anchor headers/libraries, and the .NET tooling includes pinned NuGet
assemblies. These anchor pins are not a complete DLL/module-origin trace;
the caller's separate strict process/tool proof still applies.

## Use from an explicitly owned runner

Use Python 3.11+ on native Windows x64 (the accepted local profile used
Python 3.13). Construction only creates a new, empty private output root
with its own home, AppData/Local and AppData/Roaming, temp, NuGet cache
directories and local-only NuGet.Config. The checkout, Cargo target cache
and private output root must already exist, be distinct and separate from
the user's profile or installed/input roots. Choose the writable locations
and resource floors according to the operator's active resource policy.

The module is available as tools/build/windows_llvm_profile.py. Its
entry points for a runner are:

    from pathlib import Path
    from windows_llvm_profile import (
        load_profile, build_environment, known_folder_command,
    )

    profile = load_profile(local_manifest, reviewed_manifest_sha256)
    env = build_environment(
        profile, source=checkout, target_dir=cargo_target,
        private_root=empty_private_dir, jobs=2,
    )
    preflight_argv = known_folder_command(profile, env)
    cargo = profile.tool("cargo")

Here the four Path-valued inputs and the approved manifest digest are
provided by the caller. No ambient PATH, credentials or application
variables are copied; standard Windows folders are compared with the
current-token Known Folder API, not inferred from arbitrary environment
strings. The caller must launch the returned preflight command with the
returned environment in a fresh, strictly owned subprocess. Require rc 0
and its status PASS with flags 0, current_token true, and exact_private
true for both local and roaming folders. A cached result from the calling
process or a matching environment string is not sufficient. A mismatch
is a blocker; never redirect the account's real Windows folders, fabricate
a NuGet migration sentinel, or fall back to the real profile.

Run subsequent exact tools using their pinned absolute paths. On Windows,
do not assume that a child's environment PATH alone controls initial
CreateProcess executable selection. The caller must own the complete
process/job, receipts, output freshness, resource and external competitor
checks. Retain the actual tool-origin evidence and do not treat profile
construction as compilation success.

For native Cargo use --locked --offline and jobs no greater than two.
The profile fixes the target-specific linker, compiler and archiver
variables and the single target spelling of --no-default-config for
clang-cl. Do not provide an explicit Cargo --target for this host-as-target
profile: doing so can select different host build-script/proc-macro linker
settings. Never introduce generic compiler flags, alternate compiler
wrappers or MSVC fallback. The release optimization profile remains
unchanged.

NuGet package sources, fallback folders and local package cache are explicit.
The generated restore policy disables remote NuGet audit for this offline
scope; no remote vulnerability-audit result is claimed. This configuration
is not an OS network sandbox. Run only the authorized offline commands,
check actual restore graphs against the approved local cache and preserve
the source inputs. A package miss must fail rather than use an ambient or
network source.

## Validation boundary

Run the pure controls from the repository root:

    python -I -B -m unittest discover -s tools/build/tests -p test_windows_llvm_profile.py -v

These controls use synthetic files and do not execute external tools.
The previously accepted private experimental profile was physically used
for the exact base revision 8af5f42d for Windows quality/Core and scoped
private package/clean-install E2E; that earlier evidence does not
automatically qualify this new repository-native module or a new source
revision. Test this tooling under a separate approved local slot. Preserve
historical failures, exact command and tool identities, raw output, and
natural/forced closure evidence. No claim of whole-system process tracing,
cross-platform binary identity, full gameplay parity, original-client
verification, publication or Windows default-toolchain replacement is
made by this experimental profile.
