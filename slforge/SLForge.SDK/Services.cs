using System.Runtime.CompilerServices;

[assembly: InternalsVisibleTo("SLForge.Host")]

namespace SLForge.SDK;

public interface IModuleContext
{
    IServiceAccess Services { get; }
    IRemoteClient Remote { get; }
}

public interface IServiceAccess
{
    T Get<T>() where T : class;
    void Register<T>(T service) where T : class;
}

/// <summary>Asynchronous request and event channel to an explicitly exported Rust service.</summary>
public interface IRemoteClient
{
    Task<T> CallAsync<T>(string service, uint version, string method, object arguments);
    IDisposable Subscribe<T>(string service, uint version, string name, Action<T> handler);
}

[AttributeUsage(AttributeTargets.Class)]
public sealed class RemoteServiceAttribute : Attribute { }

public sealed class ServiceCallException : Exception
{
    public string Code { get; }
    public ServiceCallException(string code, string message) : base(message) => Code = code;
}
