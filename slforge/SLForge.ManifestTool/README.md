# Opt-in SLForge managed manifest tooling

This is build/install tooling only. It does not change the managed manifest
format (package API 2), the native ABI (reference host 22), plugin activation, or gameplay.
It does not load or execute the plugin assembly.

## Use from a C# plugin project

Use the installed SDK tooling copy of `SLForge.PluginManifest.targets` and
`SLForge.ManifestTool.dll` in the same directory. With that tool installed,
developers run ordinary `dotnet build` and `dotnet publish`; no helper
bootstrap is needed in the plugin project. Import the targets after declaring
the opt-in in the project (replace the illustrative installed path as needed):

```xml
<PropertyGroup>
  <SLForgeGeneratePluginManifest>true</SLForgeGeneratePluginManifest>
  <SLForgePluginId>example.roundhooks</SLForgePluginId>
  <!-- Only needed when automatic discovery finds more than one candidate. -->
  <!-- <SLForgePluginEntryType>My.Namespace.RoundHooksPlugin</SLForgePluginEntryType> -->
</PropertyGroup>
<!-- Optional; omit these items for empty arrays. They are intentionally explicit.
<ItemGroup>
  <SLForgePluginDependency Include="example.required-plugin" />
  <SLForgePluginSharedAssembly Include="Example.Contracts.dll" />
</ItemGroup>
-->
<Import Project="../installed-sdk-tools/SLForge.PluginManifest.targets" />
```

Keep your matching SLForge SDK assembly or project reference as usual. This
tool never changes `AssemblyName`, project references or the existing examples.
Projects that do not import and enable it retain their exact prior behavior.
The supported host for this task is dotnet MSBuild (.NET 10 SDK or newer).

When generation is enabled and there is no explicit manifest, the tool uses the
actual output DLL and the compiler's reference list. It selects a unique public,
concrete, closed subclass of the referenced SDK's `SLForge.SDK.Plugin.Plugin`
with a public parameterless constructor. It follows resolvable local or
referenced indirect and constructed generic bases by metadata identity (not
assembly/class file names); public nested types use the CLR `Outer+Inner`
notation. Unknown ancestry stops automatic discovery rather than silently
discarding a possible candidate. Set `SLForgePluginEntryType` to an exact full
CLR name to disambiguate; the type still has to meet every generation condition.
Unresolved, ambiguous, separate-netmodule and unsupported nested-forwarded
ancestry is not guessed. The opt-in task is not a security sandbox or a complete
validator of hostile PE images.

The output has the MSBuild `TargetFileName` as `entryAssembly`. ID is required
rather than inferred; plugin dependencies are IDs, not project references.
Shared assembly entries are explicit local DLL names; do not list
`SLForge.SDK.dll`. The real host still validates required installed dependencies,
shared assembly identity/conflicts and runtime compatibility. The optional
property name and the manifest's API 2 are unrelated to the Named reference host's table ABI 22.

## Existing manifests and repeat builds

- An explicit project-root `plugin.json` takes precedence over all generator
  properties. It is validated against the emitted DLL, then staged byte for byte
  next to it in build and publish output. An already-present manual output with
  no source manifest is also validated in place. A manual manifest is never
  rewritten in its source folder, including on mismatch.
- An unchanged, task-owned generated output can refresh after renaming an
  assembly or class. A staged copy of an explicit source manifest can refresh
  from that source. Unchanged bytes are not touched on incremental builds.
- A distinct or modified output without a matching ownership receipt is never
  replaced. If it conflicts with the explicit source, the build fails and says
  to use a fresh output directory. If the receipt was lost but output remains,
  that file is treated as manual. Receipts under the project's intermediate
  output are only local byte-for-byte staging bookkeeping, not signatures or
  authority over another project. Do not have multiple independent writers use
  the same output directory at once.
- For installation, put the emitted DLL and `plugin.json` as direct siblings
  in one plugin directory under the host's configured plugins scope. Add only
  that plugin's intentional dependencies, not the SDK/task DLL, compiler
  reference assemblies, private build receipts, or the whole publish folder.
  This tool does not install, activate, or reload a plugin.

## Maintainer build and verification

For a repo checkout, the tool's separate project produces the task DLL and
targets side by side:

```powershell
dotnet build slforge/SLForge.ManifestTool/SLForge.ManifestTool.csproj -c Release
```

This is a maintainer build, not a step for consumers of installed SDK tooling.
The project uses the existing local .NET SDK and MSBuild task references,
without external NuGet packages. Keep the two produced tool files together
when staging SDK tooling. This change does not add a package feed, assume a
published SDK bundle, or auto-build the task from a repo example's project graph.
The current repo examples continue to build and use their explicit manifests
without this import.

The [fixture matrix](tests/Test-PluginManifest.ps1) accepts a reviewed absolute
dotnet executable, installed task targets, matching built SDK DLL and an absent
private scratch directory, plus SHA-256 pins for dotnet, the targets, the task
DLL and the SDK DLL. It uses a cleared, empty local NuGet feed, and records the
actual per-stage argv, exit and log hash. It builds
the actual RoundHooks source without JSON, checks ordinary build/publish and
no-build publish, incremental stamps and rename, exercises explicit manual
bytes, namespace and real indirect SDK inheritance, excludes wrong-scope types,
and checks invalid/no/multiple candidates, explicit selection and dependencies.
It also checks an intentionally throwing constructor was not invoked, refuses
to replace generated output after a content or receipt mismatch, and stages
the minimal DLL+JSON install layout without loading it. Only run
under the project's approved build slot and keep the raw logs; the scripts do
not start SLForge, the game or any plugin. Availability or runtime compatibility
is not established by a static review of this matrix.

## Rust is separate

Rust plugins in this repository are statically linked and use the Rust
`Plugin::ID` and linked registration, not a managed assembly manifest. Do not
generate a managed `plugin.json` for them. Native ABI 22 and ForgeIR are
independent of this tooling.
