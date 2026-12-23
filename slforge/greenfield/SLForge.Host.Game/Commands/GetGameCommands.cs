using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int GetGameCommands(nint token, void* output, nuint capacity)
    {
        if (output == null || capacity < (nuint)sizeof(Commands) ||
            RuntimeInformation.ProcessArchitecture != Architecture.X64 || !BitConverter.IsLittleEndian)
            return (int)CommandStatus.Invalid;
        if (ManagedEventOwner.EnterCommands(token, out var owner, out _) != GameOwnerStatus.Ok)
            return (int)CommandStatus.Unavailable;
        try
        {
            *(Commands*)output = new() { Bytes = (uint)sizeof(Commands), Major = 1,
                Query = &QueryCommand, Complete = &CompleteCommand };
            return (int)CommandStatus.Ok;
        }
        finally { owner!.Exit(); }
    }

    /// <summary>JSON array of the plugins' Remote Admin commands, for the client's suggestions.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int DescribeGameCommands(nint token, byte* output, nuint capacity, nuint* written)
    {
        if (written == null || output == null || capacity is 0 or > 1 << 20) return (int)CommandStatus.Invalid;
        *written = 0;
        try
        {
            if (ManagedEventOwner.EnterCommands(token, out var owner, out var commands) != GameOwnerStatus.Ok)
                return (int)CommandStatus.Unavailable;
            try
            {
                byte[] json = System.Text.Json.JsonSerializer.SerializeToUtf8Bytes(
                    commands!.DescribeRemoteAdmin((plugin, error) => LogError($"{plugin} command description", error)));
                if ((nuint)json.Length > capacity) return (int)CommandStatus.ReplyTooLarge;
                json.CopyTo(new Span<byte>(output, (int)capacity));
                *written = (nuint)json.Length;
                return (int)CommandStatus.Ok;
            }
            finally { owner!.Exit(); }
        }
        catch (Exception error)
        {
            LogError("command list", error);
            return (int)CommandStatus.Unavailable;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int QueryCommand(nint token, CommandRequest* request, CommandClaim* claim,
        byte* permission, uint capacity)
    {
        if (request == null || claim == null || permission == null || capacity != 64 ||
            request->Name == null || request->NameBytes is 0 or > 256 || request->ArgvBytes > 65_536 ||
            (request->ArgvBytes != 0 && request->Argv == null) ||
            request->SenderKind is < 0 or > 3 ||
            ((request->SenderKind is 1 or 3) ? request->Connection < 0 || request->Incarnation == 0
                : request->Connection != -1 || request->Incarnation != 0))
            return (int)CommandStatus.Invalid;
        if (ManagedEventOwner.EnterCommands(token, out var owner, out var commands) != GameOwnerStatus.Ok)
            return (int)CommandStatus.Unavailable;
        long ticket = 0;
        try
        {
            var name = WireText.StrictUtf8.GetString(new ReadOnlySpan<byte>(request->Name, (int)request->NameBytes));
            if (name.Length is 0 or > 64 || name.Any(c => char.IsControl(c) || char.IsWhiteSpace(c)))
                return (int)CommandStatus.Invalid;
            var args = CommandRequestCodec.DecodeArgs(new ReadOnlySpan<byte>(request->Argv, (int)request->ArgvBytes));
            var status = commands!.Query(name, args, (CommandSenderKind)request->SenderKind,
                request->Connection < 0 ? null : request->Connection, request->Incarnation,
                request->Permissions, out ticket, out string? required);
            if (status != CommandClaimResult.Claimed)
                return (int)(status == CommandClaimResult.Unclaimed ? CommandStatus.Unclaimed :
                    status == CommandClaimResult.Busy ? CommandStatus.Busy : CommandStatus.Unavailable);
            uint count = 0;
            if (required is not null)
            {
                int bytes = WireText.StrictUtf8.GetByteCount(required);
                if (bytes is 0 or > 64) return (int)CommandStatus.Invalid;
                count = (uint)WireText.StrictUtf8.GetBytes(required.AsSpan(), new Span<byte>(permission, 64));
            }
            *claim = new() { Ticket = (ulong)ticket, PermissionBytes = count, Policy = required is null ? 0u : 1u };
            ticket = 0;
            return (int)CommandStatus.Ok;
        }
        catch (ArgumentException) { return (int)CommandStatus.Invalid; }
        catch (Exception) { return (int)CommandStatus.Internal; }
        finally
        {
            try { if (ticket != 0) commands!.Complete(ticket, false, out _); }
            finally { owner!.Exit(); }
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int CompleteCommand(nint token, ulong ticket, uint verdict, byte* response, uint capacity, uint* written)
    {
        if (ticket is 0 or > long.MaxValue || verdict > 1 || response == null || capacity != 65_536 || written == null)
            return (int)CommandStatus.Invalid;
        if (ManagedEventOwner.EnterCommands(token, out var owner, out var commands) != GameOwnerStatus.Ok)
            return (int)CommandStatus.Unavailable;
        try
        {
            var result = commands!.Complete((long)ticket, verdict == 1, out string? text);
            if (result is not (CommandExecutionResult.Handled or CommandExecutionResult.Failed))
                return (int)(result == CommandExecutionResult.Denied ? CommandStatus.Denied :
                    result == CommandExecutionResult.Closed ? CommandStatus.Unavailable : CommandStatus.Stale);
            int size = WireText.StrictUtf8.GetByteCount(text ?? "");
            if (size > 65_536) return (int)CommandStatus.ReplyTooLarge;
            *written = (uint)WireText.StrictUtf8.GetBytes((text ?? "").AsSpan(), new Span<byte>(response, 65_536));
            return (int)(result == CommandExecutionResult.Failed ? CommandStatus.Failed : CommandStatus.Ok);
        }
        catch (Exception) { return (int)CommandStatus.Internal; }
        finally { owner!.Exit(); }
    }
}
