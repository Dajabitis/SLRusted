extern alias sdk;
using UnityEngine;
using SdkMovement = sdk::SLForge.SDK.Features.Players.Movement;

namespace PlayerRoles.Spectating
{
    public class SpectatorRole : PlayerRoleBase
    {
        private readonly ReferenceHub? _hub;
        private uint _known;

        internal SpectatorRole(RoleTypeId role, ReferenceHub? hub) : base(role) => _hub = hub;

        /// <summary>0 for nobody.</summary>
        public uint SyncedSpectatedNetId
        {
            get
            {
                if (ServerTurn.IsOpen && _hub is { Player: { Exists: true } player })
                    _known = player.TryGetSpectatedNetId(out uint watched) ? watched : 0;
                return _known;
            }
        }
    }
}

namespace PlayerRoles.FirstPersonControl
{
    public class FpcGravityController
    {
        private FpcGravityController() { }

        public static Vector3 DefaultGravity => new(SdkMovement.DefaultGravity.X, SdkMovement.DefaultGravity.Y, SdkMovement.DefaultGravity.Z);
    }
}
