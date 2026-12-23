# Stage 7 backup — CLI-on-real-project and template packaging validation

Prepared during Stage 6 authoring. **No CLI build, dotnet build, pack, server
start or template runtime test has been executed here.** All steps below are for
the Stage 7 window after the Lead records the slot. The CLI itself lives in the
DX checkout, not in this NextGen worktree:

- CLI: `SLForge-DX/tools/slforge-cli/slforge.py`
- templates: `SLForge-DX/templates/plugins/`
- invocation root: the DX checkout (`python tools/slforge-cli/slforge.py ...`)

The CLI is a Python-standard-library developer layer over the existing plugin
contract: `new → build → pack (.sfpkg) → validate`. It is not a loader and never
executes an assembly. Its README is authoritative for options and exit codes:
`SLForge-DX/tools/slforge-cli/README.md`.

## A. Read-only preflight (safe before the slot opens)

From the DX checkout:

```powershell
python tools/slforge-cli/slforge.py info --json
python tools/slforge-cli/slforge.py doctor --json
```

Check:

- nine templates are listed; eight are `ready` and `custom-roles` is `proposed`;
- the SDK project path resolves in the DX checkout;
- the CLI reports its own limitations honestly (no load, no execution, no
  installation).

`doctor` is read-only and is not a substitute for a real server load.

## B. CLI on a real project (after the build slot opens)

Use the lab itself as the "real project" input, not only a generated hello-world:

1. Build the lab through `slforge/lab/scripts/build-lab.ps1 -AuthorizeHeavyBuild`.
2. Create a flat CLI input directory for a **simple** package:
   - copy `plugins/WelcomePlugin/plugin.json`, `WelcomePlugin.dll` (and `.pdb` if
     present) into `<probe>/WelcomePlugin`;
   - run `validate` on that flat directory.
3. Validate and pack a package with declarations:

   ```powershell
   # DamageController has shared NextGen assemblies.
   python tools/slforge-cli/slforge.py validate <probe>\DamageController --json
   python tools/slforge-cli/slforge.py pack <probe>\DamageController --out <probe>\DamageController.sfpkg
   python tools/slforge-cli/slforge.py validate <probe>\DamageController.sfpkg --json
   ```

   The flat directory must contain `plugin.json`, the entry DLL, and the declared
   `SLForge.NextGen.Runtime.dll` / `SLForge.NextGen.Contracts.dll`. The CLI treats
   missing shared assemblies as warnings, not errors — **read the warnings** and
   do not call a package ready because the exit code was 0.

4. Validate the bus pair:

   - `PluginCommunication` and `PluginCommunicationConsumer` each need their own
     flat directory, the entry DLL and `SLForge.Lab.Contracts.dll`;
   - both manifests declare the shared contract and the consumer declares the
     provider dependency;
   - the provider and consumer are still separate packages; `pack` must not
     merge them.

5. Pack a clean directory and compare the archive's `plugin.json` and payload
   with the sidecar staging. The CLI's `.sfpkg` is a deterministic ZIP of flat
   entries; the server's Q-05 load path is a sidecar folder. Do not assume an
   archive is loadable by `slforge load` without checking how the host's
   configured package root handles `.sfpkg` extraction.

6. Record CLI exit codes and JSON for:
   - a valid manifest;
   - a deliberately invalid manifest (for example `apiVersion: 1` or
     `SLForge.SDK.dll` in `sharedAssemblies`);
   - missing entry assembly;
   - missing declared shared assembly (warning expected).

   This proves the CLI rejects/accepts for the intended reasons instead of only
   returning "ok".

7. Do a real loader round-trip on the packages that passed the CLI checks:
   install into the loopback package root, `slforge load`, `list`, exercise one
   command, `unload`. CLI validation alone is not loader acceptance.

## C. Template packaging validation (after the build slot opens)

Use the shipped catalog, not fixtures, so the evidence covers what users get:

1. `info --json` to record the catalog and statuses.
2. For every `ready` template, scaffold into a **temporary** directory outside
   the production plugin root:

   ```powershell
   python tools/slforge-cli/slforge.py new lab.<template> --template <template> `
     --out <temp>\lab.<template> --json
   ```

   Include `custom-roles` only with `--allow-proposed`, and record that it is a
   proposed template.
3. Before building, run `validate` on the generated directory and record the
   expected `ENTRY_ASSEMBLY_MISSING` error (exit `1`): the scaffold does not
   build, so the manifest's entry DLL is not present yet.
4. Build each generated project with the CLI `build` command and the local SDK;
   copy the entry DLL next to `plugin.json` (plus shared contracts if a template
   declares them); run `validate` and `pack`, then `validate` the archive.
5. Install one representative of each template category into the loopback root,
   load it with the real server, invoke at least one generated command (or the
   generator's documented behavior), and unload it. Record the logs.
6. Confirm generated `plugin.json` uses `apiVersion: 2`, has no `SLForge.SDK.dll`
   in `sharedAssemblies`, and that the generated project references the SDK
   project rather than a package.
7. Note any template/CLI gap found. Do not patch the CLI or templates in this
   stage without a separate scope; report it to the Lead.

## D. Cross-check with the Stage 6 lab

The lab and CLI are complementary:

| Check | Stage 6 lab | CLI |
| --- | --- | --- |
| Source kind | Real multi-plugin project, constrained to public SDK | Scaffold + flat package validator |
| Manifest validation | `scripts/verify-static.ps1` | `validate`, `info`, `doctor` |
| Build | Guarded dotnet build against the in-tree SDK project | `build` (wraps dotnet) |
| Archive | none | deterministic `.sfpkg` |
| Loader/runtime | real loopback server and operator scenarios | not applicable |

A disagreement between CLI validation and loader acceptance is a finding. The
host contract wins, but record the exact manifest and CLI version.

## E. Constraints repeated

- No heavy build/pack/server/template run in the authoring pass.
- No public server, public client or non-loopback bind.
- No production runtime or template/CLI modifications from this lab.
- No commit, push, merge or release.

## F. Related DX note (Q-DX-07)

The Lead changed `SLForge-DX/slforge/tests/GeneratedPluginHostWitness/run-sample.ps1`
from `#requires -Version 7.0` to Windows PowerShell 5.1 compatibility, to unblock
the witness without installing PowerShell 7. The script is intended for the
next DX commit and must be exercised under Windows PowerShell 5.1 when the slot
opens. This Stage 6 lab does not run that witness and makes no edit to it.
