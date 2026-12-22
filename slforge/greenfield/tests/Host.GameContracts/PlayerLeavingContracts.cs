using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    private static void VerifyPlayerLeavingOffer()
    {
        const string flag = "SLFORGE_PRIVATE_PLAYER_LEAVING";
        const string arrival = "SLFORGE_PRIVATE_PLAYER_ARRIVAL";
        string? previous = Environment.GetEnvironmentVariable(flag);
        string? previousArrival = Environment.GetEnvironmentVariable(arrival);
        const string connection = "SLFORGE_PRIVATE_CONNECTION_STATE_POST";
        string? previousConnection = Environment.GetEnvironmentVariable(connection);
        const nint token = 8925;
        bool attached = false;
        try
        {
            Environment.SetEnvironmentVariable(flag, "1");
            Environment.SetEnvironmentVariable(arrival, null);
            Environment.SetEnvironmentVariable(connection, "1");
            uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
            var host = GameHost.WithNativeReads(8926, services, 8,
                static (_, _, _) => { }, static (_, _, _) => { });
            var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
            attached = true;
            owner.CompleteStart();
            BindCosts(token);
            delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
            Events offer = default;
            Check(get(token, &offer, 439) == 0 && offer.Bytes == 432 && offer.PlayerLeaving == null &&
                offer.ConnectionOpened != null && offer.ConnectionClosed != null,
                "Short leaving capacity did not preserve the previous complete connection offer");
            Check(get(token, &offer, 440) == 0 && offer.Bytes == 440 && offer.PlayerLeaving != null &&
                offer.PlayerJoined == null && offer.PlayerAdded == null,
                "Leaving offer missing or implicitly enabled Arrival");
            var call = offer.PlayerLeaving;
            var row = new PlayerIdentityV1 { ConnectionId = -1 };
            Check(call(token, null) == (int)NotificationStatus.InvalidInput, "Missing leaving row accepted");
            Check(call(token, &row) == (int)NotificationStatus.InvalidInput, "Negative connection accepted");
            row.ConnectionId = 0;
            row.Reserved = 1;
            Check(call(token, &row) == (int)NotificationStatus.InvalidInput, "Dirty identity padding accepted");
            row.Reserved = 0;
            Check(call(token, &row) == (int)NotificationStatus.Ok,
                "Leaving incorrectly required nonzero optional native identity fields");
            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                ManagedEventOwner.Lookup(token, out _) == GameOwnerStatus.UnknownOwner,
                "Leaving owner did not retire");
            attached = false;
            Check(call(token, &row) == (int)NotificationStatus.HostError,
                "Retired owner accepted its copied valid leaving callback");
            Console.WriteLine("PASS: PlayerLeaving short/full offer, invalid identity and retired valid callback");
        }
        finally
        {
            if (attached) ManagedEventOwner.StopHost(token);
            Environment.SetEnvironmentVariable(flag, previous);
            Environment.SetEnvironmentVariable(arrival, previousArrival);
            Environment.SetEnvironmentVariable(connection, previousConnection);
        }
    }
}
