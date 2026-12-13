namespace SLForge.SDK.Exceptions;

/// <summary>Managed classification of unavailable contexts; ABI status 1 is intentionally coarse.</summary>
public enum GameApiUnavailableReason
{
    HostNotConfigured,
    WrongThread,
    ContextRejected,
}

/// <summary>The host has no usable game context for this call.</summary>
public sealed class GameApiUnavailableException : InvalidOperationException
{
    public GameApiUnavailableReason Reason { get; }

    internal GameApiUnavailableException(GameApiUnavailableReason reason) : base(reason switch
    {
        GameApiUnavailableReason.HostNotConfigured => "Game API is not available",
        GameApiUnavailableReason.WrongThread => "Game API requires the host owner thread",
        _ => "Game state is not available in this callback or the resource gate rejected access",
    }) => Reason = reason;
}

/// <summary>ABI status 2: entity, handle, or requested component is unavailable or stale.</summary>
public sealed class GameEntityUnavailableException : InvalidOperationException
{
    internal GameEntityUnavailableException(string message) : base(message) { }
}

/// <summary>ABI status 3: invalid argument or a native error mapped to that status.</summary>
public sealed class GameApiArgumentException : ArgumentException
{
    internal GameApiArgumentException() : base("Game API rejected the argument or operation (status 3)") { }
}

/// <summary>An unrecognized native Game API status; never treated as success.</summary>
public sealed class GameApiCallException : InvalidOperationException
{
    public int NativeStatus { get; }
    internal GameApiCallException(int status) : base($"Game API call failed: {status}") => NativeStatus = status;
}
