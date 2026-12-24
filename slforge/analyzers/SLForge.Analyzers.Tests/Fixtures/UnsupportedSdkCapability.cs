using SLForge.SDK.Plugin;

namespace Fixtures;

// This fixture intentionally references names that the current managed SDK does not
// expose; it is expected to fail binding for those names only. See the analyzer tests.
public sealed class UnsupportedCapabilityPlugin : Plugin
{
    private sealed class CustomRole
    {
    }

    public override void OnEnabled()
    {
        var roles = CustomRoles; // EXPECT: SLFDEV0005
        _ = this.CustomRoleService; // EXPECT: SLFDEV0005
        _ = Context.RoleRegistry; // EXPECT: SLFDEV0005

        // A user type with the same name resolves normally and must not be reported.
        var local = new CustomRole();
        _ = local;
    }
}
