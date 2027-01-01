using System.Diagnostics.CodeAnalysis;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace SLForge.SDK.World;

/// <summary>
/// The many small things of the game world that have no method of their own: generators, Tesla gates, cameras,
/// hazards, toys, waves and more. A request is a JSON object with <c>op</c> and what belongs to it, such as
/// <c>{"op":"set_generator","id":42,"field":"open","value":1}</c>, and the answer is JSON too.
/// </summary>
public static class WorldRequests
{
    /// <summary>False when the server cannot be asked now or refuses, which the log then explains.</summary>
    /// <param name="player">For requests about a player.</param>
    // Text, not types: a serializer here would keep those of a plugin that is gone.
    public static bool TryAsk(string request, [NotNullWhen(true)] out string? answer, Player? player = null)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(request);
        string? reply = SlForgeGame.WorldRequest(player?.Handle ?? default, request);
        answer = reply?.StartsWith('+') == true ? reply[1..] : null;
        if (reply is not null && answer is null)
            Log.Warn($"World request: {reply.AsSpan(1)}");
        return answer is not null;
    }
}
