namespace CommandSystem
{
    public interface ICommandSender
    {
        string LogName { get; }
        void Respond(string message, bool success = true);
    }

    public interface ICommand
    {
        string Command { get; }
        string[] Aliases { get; }
        string Description { get; }
        bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response);
    }

    public interface IUsageProvider
    {
        string[] Usage { get; }
    }

    public interface ICommandHandler
    {
        IEnumerable<ICommand> AllCommands { get; }
        bool TryGetCommand(string query, out ICommand command);
        void RegisterCommand(ICommand command);
        void UnregisterCommand(ICommand command);
        void ClearCommands();
        void LoadGeneratedCommands();
    }

    [AttributeUsage(AttributeTargets.Class, AllowMultiple = true, Inherited = false)]
    public class CommandHandlerAttribute(Type type) : Attribute
    {
        internal Type Type { get; } = type;
    }

    public abstract class CommandHandler : ICommandHandler
    {
        protected readonly Dictionary<string, ICommand> Commands = new(StringComparer.OrdinalIgnoreCase);
        protected readonly Dictionary<string, string> CommandAliases = new(StringComparer.OrdinalIgnoreCase);

        public virtual IEnumerable<ICommand> AllCommands => Commands.Values;

        public virtual bool TryGetCommand(string query, out ICommand command) =>
            Commands.TryGetValue(CommandAliases.GetValueOrDefault(query, query), out command!);

        public virtual void RegisterCommand(ICommand command)
        {
            if (string.IsNullOrWhiteSpace(command.Command))
                throw new ArgumentException($"Command of {command.GetType().FullName} has no name");
            Commands.Add(command.Command, command);
            foreach (string alias in command.Aliases ?? [])
                if (!string.IsNullOrWhiteSpace(alias))
                    CommandAliases.Add(alias, command.Command);
        }

        public virtual void UnregisterCommand(ICommand command)
        {
            Commands.Remove(command.Command);
            foreach (string alias in command.Aliases ?? [])
                CommandAliases.Remove(alias);
        }

        public virtual void ClearCommands()
        {
            Commands.Clear();
            CommandAliases.Clear();
        }

        public abstract void LoadGeneratedCommands();
    }
}

// In the game this one has no namespace.
public abstract class ParentCommand : CommandSystem.CommandHandler, CommandSystem.ICommand
{
    public abstract string Command { get; }
    public abstract string[] Aliases { get; }
    public abstract string Description { get; }

    public bool Execute(ArraySegment<string> arguments, CommandSystem.ICommandSender sender, out string response) =>
        arguments.Count > 0 && TryGetCommand(arguments[0], out CommandSystem.ICommand command)
            ? command.Execute(arguments[1..], sender, out response)
            : ExecuteParent(arguments, sender, out response);

    protected abstract bool ExecuteParent(ArraySegment<string> arguments, CommandSystem.ICommandSender sender, out string response);
}
