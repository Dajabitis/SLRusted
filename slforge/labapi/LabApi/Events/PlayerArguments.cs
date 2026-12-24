using LabApi.Features.Wrappers;
using PlayerRoles;

namespace LabApi.Events.Arguments.Interfaces
{
    public interface IPlayerEvent
    {
        Player? Player { get; }
    }
}

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerJoinedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerJoinedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerLeftEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerLeftEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerChangedRoleEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedRoleEventArgs(Player player, RoleTypeId oldRole, RoleTypeId newRole, RoleChangeReason reason, RoleSpawnFlags flags)
        {
            Player = player;
            OldRole = oldRole;
            NewRole = new PlayerRoleBase(newRole);
            ChangeReason = reason;
            SpawnFlags = flags;
        }

        public Player Player { get; }
        public RoleTypeId OldRole { get; }
        public PlayerRoleBase NewRole { get; }
        public RoleChangeReason ChangeReason { get; }
        public RoleSpawnFlags SpawnFlags { get; }
    }
}
