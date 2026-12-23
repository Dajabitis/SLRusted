using System.Globalization;
using System.Reflection;

namespace SLForge.SDK.Plugin;

/// <summary>
/// Makes a method a command. The method runs at once on the server thread, can use the live game and
/// answers the sender with the string it returns (or "Done." for void). Methods of the plugin class
/// register themselves; use <see cref="IPluginCommands.RegisterFrom"/> for other classes.
/// <para>Parameters are read from what the sender typed: <see cref="Player"/> (Remote Admin ID or
/// nickname), <c>IReadOnlyList&lt;Player&gt;</c> ("all", "2.5.7" or one player), string, bool, whole and
/// decimal numbers, enums and <see cref="TimeSpan"/> ("30s", "10m", "2h", "7d"). A last string takes the
/// rest of the line. Default values make parameters optional. <c>[Sender] Player</c> and
/// <see cref="PluginCommandContext"/> are not typed: they are who ran the command.</para>
/// <para>Wrong input is answered with the usage. Throw <see cref="CommandException"/> to refuse.</para>
/// </summary>
/// <param name="name">One word, or two for a subcommand: "fun grenade".</param>
/// <param name="description">Shown with the usage.</param>
[AttributeUsage(AttributeTargets.Method)]
public sealed class CommandAttribute(string name, string description = "") : Attribute
{
    public string Name { get; } = name;
    public string Description { get; } = description;
    /// <summary>Required Remote Admin permission, such as <c>nameof(AdminPermission.GivingItems)</c>,
    /// or a custom one granted in config_remoteadmin.txt.</summary>
    public string? Permission { get; set; }
    /// <summary>Lets every player run it, also from the client console. A command needs this or
    /// <see cref="Permission"/>.</summary>
    public bool Everyone { get; set; }
    /// <summary>Other names; for a subcommand, other names of its second word.</summary>
    public string[] Aliases { get; set; } = [];
}

/// <summary>Marks the <see cref="Player"/> parameter that is the player who ran the command.</summary>
[AttributeUsage(AttributeTargets.Parameter)]
public sealed class SenderAttribute : Attribute;

/// <summary>Refuses a command. The sender sees the message as an error.</summary>
public sealed class CommandException(string message) : Exception(message);

/// <summary>One <see cref="CommandAttribute"/> method.</summary>
internal sealed class DeclaredCommand
{
    readonly object target;
    readonly MethodInfo method;
    readonly ParameterInfo[] parameters;
    readonly ParameterInfo[] typed;

    DeclaredCommand(object target, MethodInfo method, CommandAttribute attribute)
    {
        this.target = target;
        this.method = method;
        Attribute = attribute;
        Words = attribute.Name.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        parameters = method.GetParameters();
        typed = [.. parameters.Where(p => !IsSender(p))];

        if (Words.Length is not (1 or 2)) throw Invalid("its name must be one or two words");
        if (attribute.Everyone == attribute.Permission is not null)
            throw Invalid("set either Permission or Everyone = true");
        if (method.ReturnType != typeof(void) && method.ReturnType != typeof(string))
            throw Invalid("it must return string or void");
        if (method.ContainsGenericParameters || parameters.Any(p => p.ParameterType.IsByRef))
            throw Invalid("it cannot be generic or have ref and out parameters");
        // An async void method would continue away from the server thread.
        if (method.IsDefined(typeof(System.Runtime.CompilerServices.AsyncStateMachineAttribute)))
            throw Invalid("it cannot be async");
        foreach (var parameter in typed)
            if (!CanRead(ValueType(parameter)))
                throw Invalid($"parameter '{parameter.Name}' has unsupported type {parameter.ParameterType.Name}");
        for (int i = 1; i < typed.Length; i++)
            if (typed[i - 1].HasDefaultValue && !typed[i].HasDefaultValue)
                throw Invalid($"parameter '{typed[i].Name}' cannot follow an optional one");
    }

