using System.Runtime.CompilerServices;
using LabApi.Features.Wrappers;

namespace LabApi.Features.Stores;

/// <summary>What a plugin keeps about a player until they leave.</summary>
public abstract class CustomDataStore
{
    private protected static readonly ConditionalWeakTable<Player, Dictionary<Type, CustomDataStore>> Stores = [];

    public Player Owner { get; internal set; } = null!;

    /// <summary>After it was made, with <see cref="Owner"/> set.</summary>
    protected internal virtual void OnInstanceCreated() { }
    /// <summary>When the player has left.</summary>
    protected internal virtual void OnInstanceDestroyed() { }

    internal static void Forget(Player player)
    {
        if (!Stores.TryGetValue(player, out Dictionary<Type, CustomDataStore>? all))
            return;
        Stores.Remove(player);
        foreach (CustomDataStore store in all.Values)
            store.OnInstanceDestroyed();
    }

    internal static void ForgetAll() => Stores.Clear();
}

public abstract class CustomDataStore<TStore> : CustomDataStore where TStore : CustomDataStore<TStore>, new()
{
    public static TStore Get(Player player)
    {
        Dictionary<Type, CustomDataStore> all = Stores.GetOrCreateValue(player);
        if (all.TryGetValue(typeof(TStore), out CustomDataStore? known))
            return (TStore)known;
        TStore made = new() { Owner = player };
        all.Add(typeof(TStore), made);
        made.OnInstanceCreated();
        return made;
    }

    public static bool Exists(Player player) => Stores.TryGetValue(player, out var all) && all.ContainsKey(typeof(TStore));

    public static void Destroy(Player player)
    {
        if (Stores.TryGetValue(player, out var all) && all.Remove(typeof(TStore), out CustomDataStore? store))
            store.OnInstanceDestroyed();
    }

    public void Destroy() => Destroy(Owner);
}

/// <summary>Only what older plugins register; stores need no list.</summary>
public static class CustomDataStoreManager
{
    public static bool RegisterStore<T>() where T : CustomDataStore<T>, new() => true;
    public static void UnregisterStore<T>() where T : CustomDataStore<T>, new() { }
}
