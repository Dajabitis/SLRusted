# SLFDEV0005 — Unsupported or proposed SDK capability referenced

- **Id:** `SLFDEV0005`
- **Severity:** Warning
- **Category:** Compatibility
- **Classification:** HEURISTIC
- **Help link:** <https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/SLFDEV0005.md>
- **Fixture:** [UnsupportedSdkCapability.cs](../../SLForge.Analyzers.Tests/Fixtures/UnsupportedSdkCapability.cs)

## What it reports

An unresolved identifier whose name matches a capability the managed SDK does not expose
today. The current list targets the **PROPOSED** custom-roles extension point:

`CustomRole`, `CustomRoles`, `ICustomRole`, `CustomRoleRegistry`, `RoleRegistry`,
`IRoleRegistry`, `CustomRoleService`, `RegisterCustomRole`.

The identifier must be reachable from a class deriving from `SLForge.SDK.Plugin.Plugin`,
or appear in a `using` directive naming `SLForge.SDK`. A real resolved symbol with the same
name (for example a user-defined class) is not reported.

```csharp
public sealed class RolesPlugin : Plugin
{
    public override void OnEnabled()
    {
        var roles = CustomRoles;              // SLFDEV0005
        _ = this.CustomRoleService;           // SLFDEV0005
        _ = Context.RoleRegistry;             // SLFDEV0005
    }
}
```

## Why it matters

Custom roles are recorded as PROPOSED in the SLForge DX architecture (D-DX-007); no managed
custom-role registry API exists in SDK 2.0.0. Code written against a proposed API compiles
locally only because the identifier is unresolved, then fails in real builds or relies on
invented runtime behaviour. The SDK/runtime must not be extended by a plugin to make such
names resolve.

When a future SDK does add the capability, remove the identifier from this rule and re-test
the fixtures against the new contract.

## What HEURISTIC means here

The rule is name-based. It cannot know a plugin author's intent and may miss a proposed
capability with a different name. It only fires when the symbol does not resolve and the
usage is anchored to an SLForge plugin/using context, which keeps ordinary user types out
of the result.

## Limits

- A real capability exposed under a different name (for example via reflection, native
  export or a future SDK) is not reported.
- Proposed capabilities other than custom roles are not enumerated; extend the list only
  when a gap is recorded in the architecture/decision documents.
- Identifiers reached through aliases, `dynamic`, reflection, or a `using static` import that
  does not textually contain `SLForge.SDK` may be missed.
- The diagnostic appears even when the identifier is already a compiler error; its purpose
  is to explain the gap and point to supported APIs.
