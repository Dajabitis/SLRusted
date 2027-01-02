namespace VoiceChat
{
    public enum VoiceChatChannel { None, Proximity, Radio, ScpChat, Spectator, RoundSummary, Intercom, Mimicry, Scp1576, PreGameLobby, Scp1507 }
}

namespace VoiceChat.Networking
{
    /// <summary>What a player says, as 20 milliseconds of Opus.</summary>
    public struct VoiceMessage(ReferenceHub ply, VoiceChatChannel channel, byte[] data, int dataLen, bool isNull) : Mirror.NetworkMessage
    {
        public ReferenceHub Speaker = ply;
        public VoiceChatChannel Channel = channel;
        public int DataLength = dataLen;
        public byte[] Data = data;
        public bool SpeakerNull = isNull;
    }
}
