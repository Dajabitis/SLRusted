using LabApi.Features.Wrappers;
using Scp914;

namespace LabApi.Events.Arguments.Scp914Events
{
    using Interfaces;

    public class Scp914ActivatedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp914ActivatedEventArgs(Scp914KnobSetting knobSetting, Player player) =>
            (KnobSetting, Player) = (knobSetting, player);
        public Scp914KnobSetting KnobSetting { get; }
        public Player Player { get; }
    }

    public class Scp914KnobChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp914KnobChangedEventArgs(Scp914KnobSetting oldKnobSetting, Scp914KnobSetting knobSetting, Player player) =>
            (OldKnobSetting, KnobSetting, Player) = (oldKnobSetting, knobSetting, player);
        public Scp914KnobSetting OldKnobSetting { get; }
        public Scp914KnobSetting KnobSetting { get; }
        public Player Player { get; }
    }

    public class Scp914ActivatingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp914ActivatingEventArgs(Player player, Scp914KnobSetting knobSetting) =>
            (Player, KnobSetting) = (player, knobSetting);
        public Player Player { get; }
        public Scp914KnobSetting KnobSetting { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp914KnobChangingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp914KnobChangingEventArgs(Player player, Scp914KnobSetting oldKnobSetting, Scp914KnobSetting knobSetting) =>
            (Player, OldKnobSetting, KnobSetting) = (player, oldKnobSetting, knobSetting);
        public Player Player { get; }
        public Scp914KnobSetting OldKnobSetting { get; }
        public Scp914KnobSetting KnobSetting { get; set; }
        public bool IsAllowed { get; set; } = true;
    }
}
