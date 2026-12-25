# SLForge CLI (`tools/slforge-cli`)

A small, Python 3 standard-library-only developer CLI for managed SLForge plugins:

```text
new → build (wraps the .NET SDK) → pack (.sfpkg) → validate
```

It is a developer convenience layer over the existing plugin contract. It does
not add runtime features and it is not a plugin loader.

- **Python:** 3.9+ (tested with 3.13.13), no third-party packages.
- **Qualified managed build:** .NET SDK 8.0.428 exactly (see source
  `slforge/global.json`). Confirm the version using `dotnet --version` in the
  intended build context. A matching server runtime, including a kit-local
  private runtime, does not install an SDK. Other SDK versions are not covered
  by this reproducibility qualification. See the Windows symlink test
  prerequisite below; Developer Mode is not a server runtime requirement.
- **Authoritative invocation** (from the repository root):

  ```powershell
  python tools/slforge-cli/slforge.py <command> [options]
  ```

- **Read-only commands:** `validate`, `doctor`, `info`. They never write, and
  no command ever loads or executes a plugin assembly.
- **Never commits, pushes, installs or releases anything.**

## Quick start

```powershell
# 1. Scaffold a plugin from a repository template (no build is performed).
python tools/slforge-cli/slforge.py new example.hello --template hello-world

# 2. Build the generated project with the local .NET SDK (not run by the CLI tests).
python tools/slforge-cli/slforge.py build --project .\example.hello

# 3. Copy the built entry DLL next to plugin.json in a flat directory, then validate it.
python tools/slforge-cli/slforge.py validate .\example.hello

# 4. Pack the built directory as a deterministic .sfpkg.
python tools/slforge-cli/slforge.py pack .\example.hello --out .\example.hello.sfpkg

# 5. Verify the archive again (read-only, no extraction).
python tools/slforge-cli/slforge.py validate .\example.hello.sfpkg
```

`build` runs `dotnet build`, which normally emits the entry DLL under the
project's `bin/<Configuration>/<TargetFramework>/` directory. The host install
layout is **flat**: `plugin.json` and the entry DLL (plus any other payload
files) must sit side by side in one plugin directory. Copy the built DLL next to
`plugin.json` before `validate`/`pack`; `pack` does not search `bin/`.

All commands accept `--json` for machine-readable output. Exit codes are
stable regardless of `--json`:

| Exit | Meaning |
| --- | --- |
| `0` | Success (for `doctor`, no `error` checks; warnings may be present). |
| `1` | The requested operation failed (invalid input, failed validation, dotnet build failed, etc.). |
| `2` | Usage error: missing/invalid command-line arguments (argparse). |
| `3` | A prerequisite is unavailable: `dotnet` was not found for `build`. With `--dry-run` the report is still produced and `ok` may be `true`, but the exit code is `3`. |

On failure with `--json`, the object has `"ok": false` and an `error` object
(`code`, `message`, optional `details`). Errors are not Python tracebacks.

## Commands

### `new` — scaffold from a template

```text
python tools/slforge-cli/slforge.py new <plugin-id> --template <template-id>
    [--name <display-name>] [--namespace <Root.Namespace>]
    [--entry-type <SimpleClassName>] [--sdk <path-to-SLForge.SDK.csproj>]
    [--out <directory>] [--templates-root <dir>]
    [--allow-proposed] [--force] [--json]
```

- `<plugin-id>` may also be given as `--id`. Ids follow the host rules:
  non-empty, not `.`/`..`, at most 128 UTF-8 bytes, no whitespace, control
  characters, `/` or `\`.
- `--template` is required. Templates are read from `templates/plugins/<id>/`
  in the repository checkout, or from `--templates-root`.
- `--out` defaults to `./<plugin-id>`. The output directory must be empty or
  absent. `--force` overwrites regular template files and leaves unrelated
  existing files alone. Scaffold output refuses symbolic links, Windows directory
  junctions, and multiply-linked files before writing.
- `--name` defaults to the plugin id. It is **C#-string-escaped** before
  substitution, because templates embed `{{PLUGIN_NAME}}` inside C# string
  literals (`\`, `"`, CR, LF, tab, NUL and other control characters). A name
  with quotes will therefore show the escapes in generated source/README.
