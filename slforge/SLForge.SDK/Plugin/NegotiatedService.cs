using System.Buffers.Binary;

namespace SLForge.SDK.Plugin;

/// <summary>Strict method-only service binding. Does not use the legacy ABI-22 service bridge.</summary>
public sealed unsafe class NegotiatedService : IDisposable
{
    const int MaxFrame = 1024 * 1024;
    static delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, ulong, ulong, byte*, int, byte*, int, int*, int> call;
    static IntPtr context;
    static int owner;
    static readonly Dictionary<object, ulong> Scopes = new(ReferenceEqualityComparer.Instance);

    readonly object scope;
    readonly ulong epoch;
    readonly ulong binding;
    ulong request;
    bool disposed;

    NegotiatedService(object scope, ulong epoch, ulong binding)
    {
        this.scope = scope;
        this.epoch = epoch;
        this.binding = binding;
    }

    internal static void Configure(IntPtr callback, IntPtr callbackContext)
    {
        if (call != null) throw new InvalidOperationException("NegotiatedServiceV1 is already installed");
        context = callbackContext;
        call = (delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, ulong, ulong, byte*, int, byte*, int, int*, int>)callback;
        owner = System.Environment.CurrentManagedThreadId;
    }

    internal static void Reset()
    {
        call = null;
        context = IntPtr.Zero;
        owner = 0;
        Scopes.Clear();
    }

    internal static void BeginScope(object scope)
    {
        if (call != null && owner == System.Environment.CurrentManagedThreadId) Scopes.Add(scope, 0);
    }

    internal static void EndScope(object scope)
    {
        try { RetireScope(scope); }
        catch (Exception e) { Console.Error.WriteLine($"SLForge negotiated epoch retirement: {e.Message}"); }
    }

    internal static void RetireScope(object scope)
    {
        if (call == null) return;
        CheckOwner();
        if (!Scopes.TryGetValue(scope, out var epoch)) return;
        if (epoch != 0) _ = Exchange(1, epoch, 0, 0, [], 4096);
        Scopes.Remove(scope);
    }

    static void CheckOwner()
    {
        if (call == null) throw new ServiceCallException("feature_unavailable", "NegotiatedServiceV1 is not installed");
        if (owner != System.Environment.CurrentManagedThreadId) throw new ServiceCallException("wrong_thread", "Negotiated services require the owner thread");
    }

    public static NegotiatedService Bind(string service, uint version, string fingerprint)
    {
        CheckOwner();
        var tag = SlForgeNative.SubscriptionTag;
        if (tag is null || !Scopes.TryGetValue(tag, out var epoch))
            throw new ServiceCallException("stale_epoch", "No live plugin epoch for negotiated binding");
        if (!fingerprint.StartsWith("sha256:", StringComparison.Ordinal) || fingerprint.Length != 71)
            throw new ArgumentException("Expected SHA-256 service fingerprint", nameof(fingerprint));
        var input = new AbiWriter();
        input.String(service);
        input.UInt32(version);
        input.Bytes(Convert.FromHexString(fingerprint[7..]));
        if (epoch == 0)
        {
            epoch = ReadHandle(Exchange(0, 0, 0, 0, [], 4096));
            Scopes[tag] = epoch;
        }
        var binding = ReadHandle(Exchange(2, epoch, 0, 0, input.ToArray(), 4096));
        return new NegotiatedService(tag, epoch, binding);
    }

    static ulong ReadHandle(byte[] bytes)
    {
        if (bytes.Length != 8) throw new ServiceCallException("native_error", "Invalid negotiated handle response");
        var handle = BinaryPrimitives.ReadUInt64LittleEndian(bytes);
        if (handle == 0) throw new ServiceCallException("native_error", "Empty negotiated handle response");
        return handle;
    }

    public byte[] Invoke(string method, byte[] payload)
    {
        CheckOwner();
        if (disposed || !ReferenceEquals(scope, SlForgeNative.SubscriptionTag) ||
            !Scopes.TryGetValue(scope, out var active) || active != epoch)
            throw new ServiceCallException("stale_epoch", "Negotiated binding is outside its original live plugin epoch");
        ArgumentNullException.ThrowIfNull(payload);
        var input = new AbiWriter();
        input.String(method);
        input.Bytes(payload);
        if (request == ulong.MaxValue) throw new InvalidOperationException("Negotiated request IDs exhausted");
        return Exchange(3, epoch, binding, ++request, input.ToArray(), 4096);
    }

    public void Dispose()
    {
        if (disposed) return;
        if (call != null)
        {
            CheckOwner();
            if (ReferenceEquals(scope, SlForgeNative.SubscriptionTag) &&
                Scopes.TryGetValue(scope, out var active) && active == epoch)
                _ = Exchange(4, epoch, binding, 0, [], 4096);
            else if (Scopes.ContainsKey(scope))
                throw new ServiceCallException("stale_epoch", "Cannot dispose a binding from another plugin scope");
        }
        disposed = true;
    }

    static byte[] Exchange(uint operation, ulong epoch, ulong binding, ulong request, byte[] input, int capacity)
    {
        if (input.Length > MaxFrame) throw new ServiceCallException("invalid_argument", "Negotiated service input is too large");
        for (int attempt = 0; attempt < 2; attempt++)
        {
            var output = new byte[capacity];
            int written = 0;
            int status;
            fixed (byte* a = input, b = output)
                status = call(context, operation, epoch, binding, request, a, input.Length, b, output.Length, &written);
            if (status == 3 && operation == 3 && attempt == 0 && written > capacity && written <= MaxFrame)
            {
                capacity = written;
                continue;
            }
            if (written >= 0 && written <= output.Length)
            {
                var response = output.AsSpan(0, written);
                if (status == 0) return response.ToArray();
                if (status == 1)
                {
                    var error = new AbiReader(response);
                    var code = error.String();
                    var message = error.String();
                    error.Finish();
                    throw new ServiceCallException(code, message);
                }
            }
            throw new ServiceCallException("native_error", $"Negotiated service call failed: {status}");
        }
        throw new ServiceCallException("native_error", "Invalid negotiated retry");
    }
}
