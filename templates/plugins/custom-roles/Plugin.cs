// ============================================================================
// PROPOSED TEMPLATE - NOT A WORKING CUSTOM-ROLE PLUGIN
//
// SLForge currently exposes no managed API for declaring or registering
// custom roles. RoleTypeId is a host-fixed enum and Events.Player.RoleChanged
// only reports completed role assignments.
//
// This scaffold therefore observes real role transitions. It does not create
// roles, add commands, or claim a native/dynamic role extension point. Any
// future custom-role design needs a new, real SDK/native contract first.
// ============================================================================

using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

// PROPOSED: generated only with explicit opt-in (for example --allow-proposed).
public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // The only real role observation available today: a completed role
        // assignment. Dispatch carries copied values, so the handler only logs.
        Events.Player.RoleChanged(ev =>
            Log.Info($"PROPOSED custom-roles scaffold observed role change: {ev.PreviousRole} -> {ev.NewRole}"));
    }

    public override void OnDisabled()
        => Log.Info("PROPOSED custom-roles scaffold unloaded; no custom roles were registered.");
}