- `--namespace` must be a dot-separated C# namespace; `--entry-type` must be a
  **simple** C# class identifier. Defaults: `root.namespace` → `Root.Namespace`,
  and a class name formed from the id plus `Plugin` (e.g. `example.hello` →
  `ExampleHelloPlugin`). Numeric-leading components receive an underscore,
  e.g. `123.first` becomes `_123.First._123FirstPlugin`; explicit C# reserved
  keywords are refused.
- `--sdk` defaults to `slforge/SLForge.SDK/SLForge.SDK.csproj` in this
  checkout. The generated project references it by a forward-slash path
  relative to the output directory, or by an absolute path when the output is
  on a different drive/volume. The SDK file must exist. Literal XML
  metacharacters in project reference paths are escaped in the generated XML.
  A generated SDK reference containing `;`, `%`, `$`, `*`, `?` or `@(` is
  refused before writing because MSBuild may interpret it as syntax.
  `--sdk` also accepts an exported `SLForge.SDK.dll` from the SDK kit: the
  generated project then contains a `Reference` with a `HintPath` to that
  assembly (`Private=false`) instead of a project reference.
- `--templates-root` overrides `templates/plugins` for local development and
  tests.
- **Proposed templates are gated:** a `template.json` with `"status":
  "proposed"` is refused unless `--allow-proposed` is passed. Generated files
  for such templates are marked `PROPOSED` by the template itself.
- Rendering is all-or-nothing: every template file is rendered and the
  generated `plugin.json` is validated before the output directory is created.
  A failed render/validation leaves no partial output.
- `template.json` is metadata and is never copied. Files without placeholders
  are copied byte-for-byte; a binary file containing `{{...}}`-style
  placeholders is refused rather than mangled.
- No build is performed. A warning is expected on a freshly scaffolded project
  because the entry DLL does not exist yet.
- If a template is missing `plugin.json`, a warning is reported (templates are
  expected to provide one that satisfies API 2).

