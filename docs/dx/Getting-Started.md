# Getting started

> **Evidence.** Template contents, CLI help and the SDK source were inspected for
> this guide. The walkthrough below was **not** executed end-to-end in the DX
> window: no plugin was built, installed or run. Treat the steps as
> STATIC VERIFIED instructions, not a runtime acceptance result.

This walkthrough creates a minimal managed plugin, builds it, installs its
sidecar directory, and loads it into the Greenfield host. You need:

- the repository checkout (the SDK project and CLI live in it);
- Python 3.9 or newer for the DX CLI (`python tools/slforge-cli/slforge.py`);
- a .NET SDK that can build `net8.0` projects;
- a Greenfield host running the matching server/SDK revision with SLForge
  enabled. SLForge is disabled by default; enabling or changing its settings
  requires a server restart (see the [plugin quickstart](../../slforge/README.md)).

## 1. Check the toolchain

From the repository root:

```powershell
python -I tools/slforge-cli/slforge.py doctor
python -I tools/slforge-cli/slforge.py info
```

`doctor` reports Python, dotnet and SDK/template availability; `info` lists the
commands, manifest contract and the nine templates currently found.

## 2. Generate a plugin from a template

```powershell
python -I tools/slforge-cli/slforge.py new example.hello `
  --template hello-world `
  --name "Example Hello" `
  --out ./example.hello
```

- `example.hello` is the plugin ID; `./example.hello` is the project directory.
- The CLI derives the namespace and entry type from the ID
  (`Example.Hello`, `ExampleHelloPlugin`) unless you pass `--namespace` or
  `--entry-type`. `--entry-type` is a **simple** class name; the manifest gets
  `<namespace>.<entry-type>`. Numeric-leading components are prefixed with
  an underscore, and C# reserved keywords are refused in explicit overrides.
- `--name` sets the display name embedded in the template (default: the plugin
  ID).
- The generated project references the repository's
  `slforge/SLForge.SDK/SLForge.SDK.csproj`; pass `--sdk <csproj>` if you need a
  different SDK project.
- `new` refuses a non-empty output directory unless you pass `--force`, and
  refuses to write through symbolic links, Windows directory junctions, or
  multiply-linked files.

Ready templates: `hello-world`, `custom-commands`, `damage-modifier`,
`player-events`, `scheduler`, `configuration`, `custom-items`,
`plugin-services`. The `custom-roles` template is **PROPOSED** and is gated
behind `--allow-proposed`; it does not provide custom-role support because no
such API exists. See the
[template catalogue](../../templates/plugins/README.md).

The generated entry point for `hello-world`:

```csharp
using SLForge.SDK.Plugin;

namespace Example.Hello;

public sealed class ExampleHelloPlugin : Plugin
{
    public override string Name => "Example Hello";

    public override void OnEnabled()
    {
        Log.Info("Hello from Example Hello!");

        Commands.RegisterPublic("slforge-sdk-hello", invocation =>
        {
            string target = invocation.Args.Count == 0
                ? "world"
                : string.Join(" ", invocation.Args);
            return $"Hello, {target}!";
        });
    }

    public override void OnDisabled() => Log.Info("Goodbye from Example Hello.");
}
```

The generated `plugin.json` names the assembly `ExampleHelloPlugin.dll` and the
entry type `Example.Hello.ExampleHelloPlugin`; keep those in sync if you rename
things.

## 3. Build

```powershell
python -I tools/slforge-cli/slforge.py build --project ./example.hello --configuration Release
```

`build` invokes `dotnet build` on the project (set `--skip-restore` to pass
`--no-restore`; `--dry-run` reports prerequisites without compiling). The entry
assembly lands at `example.hello/bin/Release/net8.0/ExampleHelloPlugin.dll`.
You can also build the generated `.csproj` directly with `dotnet build`. If
`dotnet` is unavailable the CLI exits with code `3` and never claims a build
happened.

## 4. Install the sidecar

Create the plugin directory under the server's SLForge plugins root and copy the
built DLL plus the **source** `plugin.json` there as direct siblings:

```text
<AppData>/SLForge/plugins/<port>/example.hello/
    plugin.json
    ExampleHelloPlugin.dll
```

The exact data root is defined by the host/operator setup; the plugin quickstart
uses `<AppData>/SLForge/plugins/<port>/<PluginDir>/`. Do not copy
`SLForge.SDK.dll` or the whole `bin` directory. See
[Packaging](Packaging.md) for the full layout, dependencies and shared
assemblies.

## 5. Load and try it

With SLForge enabled in the running server, use the host's **in-server** commands
(these are different from the Python DX CLI):

```text
slforge list
slforge load example.hello
slforge info example.hello
```

`load` accepts an unambiguous manifest ID or the sidecar directory leaf. Then
invoke the command from a surface that can run public plugin commands:

```text
slforge-sdk-hello
slforge-sdk-hello operator
```

The command replies `Hello, world!` or `Hello, operator!`. It intentionally uses a distinct name because the built-in `hello` command wins. The server console
does not take a leading `/`; Remote Admin and client console use the bare name.
Every command surface may invoke a `RegisterPublic` command, so do not treat
public commands as admin-only. Use `RegisterAdmin`/`RegisterQueuedAdmin` from
[Commands](Commands.md) for permission-gated commands.

After changing files, restart the server for changes to the plugin host itself;
use `slforge reload example.hello` to restart just this plugin's generation.
Reload re-reads `settings.json` and does not undo gameplay changes already made.
`slforge unload example.hello` retires the generation and cancels its work.
These facts come from the SDK/host source and operator documentation; the
in-server command output was not exercised by this DX work.

## 6. Where to go next

- Want the build to do more? See [Plugin Lifecycle](Plugin-Lifecycle.md),
  [Events](Events.md), [Commands](Commands.md), [Scheduling](Scheduling.md),
  [Configuration](Configuration.md), and [Thread Safety](Thread-Safety.md).
- Look at the ready templates for working examples: `player-events`,
  `damage-modifier`, `scheduler`, `configuration`, `custom-items`,
  `plugin-services` and `custom-commands`.
- Distribution workflow: [Packaging](Packaging.md).
- Porting an existing plugin: [Migration from EXILED](Migration-EXILED.md) or
  [Migration from LabAPI](Migration-LabAPI.md).

## Troubleshooting

- **`dotnet` not found** — `build` cannot run; install a .NET SDK on `PATH`.
  `doctor` reports this.
- **Rendered manifest rejected** — `new` checks the rendered `plugin.json`
  against the API 2 contract before writing; fix the ID or template inputs.
- **Plugin not listed** — confirm the DLL and `plugin.json` are direct siblings,
  the API version is `2`, and the entry type matches the declared class.
- **Command does not run** — a built-in server command with the same name wins;
  check the name rules in [Commands](Commands.md).
- **Configuration edits ignored** — `settings.json` is read at activation. Save
  it, then reload the plugin.
