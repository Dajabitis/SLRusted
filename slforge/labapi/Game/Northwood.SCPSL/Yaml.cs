using System.ComponentModel;
using YamlDotNet.Core;
using YamlDotNet.Serialization;
using YamlDotNet.Serialization.ObjectGraphVisitors;
using YamlDotNet.Serialization.TypeInspectors;

namespace Serialization;

/// <summary>Finds the <see cref="DescriptionAttribute"/> of the properties, for <see cref="CommentsObjectGraphVisitor"/>.</summary>
public class CommentGatheringTypeInspector(ITypeInspector innerTypeDescriptor) : TypeInspectorSkeleton
{
    public override IEnumerable<IPropertyDescriptor> GetProperties(Type type, object? container) =>
        innerTypeDescriptor.GetProperties(type, container).Select(property => new Described(property));

    private sealed class Described(IPropertyDescriptor inner) : IPropertyDescriptor
    {
        public string Name => inner.Name;
        public bool CanWrite => inner.CanWrite;
        public Type Type => inner.Type;
        public Type? TypeOverride { get => inner.TypeOverride; set => inner.TypeOverride = value; }
        public int Order { get => inner.Order; set => inner.Order = value; }
        public ScalarStyle ScalarStyle { get => inner.ScalarStyle; set => inner.ScalarStyle = value; }
        public T GetCustomAttribute<T>() where T : Attribute => inner.GetCustomAttribute<T>();
        public void Write(object target, object? value) => inner.Write(target, value);

        public IObjectDescriptor Read(object target) =>
            new CommentedValue(inner.Read(target), inner.GetCustomAttribute<DescriptionAttribute>()?.Description);
    }
}

internal sealed class CommentedValue(IObjectDescriptor inner, string? comment) : IObjectDescriptor
{
    public string? Comment { get; } = comment;
    public object? Value => inner.Value;
    public Type Type => inner.Type;
    public Type StaticType => inner.StaticType;
    public ScalarStyle ScalarStyle => inner.ScalarStyle;
}

/// <summary>Writes the descriptions as comments above their properties.</summary>
public class CommentsObjectGraphVisitor(IObjectGraphVisitor<IEmitter> nextVisitor) : ChainedObjectGraphVisitor(nextVisitor)
{
    public override bool EnterMapping(IPropertyDescriptor key, IObjectDescriptor value, IEmitter context)
    {
        if (value is CommentedValue { Comment: { } comment })
            context.Emit(new YamlDotNet.Core.Events.Comment(comment, false));
        return base.EnterMapping(key, value, context);
    }
}
