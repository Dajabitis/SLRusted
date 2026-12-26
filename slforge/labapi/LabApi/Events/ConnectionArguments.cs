using LabApi.Events.Arguments.Interfaces;
using LabApi.Features.Wrappers;
using UnityEngine;
using VoiceChat.Networking;

namespace LabApi.Events.Arguments.PlayerEvents
{
    /// <summary>Comes when the player joins, not before as in LabAPI.</summary>
    public class PlayerPreAuthenticatedEventArgs : EventArgs
    {
        internal PlayerPreAuthenticatedEventArgs(string userId, string ipAddress) => (UserId, IpAddress) = (userId, ipAddress);
        public string UserId { get; }
        /// <summary>Personal data: keep it out of logs.</summary>
        public string IpAddress { get; }
    }

    /// <summary>Asked ten times a second for each two players. Who is not visible looks like a spectator.</summary>
    public class PlayerValidatedVisibilityEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerValidatedVisibilityEventArgs(Player observer, Player target) => (Player, Target) = (observer, target);
        /// <summary>Who looks.</summary>
        public Player Player { get; }
        public Player Target { get; }
        public bool IsVisible { get; set; } = true;
    }

    [NotYet]
    public class PlayerReceivingVoiceMessageEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        private VoiceMessage _message;
        internal PlayerReceivingVoiceMessageEventArgs(Player player, VoiceMessage message) => (Player, _message) = (player, message);
        public Player Player { get; }
        public Player? Sender => Player.Get(_message.Speaker);
        public ref VoiceMessage Message => ref _message;
        public bool IsAllowed { get; set; } = true;
    }
}
