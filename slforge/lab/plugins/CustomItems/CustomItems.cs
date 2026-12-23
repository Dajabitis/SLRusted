using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.CustomItems;

public sealed class CustomItemsConfig
{
    public string TypeId { get; set; } = "lab:field-medkit";
    public float HealAmount { get; set; } = 35f;
    public bool RegisterOnBoot { get; set; } = true;
}

/// <summary>
/// Lab participant that registers a real custom item type from owner work after
/// the first drain, exposes a spawn command, and reacts to a completed use.
/// The registration is generation-bound and cleaned up by the host on unload.
/// </summary>
public sealed class CustomItemsPlugin : Plugin<CustomItemsConfig>
{
    private CustomItemType? customType;
    private bool registrationFailed;
    private int spawned;
    private int used;

    protected override void OnPluginEnabled()
    {
        Events.Inventory.ItemUseCompleted(OnItemUseCompleted);
        Commands.RegisterAdmin("lab-item-spawn", AdminPermission.GivingItems, OnSpawn);
        Commands.RegisterPublic("lab-item-status", OnStatus);
        if (Config.RegisterOnBoot)
            _ = RunOnServerAsync(RegisterType);
        Log.Info($"lab.custom-items enabled; typeId='{Config.TypeId}' registerOnBoot={Config.RegisterOnBoot}");
    }

    protected override void OnPluginDisabled()
    {
        customType = null;
        registrationFailed = false;
        Log.Info($"lab.custom-items disabled; spawned={spawned} used={used}");
        // The host cleans up this generation's custom item registrations and live instances.
    }

    private void RegisterType()
    {
        if (!string.IsNullOrWhiteSpace(Config.TypeId) && Config.TypeId.Contains(':'))
        {
            try
            {
                customType = this.CustomItems.Register(Config.TypeId, ItemTypeId.Medkit);
                Log.Info($"lab.custom-items registered type='{Config.TypeId}' generation={customType.Generation}");
                return;
            }
            catch (Exception error)
            {
                Log.Error($"lab.custom-items registration failed: {error.GetType().Name}: {error.Message}");
            }
        }
        else
        {
            Log.Error($"lab.custom-items type id '{Config.TypeId}' must be namespaced (for example lab:field-medkit).");
        }
        registrationFailed = true;
    }

    private bool IsReady => customType is { } type && type.Generation != 0;

    private string OnStatus(PluginCommandContext command)
        => $"lab.custom-items ready={IsReady} failed={registrationFailed} spawned={spawned} used={used} typeId='{Config.TypeId}'";

    private string OnSpawn(PluginCommandContext command)
    {
        if (command.Args.Count < 1 || string.IsNullOrWhiteSpace(command.Args[0]))
            return "usage: lab-item-spawn <player-query|all>";
        if (!Config.RegisterOnBoot)
            return "custom item registration is disabled by config";
        if (!IsReady)
            return registrationFailed ? "custom item registration failed; see log" : "custom item registration is not ready yet";
        string query = command.Args[0];
        bool queued = TryPostToOwner(() =>
        {
            if (query.Equals("all", StringComparison.OrdinalIgnoreCase))
            {
                foreach (Player player in Player.List)
                {
                    if (!player.IsAlive) continue;
                    if (!SLForge.SDK.Features.Items.CustomItems.TrySpawnToPlayer(player, Config.TypeId, out var instance))
                    {
                        Log.Warn($"lab.custom-items spawn failed for '{player.Nickname}'.");
                        continue;
                    }
                    spawned++;
                    Log.Info($"lab.custom-items spawned serial={instance.Serial} generation={instance.Generation}");
                }
                return;
            }

            if (!Player.TryGet(query, out Player target))
            {
                Log.Warn($"lab.custom-items spawn target '{query}' was not found.");
                return;
            }
            if (!target.IsAlive)
            {
                Log.Info($"lab.custom-items spawn skipped for '{query}': not alive.");
                return;
            }
            if (SLForge.SDK.Features.Items.CustomItems.TrySpawnToPlayer(target, Config.TypeId, out var spawnedItem))
            {
                spawned++;
                Log.Info($"lab.custom-items spawned for '{query}' serial={spawnedItem.Serial} generation={spawnedItem.Generation}");
            }
            else
            {
                Log.Warn($"lab.custom-items spawn failed for '{query}'.");
            }
        });
        return queued ? $"lab-item-spawn queued for '{query}'" : "lab-item-spawn queue rejected";
    }

    private void OnItemUseCompleted(ItemUseCompletedEvent e)
    {
        if (!IsReady || !string.Equals(e.CustomTypeId, Config.TypeId, StringComparison.Ordinal))
            return;
        used++;
        // Live player APIs are not available during event dispatch; heal after queuing.
        _ = RunOnServerAsync(() =>
        {
            if (Player.TryGetByConnectionId(e.ConnectionId, out Player player) && player.IsAlive)
            {
                bool healed = player.TryHeal(Config.HealAmount);
                Log.Info($"lab.custom-items used serial={e.Serial} healed={healed} amount={Config.HealAmount:0.#}");
            }
        });
    }
}
