using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ConnectionOpening(nint token, ConnectionOpeningInput* input, ConnectionOpeningProposal* proposal)
    {
        if (input == null || proposal == null) return (int)DecisionStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)DecisionStatus.HostError;
            bool cancelled;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.ConnectionOpening)) return (int)DecisionStatus.HostError;
                int connection = input->ConnectionId;
                int seed = proposal->Cancelled;
                if (connection < 0 || seed is not (0 or 1)) return (int)DecisionStatus.InvalidInput;
                cancelled = owner.Notifications.ConnectionOpening(connection, seed != 0);
            }
            finally { owner.Exit(); }
            proposal->Cancelled = cancelled ? 1 : 0;
            return (int)DecisionStatus.Ok;
        }
        catch (Exception) { return (int)DecisionStatus.HostError; }
    }
}
