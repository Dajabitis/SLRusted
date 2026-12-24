namespace SLForge.NextGen.Runtime.Revisions;

/// <summary>
/// A state slot that carries a revision and supports compare-and-swap style commits.
/// </summary>
/// <remarks>
/// <para>
/// Implementations own the atomic check-and-commit step: read the current revision, check the caller's
/// <see cref="RevisionPrecondition"/>, mutate state, and install the new revision, all without yielding
/// and on the generation owner thread. State mutations must never be applied when the precondition fails.
/// </para>
/// <para>
/// This interface is intentionally minimal so existing world/entity types (for example the damage world)
/// can implement it without adopting a specific storage layout.
/// </para>
/// </remarks>
public interface IRevisionedState
{
    /// <summary>The current committed revision of this state slot.</summary>
    Revision Revision { get; }
}
