# SLForge Plugin Templates

This directory holds the plugin templates used by `slforge new`. Each template is
a self-contained directory with a `template.json` metadata file and the files
copied into a generated plugin project. `template.json` itself is metadata and is
not part of the generated output.

## Templates

| Id | Status | Category | What it demonstrates |
| --- | --- | --- | --- |
| `hello-world` | ready | getting-started | Minimal `Plugin`, public immediate command, enable/disable logging. |
| `custom-commands` | ready | commands | Public command, permission-gated admin command, queued owner work. |
| `damage-modifier` | ready | gameplay | Halving ordinary `BeforeDamage` damage while preserving the instant-kill sentinel. |
| `player-events` | ready | events | `Joined`, `Died` and `RoleChanged` subscriptions. |
| `scheduler` | ready | scheduling | `RunOnce`, `RunEvery` and explicit disposal. |
| `configuration` | ready | configuration | `Plugin<TConfig>`, `settings.jsonc`, `SaveConfig()`. |
| `custom-items` | ready | content | Custom item registration, queued grant and `OnUsed`. |
| `plugin-services` | ready | services | `SLForgeModule` service registration and consumption shape. |
| `custom-roles` | **proposed** | proposed | **PROPOSED only.** Real role-change observation; no custom-role registration API exists. |

All `ready` templates are written against current `SLForge.SDK` contracts. They
do not use invented events, commands, services or native/dynamic ABI APIs. No
template is built or run by the template tooling itself, and compilation was not
performed as part of this template work.

### Proposed gating

`custom-roles` is deliberately `proposed`. SLForge has no managed extension
point for creating custom roles, so that template cannot deliver its named
feature. The CLI must refuse to generate a proposed template unless the user
passes an explicit opt-in (for example `--allow-proposed`), and generated output
must retain the PROPOSED warning. Do not treat its scaffold as custom-role
support.

## Template contract

`template.json` is UTF-8 JSON with exactly these fields:

- `schemaVersion` - `1`.
- `id` - directory id, unique and lowercase.
- `title`, `description`, `prompt` - display and request metadata.
- `category` - grouping label for listing.
- `status` - exactly `ready` or `proposed`.
- `placeholders` - the placeholder tokens used by the template.
- `notes` - optional guidance for the template or generator.

Each generated template has:

- `plugin.json` - the API 2 manifest with exactly `id`, `entryAssembly`, `entryType`, `apiVersion`, `dependencies` and `sharedAssemblies`.
- a .NET 10 C# project with an SDK `ProjectReference` supplied by `{{SDK_PROJECT}}`.
- `Plugin.cs` - the plugin or module source, using only actual current SDK APIs.
- `README.md` - template-specific behavior and limits.

## Placeholder convention

All templates use these five tokens, in text files and metadata:

| Token | Meaning |
| --- | --- |
| `{{PLUGIN_ID}}` | Plugin id; unique host-wide. |
| `{{PLUGIN_NAME}}` | Display name. The CLI must C#-escape it before substitution into string literals. |
| `{{ROOT_NAMESPACE}}` | Full C# namespace. |
| `{{ENTRY_TYPE}}` | Simple C# class identifier only, for example `HelloPlugin`. |
| `{{SDK_PROJECT}}` | Path to the SDK `.csproj` used by the project reference. |

The manifest uses the full CLR type in `entryType`:

```json
"entryAssembly": "{{ENTRY_TYPE}}.dll",
"entryType": "{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}"
```

The class is declared inside `namespace {{ROOT_NAMESPACE}}` as
`public sealed class {{ENTRY_TYPE}}`. The project sets `AssemblyName` to
`{{ENTRY_TYPE}}`, `RootNamespace` to `{{ROOT_NAMESPACE}}`, and targets `net10.0`.

No placeholders appear in binary files because the templates contain no binary
files.

## Verification

Static checks are used for these templates: JSON parsing, exact metadata and
manifest field sets, API version 2, placeholder coverage and substitution,
namespace/type/assembly consistency, the proposed marker on `custom-roles`, and
LF/UTF-8 file encoding. Static checks do not prove the C# compiles; validation
is by inspection against the SDK and is limited to the checked surface.

## Adding a template

1. Create `templates/plugins/<id>/template.json` with status `ready` or `proposed`.
2. Add the manifest, project, source and README using the conventions above.
3. Use only real APIs from `slforge/SLForge.SDK`; keep examples small.
4. Mark features without an SDK extension point as `proposed` and explain the gap.
5. Re-run the static checks after editing. Do not commit generated build output.
