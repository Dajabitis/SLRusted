using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;

namespace SLForge.NextGen.Tests;

/// <summary>
/// ADR-WP0-05 cancellation regressions for the existing generated BeforeDamage pre-event.
/// Cancellation is sticky and the first non-empty reason wins.
/// </summary>
public sealed class BeforeDamageCancellationTests
{
    private static BeforeDamageArgs NewArgs() =>
        new("dmg-cancel-1", new EntityId(42), new EntityId(7), 25d, "bullet");

    [Test("ADR-WP0-05 Cancel_NullThenReason_KeepsCancellationAndFillsReason")]
    public void Cancel_NullThenReason_KeepsCancellationAndFillsReason()
    {
        var args = NewArgs();
        args.Cancel(null);
        Assert.True(args.IsCancelled, "Cancel(null) is a sticky veto");
        Assert.Null(args.CancelReason, "a null reason stores no reason");

        args.Cancel(string.Empty);
        Assert.Null(args.CancelReason, "an empty reason stores no reason");

        args.Cancel("late reason");
        Assert.True(args.IsCancelled, "cancellation remains sticky");
        Assert.Equal("late reason", args.CancelReason, "a later non-empty reason fills the empty slot");
    }

    [Test("ADR-WP0-05 Cancel_ReasonThenNull_KeepsFirstReason")]
    public void Cancel_ReasonThenNull_KeepsFirstReason()
    {
        var args = NewArgs();
        args.Cancel("first reason");
        args.Cancel(null);
        Assert.Equal("first reason", args.CancelReason, "a later null reason never clears the stored reason");
    }

    [Test("ADR-WP0-05 Cancel_ReasonThenOtherReason_KeepsFirstNonEmptyReason")]
    public void Cancel_ReasonThenOtherReason_KeepsFirstNonEmptyReason()
    {
        var args = NewArgs();
        args.Cancel("first reason");
        args.Cancel("second reason");
        Assert.Equal("first reason", args.CancelReason, "the first non-empty reason is never overwritten");
    }

    [Test("ADR-WP0-05 IsAllowedTrueAfterCancel_DoesNotUncancel")]
    public void IsAllowedTrueAfterCancel_DoesNotUncancel()
    {
        var args = NewArgs();
        args.Cancel("blocked");
        args.IsAllowed = true;
        Assert.True(args.IsCancelled, "IsAllowed = true cannot un-cancel");
        Assert.False(args.IsAllowed, "the canonical allowed view remains false");
        Assert.Equal("blocked", args.CancelReason, "the stored reason survives the no-op setter");
    }

    [Test("ADR-WP0-05 StagedCloneAndCopyFrom_PreserveCancelReason")]
    public void StagedCloneAndCopyFrom_PreserveCancelReason()
    {
        var source = NewArgs();
        source.Cancel("blocked");

        var clone = source.Clone();
        Assert.True(clone.IsCancelled, "Clone preserves the sticky veto");
        Assert.Equal("blocked", clone.CancelReason, "Clone preserves the cancel reason");

        var target = NewArgs();
        target.CopyFrom(source);
        Assert.True(target.IsCancelled, "CopyFrom merges the staged veto");
        Assert.Equal("blocked", target.CancelReason, "CopyFrom preserves the cancel reason");
    }
}
