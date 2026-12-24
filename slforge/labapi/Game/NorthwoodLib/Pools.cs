using System.Collections.Concurrent;
using System.Text;

namespace NorthwoodLib.Pools;

public sealed class ListPool<T>
{
    private const int SmallestCapacity = 512;
    private readonly ConcurrentQueue<List<T>> _free = new();

    public static readonly ListPool<T> Shared = new();

    public List<T> Rent() => _free.TryDequeue(out List<T>? list) ? list : new List<T>(SmallestCapacity);

    public List<T> Rent(int capacity)
    {
        List<T> list = Rent();
        list.EnsureCapacity(capacity);
        return list;
    }

    public List<T> Rent(IEnumerable<T> enumerable)
    {
        List<T> list = Rent();
        list.AddRange(enumerable);
        return list;
    }

    public void Return(List<T> obj)
    {
        obj.Clear();
        _free.Enqueue(obj);
    }
}

public sealed class StringBuilderPool
{
    private const int SmallestCapacity = 512;
    private readonly ConcurrentQueue<StringBuilder> _free = new();

    public static readonly StringBuilderPool Shared = new();

    public StringBuilder Rent() => _free.TryDequeue(out StringBuilder? builder) ? builder : new StringBuilder(SmallestCapacity);

    public StringBuilder Rent(int capacity)
    {
        StringBuilder builder = Rent();
        builder.EnsureCapacity(capacity);
        return builder;
    }

    public StringBuilder Rent(string text) => Rent().Append(text);

    public void Return(StringBuilder obj)
    {
        obj.Clear();
        _free.Enqueue(obj);
    }

    public string ToStringReturn(StringBuilder builder)
    {
        string text = builder.ToString();
        Return(builder);
        return text;
    }
}
