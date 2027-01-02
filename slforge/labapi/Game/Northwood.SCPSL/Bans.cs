/// <summary>A ban as its file has it. The times are ticks of UTC.</summary>
public class BanDetails
{
    public string OriginalName = string.Empty;
    /// <summary>A user id or an address.</summary>
    public string Id = string.Empty;
    public long Expires;
    public string Reason = string.Empty;
    public string Issuer = string.Empty;
    public long IssuanceTime;

    public override string ToString() => string.Join(';', Field(OriginalName), Field(Id), Expires, Field(Reason), Field(Issuer), IssuanceTime);

    private static string Field(string? text) => (text ?? string.Empty).Replace(';', ':').Replace('\r', ' ').Replace('\n', ' ');

    /// <summary>Null for a line that is not a ban.</summary>
    internal static BanDetails? Read(string line) =>
        line.Split(';') is [var name, var id, var expires, var reason, var issuer, var issued]
        && long.TryParse(expires, out long end) && long.TryParse(issued, out long start)
            ? new() { OriginalName = name, Id = id, Expires = end, Reason = reason, Issuer = issuer, IssuanceTime = start }
            : null;
}

/// <summary>Only the kinds of bans.</summary>
public static class BanHandler
{
    public enum BanType { NULL = -1, UserId, IP }
}