    internal CommandAttribute Attribute { get; }
    internal string[] Words { get; }

    internal string Usage => string.Join(' ', Words.Concat(typed.Select((p, i) =>
    {
        var name = p.Name + (TakesRest(i) ? "..." : "");
        return p.HasDefaultValue ? $"[{name}]" : $"<{name}>";
    }))) + (Attribute.Description.Length == 0 ? "" : $" - {Attribute.Description}");

    internal static List<DeclaredCommand> In(object source)
    {
        var found = new List<DeclaredCommand>();
        for (var type = source.GetType(); type is not null && type != typeof(object); type = type.BaseType)
            foreach (var method in type.GetMethods(BindingFlags.Instance | BindingFlags.Static |
                BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
                // An override inherits nothing here, so it is declared once, where the attribute is.
                if (method.GetCustomAttribute<CommandAttribute>(inherit: false) is { } attribute)
                    found.Add(new(source, method, attribute));
        return found;
    }

    internal string Run(PluginCommandContext context, IReadOnlyList<string> args)
    {
        int next = 0;
        var values = new object?[parameters.Length];
        for (int i = 0; i < parameters.Length; i++)
        {
            var parameter = parameters[i];
            if (parameter.ParameterType == typeof(PluginCommandContext)) values[i] = context;
            else if (IsSender(parameter))
                values[i] = context.TryGetPlayer(out var sender) ? sender
                    : throw new CommandException("Only a player can use this command.");
            else if (next >= args.Count)
                values[i] = parameter.HasDefaultValue ? DefaultValue(parameter)
                    : throw new CommandException($"Usage: {Usage}");
            else if (TakesRest(Array.IndexOf(typed, parameter)))
            {
                values[i] = string.Join(' ', args.Skip(next));
                next = args.Count;
            }
            else values[i] = Read(parameter, args[next++]);
        }
        if (next < args.Count) throw new CommandException($"Usage: {Usage}");
        return method.Invoke(target, BindingFlags.DoNotWrapExceptions, null, values, null) as string
            ?? (method.ReturnType == typeof(void) ? "Done." : "");
    }

    bool TakesRest(int index) => index == typed.Length - 1 && typed[index].ParameterType == typeof(string);

    static bool IsSender(ParameterInfo parameter) =>
        parameter.ParameterType == typeof(PluginCommandContext) ||
        (parameter.ParameterType == typeof(Player) && parameter.IsDefined(typeof(SenderAttribute)));

    static Type ValueType(ParameterInfo parameter) =>
        Nullable.GetUnderlyingType(parameter.ParameterType) ?? parameter.ParameterType;

    // Reflection reports null for the default of a struct and a number for that of an enum.
    static object? DefaultValue(ParameterInfo parameter)
    {
        var type = ValueType(parameter);
        if (parameter.DefaultValue is not { } value)
            return parameter.ParameterType.IsValueType ? Activator.CreateInstance(parameter.ParameterType) : null;
        return type.IsEnum ? Enum.ToObject(type, value) : value;
    }

    static bool CanRead(Type type) => type.IsEnum || type == typeof(string) || type == typeof(bool) ||
        type == typeof(Player) || type == typeof(IReadOnlyList<Player>) || type == typeof(TimeSpan) || IsNumber(type);

    static bool IsNumber(Type type) => Type.GetTypeCode(type) is >= TypeCode.SByte and <= TypeCode.Decimal;

    object Read(ParameterInfo parameter, string text)
    {
        var type = ValueType(parameter);
        if (type == typeof(string)) return text;
        if (type == typeof(Player)) return FindPlayer(text);
        if (type == typeof(IReadOnlyList<Player>)) return FindPlayers(text);
        if (type.IsEnum)
            return Enum.TryParse(type, text, ignoreCase: true, out var value) && Enum.IsDefined(type, value!) ? value!
                : throw Wrong(parameter, text, Enum.GetNames(type) is { Length: <= 20 } names
                    ? $"one of: {string.Join(", ", names)}" : $"a {type.Name} name or number");
        if (type == typeof(bool))
            return text.ToLowerInvariant() switch
            {
                "true" or "on" or "yes" or "1" => true,
                "false" or "off" or "no" or "0" => false,
                _ => throw Wrong(parameter, text, "on or off"),
            };
        if (type == typeof(TimeSpan))
            return TryReadTime(text, out var time) ? time : throw Wrong(parameter, text, "a time such as 30s, 10m, 2h or 7d");
        try
        {
            var number = Convert.ChangeType(text, type, CultureInfo.InvariantCulture);
            if (number is not (float or double) || double.IsFinite(Convert.ToDouble(number))) return number;
        }
        catch (Exception error) when (error is FormatException or OverflowException) { }
        throw Wrong(parameter, text, type == typeof(float) || type == typeof(double) || type == typeof(decimal)
            ? "a number" : "a whole number in range");
    }

    static bool TryReadTime(string text, out TimeSpan time)
    {
        time = default;
        double seconds = char.ToLowerInvariant(text[^1]) switch { 's' => 1, 'm' => 60, 'h' => 3600, 'd' => 86400, _ => 0 };
        if (seconds == 0 || !uint.TryParse(text[..^1], NumberStyles.None, CultureInfo.InvariantCulture, out var count))
            return false;
        seconds *= count;
        if (seconds > TimeSpan.MaxValue.TotalSeconds) return false;
        time = TimeSpan.FromSeconds(seconds);
        return true;
    }

    static Player FindPlayer(string text) => Player.Find(text)
        ?? throw new CommandException($"No single player matches '{text}'.");

    static IReadOnlyList<Player> FindPlayers(string text)
    {
        if (text is "*" || text.Equals("all", StringComparison.OrdinalIgnoreCase))
            // Connection 0 is the server's own player.
            return [.. Player.List.Where(player => player.ConnectionId != 0)];
        // Remote Admin separates selected player IDs with dots.
        var ids = text.Split('.', StringSplitOptions.RemoveEmptyEntries);
        return ids.Length > 1 && ids.All(id => int.TryParse(id, NumberStyles.None, CultureInfo.InvariantCulture, out _))
            ? [.. ids.Distinct().Select(FindPlayer)] : [FindPlayer(text)];
    }

    CommandException Wrong(ParameterInfo parameter, string text, string expected) =>
        new($"'{text}' is not a valid {parameter.Name}, expected {expected}.\nUsage: {Usage}");

    ArgumentException Invalid(string reason) =>
        new($"[Command(\"{Attribute.Name}\")] {method.DeclaringType?.Name}.{method.Name}: {reason}");
}

/// <summary>Commands sharing their first word. Each keeps its own permission.</summary>
internal sealed class DeclaredCommandGroup(string name, IReadOnlyList<DeclaredCommand> commands)
{
    internal string Usage => $"{name}:\n" + string.Join('\n', commands.Select(command => $"  {command.Usage}"));

    internal DeclaredCommand? Find(IReadOnlyList<string> args) => args.Count == 0 ? null
        : commands.FirstOrDefault(command => command.Words[1].Equals(args[0], StringComparison.OrdinalIgnoreCase) ||
            command.Attribute.Aliases.Contains(args[0], StringComparer.OrdinalIgnoreCase));

    internal string Run(PluginCommandContext context) => Find(context.Args) is { } command
        ? command.Run(context, [.. context.Args.Skip(1)]) : throw new CommandException(Usage);

    internal void Validate()
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var command in commands)
            foreach (var word in command.Attribute.Aliases.Append(command.Words[1]))
                if (word.Length == 0 || word.Any(char.IsWhiteSpace) || !names.Add(word))
                    throw new ArgumentException($"[Command(\"{command.Attribute.Name}\")]: '{word}' is empty or already used in '{name}'");
    }
}
