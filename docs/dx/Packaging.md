# Packaging and installation

> **Evidence.** The manifest contract was read from
> [`PackageManifest.cs`](../../slforge/PackageModel/PackageManifest.cs), the
> sidecar loader from
> [`SidecarPackages.cs`](../../slforge/greenfield/SLForge.Host.Packages/SidecarPackages.cs),
> and the CLI from `tools/slforge-cli/slforge.py` (with its `--help` output
> checked). STATIC VERIFIED; no package was installed or loaded at runtime by
> this DX work.

There are two separate things called "packaging":

- the **install layout** the host actually loads — an entry assembly and
  `plugin.json` side by side in a plugin directory; and
- an **`.sfpkg` archive** the DX CLI can build and validate — a distribution
  artifact only. The host does not install or load `.sfpkg` files.

Rust plugins are statically linked and do not use this manifest, layout or
archive format. There is no dynamic Rust plugin ABI.

## API 2 manifest

`plugin.json` is UTF-8 JSON with these six fields:

```json
{
  "id": "example.hello",
  "entryAssembly": "ExampleHelloPlugin.dll",
  "entryType": "Example.Hello.ExampleHelloPlugin",
  "apiVersion": 2,
  "dependencies": [],
  "sharedAssemblies": []
}
```

| Field | Rules |
|---|---|
| `id` | Required, unique host-wide. At most 128 UTF-8 bytes; no whitespace or control characters; no `/` or `\`; not `.` or `..`. |
| `entryAssembly` | Required `.dll` leaf name; no `/`, `\` or `:`. Must be the built entry assembly and sit next to `plugin.json`. |
| `entryType` | Required CLR full type name (`Namespace.Type`), including the namespace. The type must satisfy the entry requirements in [Plugin Lifecycle](Plugin-Lifecycle.md). |
| `apiVersion` | Must be `2`. API 1 manifests are refused; recompile against the current SDK. |
| `dependencies` | Array of plugin IDs that must already be loaded/active when this plugin loads. No duplicates. Load dependencies first. |
| `sharedAssemblies` | Array of bare `.dll` names, unique case-insensitively. Each declared file must be found in a configured installation dependency root (the installation scope's `dependencies` path) or the plugin's own directory. |

Field names are read case-insensitively. Unknown fields are not part of the
contract — do not rely on them; use exactly the six fields above. Duplicate
fields are rejected. The CLI validator is deliberately stricter than the host
in a few places: it also refuses unknown fields, self-dependencies and
`SLForge.SDK.dll` in `sharedAssemblies`; missing declared shared assemblies are
warnings there because they may come from dependency roots. A manifest may be
at most 64 KiB.

`dependencies` are **plugin IDs**, not arbitrary package names or file paths. At
load time the host requires each named plugin to be active; a missing, duplicate
or self-referencing dependency is refused. Plan an unload order where dependents
stop before the plugins they require.

`sharedAssemblies` makes a dependency assembly a process-lifetime shared contract
rather than a private, per-plugin copy. The host loads those assemblies into a
non-collectible shared load context, so treat a shared assembly as pinned for the
host process; do not ship different versions of the same shared contract under
one ID. Do not list `SLForge.SDK.dll`: the SDK is the platform contract and must
not be shipped privately with a plugin. Shared-assembly lookup is separate from
manifest `dependencies` (which are plugin IDs): the host searches each configured
installation dependency root and then the plugin's own directory, never an
arbitrary plugin's folder unless that folder is configured as a dependency root.

## Install layout

The host loads sidecar packages from a versioned layout:

```
<SLForge data root>/plugins/<port>/<PluginDir>/
    plugin.json
    <entry assembly>.dll
    <optional private dependency DLLs>
