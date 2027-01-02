using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.Interfaces
{
    public interface IPlayerEvent
    {
        Player? Player { get; }
    }

    public interface ICancellableEvent
    {
        bool IsAllowed { get; set; }
    }

    public interface IObjectiveEvent
    {
        Player Player { get; }
        PlayerRoles.Faction Faction { get; }
    }

    /// <summary>A player uses something that may need a keycard.</summary>
    internal interface IAccessEvent : IPlayerEvent, ICancellableEvent
    {
        bool CanOpen { get; }
    }
}
