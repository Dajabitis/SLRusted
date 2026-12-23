using System;

namespace SLForge.Analyzers;

/// <summary>
/// Stable diagnostic identity. IDs are part of the public contract: never renumber or
/// reuse an ID. Add new rules at the end of the range.
/// </summary>
public static class DiagnosticIds
{
    public const string BlockingInGameCallback = "SLFDEV0001";
    public const string OwnerThreadAccess = "SLFDEV0002";
    public const string StaleHandleStorage = "SLFDEV0003";
    public const string SubscriptionLifetime = "SLFDEV0004";
    public const string UnsupportedSdkCapability = "SLFDEV0005";
    public const string RiskyOperationInEventHandler = "SLFDEV0006";
    public const string AsyncVoidCallback = "SLFDEV0007";

    /// <summary>
    /// Repository-relative documentation root for the rules. The target files live under
    /// slforge/analyzers/docs/rules/&lt;id&gt;.md. Links resolve once this branch is published
    /// or merged; see README "Help links".
    /// </summary>
    public const string HelpLinkBase =
        "https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/";

    public static string HelpLink(string id)
    {
        if (string.IsNullOrEmpty(id) || !id.StartsWith("SLFDEV", StringComparison.Ordinal))
            throw new ArgumentException("Not an SLFDEV diagnostic id.", nameof(id));
        return HelpLinkBase + id + ".md";
    }
}