```

and configuration under `<SLForge data root>/configs/<port>/<PluginDir>/`. The
quickstart in this checkout gives the concrete server-data path as
`<AppData>/SLForge/plugins/<port>/<PluginDir>/`; confirm the root for your
installation in the host/operator docs. The plugin's `id` is the stable
operator-facing handle; the leaf directory name is how `load` resolves an
unambiguous sidecar.

- Copy the **entry DLL** and the **source `plugin.json`** as direct siblings.
  Do not put them in subdirectories.
- Keep the manifest's assembly name, entry type and class/namespace in sync with
  the built DLL.
- You may copy private dependency DLLs beside them. PDB and `.deps.json` files
  are ignored for the matching assembly; other unexpected non-DLL entries are
  refused. Do not copy the whole build output blindly.
- Do not copy `SLForge.SDK.dll` into the plugin directory.
- Install only trusted code. Plugins run in-process; the loader's ownership and
  load-context checks are not a sandbox.

## Build and package with the CLI

Requires Python 3 (the tool reports the interpreter version and requires at
least 3.9) and, for `build`, a .NET SDK with `dotnet` on `PATH`. The CLI never
loads plugin assemblies. Run it from the repository root:

```powershell
python -I tools/slforge-cli/slforge.py doctor
python -I tools/slforge-cli/slforge.py new example.hello --template hello-world --out ./example.hello
python -I tools/slforge-cli/slforge.py build --project ./example.hello --configuration Release
```

`new` defaults to the repository SDK project and to a relative `./<plugin-id>`
output directory. It derives the namespace `Example.Hello` and the simple class
name `ExampleHelloPlugin` for ID `example.hello` (manifest entry type
`Example.Hello.ExampleHelloPlugin`) unless you override `--namespace` /
`--entry-type`. It performs no build. It refuses to write into a non-empty
directory without `--force`, and it refuses symlinked outputs.

After the build, the entry assembly is at
`example.hello/bin/Release/net8.0/<EntryType>.dll`. Stage a directory with that
DLL and the source `plugin.json` as siblings, then validate and (optionally)
archive:

```powershell
python -I tools/slforge-cli/slforge.py validate ./example.hello-install
python -I tools/slforge-cli/slforge.py pack ./example.hello-install --out ./example.hello.sfpkg
python -I tools/slforge-cli/slforge.py validate ./example.hello.sfpkg
```

- `validate <target>` is read-only and accepts a plugin directory, a
  `plugin.json` or an `.sfpkg`. A full directory validation requires the entry
  DLL to be present; pass `--manifest-only` before the build. It never extracts
  an archive and never loads an assembly.
- `pack <plugin_dir>` needs the flat directory with the manifest and built entry
  assembly already side by side; it does not search `bin/`. `--out` defaults to
  `./<plugin-id>.sfpkg`, must end in `.sfpkg` and must not be inside the input
  directory. It produces a deterministic ZIP (`.sfpkg`) and does not execute
  plugin code.
- Exit codes: `0` success, `1` failure/invalid, `2` usage error, `3` a
  prerequisite is unavailable (`dotnet` missing for `build`). Both `validate`
  and `pack` support `--json`; on failure the JSON object has `ok: false` and an
  `error` object. Prefer parsing `--json` in automation rather than scraping
  human output.
- The CLI's `new` accepts `--allow-proposed` only for PROPOSED templates (for
  example `custom-roles`, which is documentation-only and does not create custom
  roles). Do not treat that scaffold as feature support.

For the full template list, read
[`templates/plugins/README.md`](../../templates/plugins/README.md) and run
`python -I tools/slforge-cli/slforge.py info`.

## `.sfpkg` is distribution-only

The archive is a delivery and integrity-checking convenience for the DX
workflow. Installing it requires extracting the package into the sibling layout
above, then loading that directory through the host's normal operator flow.
There is no in-host `.sfpkg` loader; an archive dropped into the plugins
directory is not a plugin.

The archive is a deterministic ZIP and validation rejects unsafe members such as
absolute paths, traversal components, symlinks, duplicate names or case-colliding
names. Validation does not load assemblies, so passing `validate` is not a
runtime guarantee.

## Dependencies and shared assemblies — practical guidance

- Keep the dependency graph shallow and declare direct plugin dependencies only.
- Load base/library plugins before plugins that declare them.
- Shared assemblies should be small, versioned contracts produced by one owner;
  avoid ad-hoc sharing of a plugin's private implementation.
- Unload dependents before unloading a dependency. Reloading a dependency
  under a still-loaded dependent is not a supported pattern here.

## Common failures

| Symptom | Likely cause |
|---|---|
| Plugin will not load; API version message | Manifest `apiVersion` is not `2`. |
| Entry type not found / not a plugin | Namespace or type name mismatch, type not assignable to `Plugin`, abstract or open-generic class, or a missing public parameterless constructor. |
| Entry assembly missing | The DLL is not a direct sibling of `plugin.json`, or is not the filename named in `entryAssembly`. |
| Shared assembly missing | `validate` reports a warning; at load time the host refuses if the declared `sharedAssemblies` file is not in a configured installation dependency root or the plugin directory. |
| Dependency refused | A declared plugin ID is not loaded/active, or the declaration is duplicated. |
| `.sfpkg` not loadable | Expected: the host does not load archives. Extract it first. |

## Related

- [Plugin Lifecycle](Plugin-Lifecycle.md) — entry-type checks and load/unload.
- [Migration from EXILED](Migration-EXILED.md) and
  [Migration from LabAPI](Migration-LabAPI.md) — moving existing package layouts.
