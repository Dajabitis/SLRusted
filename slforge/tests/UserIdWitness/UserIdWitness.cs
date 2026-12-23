using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

/// <summary>Writes the user ID of the only player for installed_user_id_is_the_authenticated_account.</summary>
public sealed class UserIdWitness : Plugin
{
    public override void OnEnabled() => Commands.RegisterPublicQueued("user-id-witness", _ =>
    {
        var player = Player.List.Single(player => player.ConnectionId != 0);
        Directory.CreateDirectory(DataDirectory!);
        File.WriteAllText(Path.Combine(DataDirectory!, "user-id.txt"), player.UserId ?? "none");
    });
}
