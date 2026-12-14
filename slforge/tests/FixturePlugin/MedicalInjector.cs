using System;
using System.IO;
using System.Linq;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

public sealed class MedicalInjectorPlugin : Plugin
{
    public override void OnEnabled()
    {
        Directory.CreateDirectory(DataDirectory!);
        OnServerReady(() => CustomItems.Register<MedicalInjector>());
        Commands.Register("dx-inject", command =>
        {
            if (command.SenderKind != CommandSenderKind.ServerConsole) return "Console only.";
            // A command has no live world access; report admission, not delivery.
            return TryPostToOwner(() =>
            {
                var player = Player.List.First(p => p.Role.Type == RoleTypeId.Scientist);
                player.Inventory.Add<MedicalInjector>("dose:7");
            }) ? "injector queued" : "injector not queued";
        });
    }

    public override void OnDisabled() { }
}

public sealed class MedicalInjector : CustomItem
{
    public override string Id => "public:injector";
    public override string Name => "Medical Injector";
    public override ItemTypeId Appearance => ItemTypeId.Medkit;

    public override void OnUsed(ItemUsedEvent ev)
    {
        // Read the consumed instance's actual dose rather than a shared item setting.
        if (!ev.State.StartsWith("dose:", StringComparison.Ordinal)
            || !int.TryParse(ev.State.AsSpan(5), out var dose) || dose is < 1 or > 50) return;
        ev.Player.Heal(dose);
        File.AppendAllText(Path.Combine(Plugin.DataDirectory!, "dx.log"), $"inject-use:{ev.State}\n");
    }
}
