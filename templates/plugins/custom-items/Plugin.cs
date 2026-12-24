using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // Register after the host has published the plugin id and game API.
        OnServerReady(() => CustomItems.Register<ExampleCustomItem>());

        Commands.RegisterAdmin("give-example-item", AdminPermission.GivingItems, invocation =>
        {
            if (invocation.Args.Count != 1)
                return "Usage: give-example-item <player>";

            string query = invocation.Args[0];
            return TryPostToOwner(() =>
            {
                if (Player.Find(query) is not { } player)
                {
                    Log.Warn($"No unique player matched '{query}'.");
                    return;
                }

                try
                {
                    // Put per-instance data in the custom item's State, not in
                    // fields on the shared definition.
                    var item = player.Inventory.Add<ExampleCustomItem>("charges:1");
                    Log.Info($"Gave {item.TypeId} serial {item.Serial} to {player.Nickname}.");
                }
                catch (Exception error)
                {
                    Log.Warn($"Could not give the custom item: {error.Message}");
                }
            }) ? "Item grant queued." : "Item grant not queued.";
        });
    }
}

/// <summary>
/// One definition per plugin registration. Id and Appearance must be constant;
/// per-instance data belongs in the item's State.
/// </summary>
public sealed class ExampleCustomItem : CustomItem
{
    public override string Id => "{{PLUGIN_ID}}:example-item";
    public override string Name => "Example Custom Item";

    // Clients always see this vanilla appearance type.
    public override ItemTypeId Appearance => ItemTypeId.Medkit;

    public override void OnUsed(ItemUsedEvent ev)
    {
        // Runs on the owner queue after the use completed. The State value is
        // the data that belonged to the item instance that was used.
        ev.Player.Heal(25);
        ev.Player.Broadcast("Your example custom item restored 25 health.");
    }
}
