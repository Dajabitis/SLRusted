namespace SLForge.SDK.Plugin;

public abstract partial class Plugin
{
    /// <summary>Typed gameplay targets; registration is only valid inside OnEnabled.</summary>
    public PluginPatches Patches { get; } = new();
}

public sealed class PluginPatches
{
    internal PluginPatches() { }
    public DamagePatches Damage { get; } = new();
    public MedkitActivationHooks Medkit { get; } = new();
}

/// <summary>Copied post-armor arguments. Only the amount can be staged by a prefix.</summary>
public readonly record struct DamageArguments(float Amount, float Multiplier);

public readonly record struct DamagePrefix(float Amount, bool SkipOriginal)
{
    public static DamagePrefix Continue(float amount) => new(amount, false);
    /// <summary>End prefixes and skip replacement/original, but still run postfixes.</summary>
    public static DamagePrefix Skip(float result) => new(result, true);
}

internal sealed record DamageRegistration(string Id, int Kind, int Order,
    Func<DamageArguments, float, DamagePrefix> Handler);

/// <summary>Lower order runs first, then global ordinal ID. Unload revokes this generation.</summary>
public sealed class DamagePatches
{
    public const string Target = "Combat.StandardDamageScale";
    public const uint Schema = 1;
    internal Action<DamageRegistration>? Register;
    internal DamagePatches() { }

    public void Prefix(string id, Func<DamageArguments, DamagePrefix> handler, int order = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Add(new(id, 1, order, (args, _) => handler(args)));
    }

    /// <summary>At most one live replacement across both languages.</summary>
    public void Replace(string id, Func<DamageArguments, float> handler, int order = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Add(new(id, 2, order, (args, _) => DamagePrefix.Continue(handler(args))));
    }

    public void Postfix(string id, Func<DamageArguments, float, float> handler, int order = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Add(new(id, 3, order, (args, current) => DamagePrefix.Continue(handler(args, current))));
    }

    void Add(DamageRegistration patch)
    {
        if (string.IsNullOrEmpty(patch.Id) || patch.Id.Length > 128 ||
            patch.Id.Any(c => !char.IsAsciiLetterOrDigit(c) && c is not ('.' or ':' or '_' or '-')))
            throw new ArgumentException("Expected 1..128 ASCII letters, digits or .:_- in patch ID");
        var register = Register ?? throw new InvalidOperationException("Register damage patches inside OnEnabled");
        register(patch);
    }
}
