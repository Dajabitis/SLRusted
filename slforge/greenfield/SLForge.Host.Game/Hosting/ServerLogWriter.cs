using System.Text;

namespace SLForge.Greenfield.Game;

/// <summary>A console writer whose lines go to the server's log.</summary>
/// <remarks>Text written in pieces waits for its line end; a whole message stays one entry.</remarks>
internal sealed unsafe class ServerLogWriter(delegate* unmanaged[Cdecl]<byte*, int, void> log, TextWriter? also)
    : TextWriter
{
    private const int MaxPending = 16 * 1024;

    private readonly delegate* unmanaged[Cdecl]<byte*, int, void> log = log;
    private readonly StringBuilder pending = new();

    public override Encoding Encoding => Encoding.UTF8;

    public override void Write(char value)
    {
        lock (pending)
        {
            also?.Write(value);
            if (value != '\n' && pending.Length < MaxPending) pending.Append(value);
            else Send();
        }
    }

    public override void Write(string? value)
    {
        lock (pending)
            foreach (char c in value ?? "") Write(c);
    }

    public override void WriteLine() => Write('\n');

    public override void WriteLine(string? value)
    {
        lock (pending)
        {
            also?.WriteLine(value);
            pending.Append(value);
            Send();
        }
    }

    public override void Flush() => also?.Flush();

    private void Send()
    {
        byte[] text = Encoding.UTF8.GetBytes(pending.ToString());
        pending.Clear();
        if (text.Length == 0) return;
        fixed (byte* start = text) log(start, text.Length);
    }
}
