namespace SLForge.SDK.Native;

/// <summary>Wire conventions shared by the game tables, not by the module service ABI.</summary>
internal static unsafe class GameInterop
{
    private const int Success = 0;
    private const int ContextRejected = 1;
    private const int Unavailable = 2;
    private const int InvalidArgument = 3;
    private const int BufferTooSmall = 4;

    internal static void Check(int status)
    {
        if (status == Success)
        {
            return;
        }

        throw status switch
        {
            ContextRejected => new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected),
            Unavailable => new GameEntityUnavailableException("Entity or requested component is missing or stale"),
            InvalidArgument => new GameApiArgumentException(),
            _ => new GameApiCallException(status)
        };
    }

    // Only missing, stale or declined operations are ordinary Try failures.
    internal static bool Accepted(int status)
    {
        if (status == Unavailable)
        {
            return false;
        }

        Check(status);
        return true;
    }

    // A malformed successful reply is not a caller argument exception.
    internal static GameApiCallException InvalidResult() => new(InvalidArgument);

    internal static void ValidateCount(int count, int limit)
    {
        if (count < 0 || count > limit)
        {
            throw InvalidResult();
        }
    }

    internal delegate int CopyBuffer<T>(T* output, int capacity, int* count) where T : unmanaged;

    // Owner-thread probe and copy cannot overlap a tick. Retry only a reported
    // growth on copy, once. Never expose a partial result on an error status.
    internal static T[] ReadBuffer<T>(CopyBuffer<T> copy, int limit) where T : unmanaged
    {
        int count = 0;
        Check(copy(null, 0, &count));
        for (int attempt = 0; attempt < 2; attempt++)
        {
            ValidateCount(count, limit);
            if (count == 0)
            {
                return Array.Empty<T>();
            }

            var result = new T[count];
            int written = 0;
            int status;
            fixed (T* pointer = result)
            {
                status = copy(pointer, count, &written);
            }

            if (status == BufferTooSmall && written > count)
            {
                count = written;
                continue;
            }

            Check(status);
            ValidateCount(written, count);
            if (written != count)
            {
                Array.Resize(ref result, written);
            }

            return result;
        }

        throw new GameApiCallException(BufferTooSmall);
    }
}
