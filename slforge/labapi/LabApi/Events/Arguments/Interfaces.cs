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

    /// <summary>A player uses something that may need a keycard.</summary>
    internal interface IAccessEvent : IPlayerEvent, ICancellableEvent
    {
        bool CanOpen { get; }
    }
}