Supported placeholders are fixed: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`,
`{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`. Templates describe
them in `template.json` as either `NAME` or `{{NAME}}`.

Templates available at runtime are those under `templates/plugins`; use `info`
for the current list and statuses. The shipped catalog is complete: nine
templates, eight `ready` and one `proposed`:

| Template id | Status |
| --- | --- |
| `configuration` | ready |
| `custom-commands` | ready |
| `custom-items` | ready |
| `custom-roles` | proposed (`--allow-proposed` required) |
| `damage-modifier` | ready |
| `hello-world` | ready |
| `player-events` | ready |
| `plugin-services` | ready |
| `scheduler` | ready |

`info --json` remains authoritative for the catalog in a given checkout. This
CLI's tests use their own fixtures so they do not depend on the shipped set.

### `build` — the only command that runs dotnet

```text
python tools/slforge-cli/slforge.py build [--project <dir|.csproj>]
    [--project-file <name.csproj>] [--configuration Debug|Release]
    [--skip-restore] [--dry-run] [--json]
```

- Defaults to the current directory; finds the single `.csproj` there or takes
  `--project-file` / a `.csproj` path. The project file must be inside the
  selected project directory.
- Runs `dotnet build <csproj> -c <Debug|Release> --nologo`, adding
  `--no-restore` for `--skip-restore`. It captures stdout/stderr and forwards
  the result; it does not load the built assembly.
- `--dry-run` reports the resolved project, the planned command and whether
  `dotnet` is on `PATH` without executing anything. It exits `3` when `dotnet`
  is missing. `--sdk` is accepted for symmetry but ignored (the SDK is resolved
  by the project file).
- Missing `dotnet` returns exit `3` and never claims a build happened.
- `build` does not create a `.sfpkg`.
- **Runtime status in this change window:** the code path is implemented and
  tested only for no-dotnet/`--dry-run`/bad-project behavior. A real
  compilation was intentionally not run; the .NET build itself is outside this
  Python-only test window.

### `pack` — deterministic `.sfpkg`

```text
python tools/slforge-cli/slforge.py pack <plugin-dir> [--out <file.sfpkg>] [--json]
```

- Input must be a valid plugin directory: flat, regular files only, with
  `plugin.json` and the built `entryAssembly` file (case-insensitively matching
  the manifest name). Subdirectories, symlinks, hard-linked files (`st_nlink >
  1`) and unsafe names are refused.
- `--out` defaults to `./<plugin-id>.sfpkg` and must end in `.sfpkg`. The output
  may not be inside the input directory. Output is written atomically (temp
  file + replace) and read back and verified before success is reported.
- Archive is a ZIP with **only** flat, validated entries; `plugin.json` must
  pass the API 2 rules. Entries are sorted by name; a fixed DOS timestamp
  (1980-01-01 00:00:00), fixed regular-file mode `0644`, `create_system=3`
  (Unix) and deterministic DEFLATE level 9 are used. Packing the same payload
  gives byte-identical archives. No host-specific metadata (mtime, owner,
  platform modes) leaks into the archive.
- Path rules reject absolute paths, drive/stream names (`C:`, `:`), `..`
  traversal, NUL, trailing dot/space, Windows reserved device names, nested
  paths, duplicate names and case-insensitive collisions. `.sfpkg` validation
  applies the same rules to member names plus symlink and directory entries.
- `.sfpkg` is a **distribution artifact only**: the host does not load it
  directly. Installers extract the flat entries into a plugin directory where
  the host loads `plugin.json` and the entry DLL. This CLI never extracts an
  archive and never loads assemblies.

### `validate` — read-only static checks

```text
python tools/slforge-cli/slforge.py validate <plugin-dir | plugin.json | file.sfpkg>
    [--manifest-only] [--json]
```

- Directory: checks the manifest **and** that the declared entry DLL exists as a
  direct child. `--manifest-only` checks only `plugin.json` and skips payload
  checks (useful for a freshly scaffolded project before the first build).
- `plugin.json`: validates the manifest alone.
- `.sfpkg`: validates the manifest and every archive member's name/type/duplicate
  rules; it never extracts to disk and never loads anything. Nested directories,
  symlinks and case collisions are errors.
- The manifest rules mirror the host (`PackageManifest.cs`) for field names,
  types, ids, DLL leaves, dependencies and shared assemblies. Some rules are
  deliberately **stricter** than the host, matching the manifest tool:
  unknown fields are refused (API 2 has exactly six fields), self-dependencies
  and `SLForge.SDK.dll` in `sharedAssemblies` are refused, and the entry
  assembly must be a `.dll` leaf.
- Missing declared `sharedAssemblies` are reported as **warnings**, not errors:
  shared DLLs may legitimately come from dependency roots. A missing entry DLL
  in a plugin directory is an error unless `--manifest-only`.
- The manifest file limit is 64 KiB (host limit). JSON field names are matched
  case-insensitively like the host; duplicate fields (case-insensitive) are
  refused.
- Exit code `0` means valid, `1` means invalid or unreadable.

### `doctor` — read-only environment report

```text
python tools/slforge-cli/slforge.py doctor [--templates-root <dir>] [--json]
```

Reports Python version, CLI path, repository root, template count (ready /
proposed), SDK project presence, whether `dotnet` is on `PATH`, the manifest API
version, archive format, the Rust static-linking rule and the no-assembly-loading
rule. Missing optional prerequisites are `warn`, not failure; `doctor` exits `0`
unless it finds an `error` check. It never invokes `dotnet`.

### `info` — capability description

```text
python tools/slforge-cli/slforge.py info [--templates-root <dir>] [--json]
```

Prints the CLI version, commands, supported manifest fields and API version,
supported placeholders, discovered templates and their statuses, default SDK
path, and packaging/assembly-loading statements. Read-only; does not touch the
network, `dotnet` or any plugin.

## Plugin contract this CLI enforces

`plugin.json` uses the API 2 schema, with exactly these six fields:

```json
{
  "id": "example.hello",
  "entryAssembly": "ExampleHelloPlugin.dll",
  "entryType": "Example.Hello.ExampleHelloPlugin",
  "apiVersion": 2,
  "dependencies": ["example.base"],
  "sharedAssemblies": ["Shared.Lib.dll"]
}
```

- Required: `id`, `entryAssembly`, `entryType`, `apiVersion`.
- `apiVersion` must be the integer `2`.
- `id`: host rules above; no self-dependency.
- `entryAssembly`: a `.dll` file name leaf; the DLL must be a direct sibling of
  `plugin.json` for the flat directory install layout.
- `entryType`: non-empty CLR type name (template convention:
  `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`, where `{{ENTRY_TYPE}}` is the simple C#
  class name).
- `dependencies` / `sharedAssemblies` may be omitted or `null` (treated as
  empty). Dependencies are valid ids without duplicates. Shared assemblies are
  `.dll` leaves, unique case-insensitively, and must not include
  `SLForge.SDK.dll`.
- Unknown fields are rejected by this CLI. There is no `runtime`, `permissions`,
  `trust`, lifecycle or dynamic-Rust manifest section.
- **Rust plugins are statically integrated** and are not dynamically packaged,
  described or loaded by this CLI. `.sfpkg` is for managed plugins only.
- The template contract includes `template.json` metadata
  (`schemaVersion`, `id`, `title`, `description`, `category`, `status`,
  `prompt`, `placeholders`, optional `notes`; unknown fields refused). Only
  `ready` templates are usable without `--allow-proposed`.

## Tests

The tests only execute Python and never run `dotnet`, `cargo`, a game/server or
plugin code. `build` is tested with `--dry-run`, a sabotaged/empty `PATH`, and
invalid project paths; the CLI's no-assembly-loading behavior is exercised with a
non-PE placeholder DLL that still validates because it is never loaded.

```powershell
python -B -m unittest discover -s tools/slforge-cli/tests -v
```

`-B` (and `PYTHONDONTWRITEBYTECODE=1`) keeps the test run from leaving
`__pycache__` directories in the tree; the test module also sets
`sys.dont_write_bytecode` before importing the CLI.

Coverage:

- manifest validation: valid/minimal/BOM/case-insensitive fields, apiVersion,
  missing/unknown/duplicate fields, id rules, entry DLL leaf, dependencies,
  shared assemblies, size limit;
- packaging security: traversal, absolute/drive paths, reserved names, nested
  paths, case collisions, duplicates, symlinks, hard-linked files and
  directory entries in directories and `.sfpkg` archives;
- determinism: fixed timestamps/permissions/order and byte-identical archives
  across repeated pack runs and reordered inputs;
- templates: real placeholder substitution, binary pass-through, unknown and
  binary placeholders, proposed gating, invalid rendered manifest leaves no
  partial output, C# escaping of names, generated project wiring, deterministic
  `new` output, local fixture templates;
- shipped templates: all nine contain the inert `SLForgeAnalyzersProject` opt-in
  block; generation leaves the conditional analyzer reference inactive and still
  emits only the SDK project reference;
- command smoke: exit codes, JSON/human output, read-only checks, dotnet
  unavailability (`3`), usage errors (`2`), manifest-only and full validation,
  pack→validate round trip, non-PE DLL acceptance.

### Windows full developer-tool acceptance

The complete CLI test suite requires both file and directory symbolic links to
be creatable by the ordinary, non-elevated Python test process. On supported
Windows versions, the standard **Developer Mode** setting permits this without
running the tests as Administrator. Enable it on the development/test PC via
Windows Settings (search for Developer Mode); see the official
[Microsoft instructions](https://learn.microsoft.com/en-us/windows/advanced-settings/developer-mode)
and [Python `os.symlink` documentation](https://docs.python.org/3/library/os.html#os.symlink).
Developer Mode is a prerequisite for this full Windows test environment, not
for running the production SLRusted server. Device Portal, Device Discovery,
SSH/remote deployment, elevated test execution and security-policy bypasses
are not needed for this suite.

If symbolic-link creation reports `WinError 1314` (missing privilege), the
file-link and directory-link cases are **BLOCKED** on that host. Record their
explicit skip reasons and the actual executed count; a skipped case does not
count as PASS. Do not waive these checks or substitute a different link type.
Complete acceptance requires both cases to actually pass, with no skipped
tests in the CLI suite. Other tests may still be run and reported separately.
Test fixtures live in `tests/fixtures/templates/` and are not shipped product
templates. Most tests use synthetic directories and fixture templates; the
`info` smoke test reads the shipped catalog, and the analyzer-opt-in tests read
all nine shipped `templates/plugins/*/Plugin.csproj` files and generate each
template into a temporary directory. No test compiles a generated plugin or
loads an analyzer. Real generated-template build and host-load evidence remains
a separate runtime gate (Q-DX-07), not CLI test coverage.

## Optional local analyzer review

All nine templates include an inert-by-default `SLForgeAnalyzersProject` opt-in
block. With the property unset, the conditional analyzer ProjectReference is
skipped and generated builds are unchanged; no package feed is assumed. To opt
in, use the local analyzer project path (from the repository root in
PowerShell):

```powershell
$analyzer = (Resolve-Path 'slforge/analyzers/SLForge.Analyzers/SLForge.Analyzers.csproj').Path
dotnet build <generated-plugin-folder> -c Release "-p:SLForgeAnalyzersProject=$analyzer"
```

`slforge build` does not forward arbitrary MSBuild properties, so this opt-in
uses direct `dotnet build`. See the [analyzer README](../../slforge/analyzers/README.md).

**Verification status:** the template block is statically tested by this suite;
compiler diagnostics from a generated plugin are **NOT RUN**, and no `dotnet
build` was performed for this wiring.

## Limitations and non-goals

- No `install`, `run`, publish, release or marketplace command; installation and
  execution belong to the host.
- No plugin assembly is loaded, reflected on, or executed — by design, not a
  gap. A `.dll` that merely exists and matches the manifest name is accepted
  statically.
- `validate`/`pack` are static: they prove the manifest and flat layout, not
  that the managed code will load at runtime. Host loading and runtime behavior
  are verified by the host workstream.
- `new`/templates do not compile; `build` requires a locally installed .NET SDK
  and is a thin wrapper. Real compilation was not exercised in this change
  window.
- This checkout provides no `dotnet pack` package target or `.nupkg` for the
  SDK. Generated projects reference `slforge/SLForge.SDK/SLForge.SDK.csproj`
  through a relative project reference (override with `--sdk`), and
  `SLForge.NextGen.Runtime`/`SLForge.NextGen.Contracts` remain separate
  non-packable projects. Package-based plugin authoring is not a supported
  path yet.
- `pack` does not discover binaries in `bin/`; the caller places the entry DLL
  and other payload files in a flat directory first.
- Deterministic archives deliberately drop wall-clock timestamps and host
  permissions; the `.sfpkg` is not a full backup of arbitrary file metadata.
- Archive checks are static path/name checks; the CLI never extracts untrusted
  archives, so it cannot discover symlink targets or post-extraction collisions.
- Symbolic-link and hard-link rejection is best-effort based on the host
  filesystem's link metadata; creating symlinks in tests may be skipped on Windows without the
  required privilege.
- The shipped template catalog is owned elsewhere; it is complete at the time
  of writing (nine templates: eight ready, `custom-roles` proposed), and
  `info --json` is authoritative for what exists in a given checkout.
