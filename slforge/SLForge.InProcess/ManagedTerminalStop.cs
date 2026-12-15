namespace SLForge.InProcess;

internal static class ManagedTerminalStop
{
    // Existing StopHost statuses: 1 is no host (handled by EntryPoint), 2
    // refuses preflight without detaching, 0 acknowledges a terminal detach.
    // Once detached, do not stop cleanup because one operation failed.
    // The host's SDK resets revoke their owner/callback state before
    // bookkeeping; this does not guarantee every plugin allocator was freed.
    internal static int Run(Action preflight, Action detach,
        params (string Name, Action Run)[] cleanup)
    {
        try { preflight(); }
        catch (Exception) { return 2; }

        detach();
        foreach (var (name, action) in cleanup)
        {
            try
            {
                action();
#if SLFORGE_TERMINAL_STOP_CONTRACT
                HybridTerminalStopFixture.Record("ok", name);
#endif
            }
            catch (Exception)
            {
                // A failed unload may leave plugin-owned allocations. Report
                // the step without letting diagnostics block later resets.
                try { Console.Error.WriteLine("SLForge terminal cleanup failed: " + name); }
                catch (Exception) { }
#if SLFORGE_TERMINAL_STOP_CONTRACT
                HybridTerminalStopFixture.Record("failed", name);
#endif
            }
        }
        return 0;
    }
}
