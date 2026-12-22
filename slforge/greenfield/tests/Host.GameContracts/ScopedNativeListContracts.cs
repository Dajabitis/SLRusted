using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Exceptions;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class Program
{
    private static void VerifyScopedNativeListCopy()
    {
        const nint token = 185;
        var table = new Services { Bytes = (uint)sizeof(Services), Major = Services.ContractMajor };
        var native = new NativeGameServices(token, &table, (nuint)sizeof(Services));
        int calls = 0;
        int reentries = 0;
        int[] values = native.ReadList<int>(default, Copy);
        Require(values.SequenceEqual([7, 9]) && calls == 3 && reentries == 3,
            "The live owner preserved the real token and bounded probe/growth retry");

        RejectScope(() => native.ReadList<int>(new CancellationToken(true), NeverCopy),
            GameApiUnavailableReason.ContextRejected);
        var wrongThread = Task.Run(() =>
            RejectScope(() => native.ReadList<int>(default, NeverCopy), GameApiUnavailableReason.WrongThread));
        wrongThread.GetAwaiter().GetResult();

        try
        {
            _ = native.ReadList<int>(default, RejectContext);
            throw new InvalidOperationException("Rejected native context became an empty list.");
        }
        catch (GameApiUnavailableException error) when (error.Reason == GameApiUnavailableReason.ContextRejected) { }
        Require(native.ReadList<int>(default, Empty).Length == 0,
            "A successful empty native list is distinct from denied context and leaves the gate usable");

        native.Revoke();
        RejectScope(() => native.ReadList<int>(default, NeverCopy), GameApiUnavailableReason.ContextRejected);
        Console.WriteLine("PASS: scoped native list copy, bounded retry, deny/empty distinction and retirement");

        int Copy(nint game, int* output, int capacity, int* count)
        {
            Require(game == token && count != null, "Wrong token or count");
            RejectScope(() => native.ReadList<int>(default, NeverCopy), GameApiUnavailableReason.ContextRejected);
            reentries++;
            switch (++calls)
            {
                case 1:
                    Require(output == null && capacity == 0, "Expected count probe");
                    *count = 1;
                    return 0;
                case 2:
                    Require(output != null && capacity == 1, "Expected first copy");
                    *count = 2;
                    return 4;
                case 3:
                    Require(output != null && capacity == 2, "Expected one growth retry");
                    output[0] = 7;
                    output[1] = 9;
                    *count = 2;
                    return 0;
                default:
                    throw new InvalidOperationException("Copy retried unexpectedly.");
            }
        }

        static int NeverCopy(nint game, int* output, int capacity, int* count) =>
            throw new InvalidOperationException("Read adapter was called without admission.");

        static int RejectContext(nint game, int* output, int capacity, int* count) => 1;

        static int Empty(nint game, int* output, int capacity, int* count)
        {
            Require(output == null && capacity == 0 && count != null, "Empty path should only probe");
            *count = 0;
            return 0;
        }

        static void RejectScope(Action action, GameApiUnavailableReason reason)
        {
            try
            {
                action();
                throw new InvalidOperationException("Expected scoped list rejection.");
            }
            catch (GameApiUnavailableException error) when (error.Reason == reason) { }
        }
    }
}
