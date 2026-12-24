# {{PLUGIN_NAME}} (Custom Roles - PROPOSED)

> ## PROPOSED - NOT USABLE TODAY
>
> **SLForge has no managed API for creating or registering custom roles.**
> This template is a design placeholder and must not be presented as a working
> custom-role plugin. It is refused by normal generation and requires the CLI's
> explicit proposed-template opt-in (for example `--allow-proposed`).

## What is real

- `Events.Player.RoleChanged` is a real notification for completed role assignments. It reports `PreviousRole` and `NewRole` with copied identity values; live game access is unavailable during dispatch.
- `RoleTypeId` is a fixed host enum. This template does not add values to it.
- The scaffold only logs role transitions. It creates no roles, registers no commands, and uses no custom-role or native ABI API because none exists.

## What is proposed

- The desired feature - declaring, assigning, persisting and cleaning up custom roles - has no current SDK contract.
- A future design would need a real extension point with explicit lifecycle, permissions and persistence rules. That work is intentionally not invented here.
- The plugin stays labelled PROPOSED in `template.json`, this README, the source header and the generated project.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - PROPOSED role-change observer using only real SDK APIs.
- `README.md` - this warning and scope.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling. Do not
treat generated output as evidence that custom roles are supported.
