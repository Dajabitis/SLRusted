using CommandSystem;
using LabApi.Features.Enums;

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    /// <summary>A command that somebody has typed, also one that does not exist.</summary>
    public class CommandExecutingEventArgs : EventArgs, ICancellableEvent
    {
        private readonly CommandSender _sender;

        internal CommandExecutingEventArgs(CommandSender sender, CommandType commandType, bool commandFound, ICommand? command, string[] words) =>
            (_sender, CommandType, CommandFound, Command, Arguments, CommandName) = (sender, commandType, commandFound, command, new(words, 1, words.Length - 1), words[0]);

        /// <summary>Always who typed it: the server cannot run a command for somebody else.</summary>
        public CommandSender Sender
        {
            get => _sender;
            set
            {
                if (value != _sender)
                    throw new NotSupportedException("The bridge cannot change who runs a command");
            }
        }

        public CommandType CommandType { get; }
        public bool CommandFound { get; }
        /// <summary>One of the server only has the name it was typed with. Another command here runs instead.</summary>
        public ICommand? Command { get; set; }
        public ArraySegment<string> Arguments { get; set; }
        /// <summary>As it was typed.</summary>
        public string CommandName { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Comes with the answer, before whoever typed the command gets it. A player's own console is the exception:
    /// there nothing changes the answer any more.</summary>
    public class CommandExecutedEventArgs : EventArgs
    {
        internal CommandExecutedEventArgs(CommandSender sender, CommandType commandType, ICommand command, string[] words, bool isDone, string response) =>
            (Sender, CommandType, Command, Arguments, CommandName, ExecutedSuccessfully, Response) =
            (sender, commandType, command, new(words, 1, words.Length - 1), words[0], isDone, response);
        public CommandSender? Sender { get; }
        public CommandType CommandType { get; }
        public ICommand Command { get; }
        public ArraySegment<string> Arguments { get; }
        public string CommandName { get; }
        public bool ExecutedSuccessfully { get; set; }
        public string Response { get; set; }
    }

    public class SendingAdminChatEventArgs : EventArgs, ICancellableEvent
    {
        internal SendingAdminChatEventArgs(CommandSender sender, string message) => (Sender, Message) = (sender, message);
        public CommandSender Sender { get; }
        public string Message { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class SentAdminChatEventArgs : EventArgs
    {
        internal SentAdminChatEventArgs(CommandSender sender, string message) => (Sender, Message) = (sender, message);
        public CommandSender Sender { get; }
        public string Message { get; }
    }

    /// <summary>A new ban, one event for the user id and one for the address.</summary>
    public class BanIssuingEventArgs : EventArgs, ICancellableEvent
    {
        internal BanIssuingEventArgs(BanHandler.BanType banType, BanDetails banDetails) => (BanType, BanDetails) = (banType, banDetails);
        public BanHandler.BanType BanType { get; set; }
        public BanDetails BanDetails { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class BanIssuedEventArgs : EventArgs
    {
        internal BanIssuedEventArgs(BanHandler.BanType banType, BanDetails banDetails) => (BanType, BanDetails) = (banType, banDetails);
        public BanHandler.BanType BanType { get; }
        public BanDetails BanDetails { get; }
    }

    /// <summary>A ban for somebody who has one. The game also tells of the old one's end and the new one's start; the
    /// server only of this.</summary>
    public class BanUpdatingEventArgs : EventArgs, ICancellableEvent
    {
        internal BanUpdatingEventArgs(BanHandler.BanType banType, BanDetails banDetails, BanDetails oldBanDetails) =>
            (BanType, BanDetails, OldBanDetails) = (banType, banDetails, oldBanDetails);
        public BanHandler.BanType BanType { get; set; }
        public BanDetails BanDetails { get; set; }
        public BanDetails OldBanDetails { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class BanUpdatedEventArgs : EventArgs
    {
        internal BanUpdatedEventArgs(BanHandler.BanType banType, BanDetails banDetails, BanDetails oldBanDetails) =>
            (BanType, BanDetails, OldBanDetails) = (banType, banDetails, oldBanDetails);
        public BanHandler.BanType BanType { get; }
        public BanDetails BanDetails { get; }
        public BanDetails OldBanDetails { get; }
    }

    /// <summary>Not for a ban that runs out.</summary>
    public class BanRevokingEventArgs : EventArgs, ICancellableEvent
    {
        internal BanRevokingEventArgs(BanHandler.BanType banType, BanDetails? banDetails) => (BanType, BanDetails) = (banType, banDetails);
        public BanHandler.BanType BanType { get; }
        /// <summary>Null when there is no such ban, as in the game.</summary>
        public BanDetails? BanDetails { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class BanRevokedEventArgs : EventArgs
    {
        internal BanRevokedEventArgs(BanHandler.BanType banType, BanDetails? banDetails) => (BanType, BanDetails) = (banType, banDetails);
        public BanHandler.BanType BanType { get; }
        public BanDetails? BanDetails { get; }
    }
}
