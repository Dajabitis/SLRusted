using System.Diagnostics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;

internal static unsafe partial class Program
{
    static int DamageMatrix()
    {
        const int rounds = 7;
        foreach (int listeners in new[] { 0, 1, 10, 100 })
        {
            var modes = new List<string> { "legacy" };
#if !SLFORGE_BASELINE_21
            modes.Add("facade");
#endif
            int iterations = listeners == 100 ? 20_000 : 100_000;
            var jobs = modes.SelectMany(mode => new[] { false, true }.Select(fresh =>
            {
                var plugin = new DamageCostProbe();
                plugin.Register(listeners, mode == "facade");
                static BeforeDamageEvent Build() => BeforeDamageEvent.FromHost(
                    1, 101, 11, 1001, 2, 102, 12, 1002, 10, false,
                    DamageKind.Universal, DamageTranslation.Unknown
#if !SLFORGE_BASELINE_21
                    , 6, false, false
#endif
                );
                var single = Build();
                void Run(int steps)
                {
                    for (int i = 0; i < steps; ++i)
                    {
                        var hit = fresh ? Build() : single;
                        if (!fresh) hit.RestoreState(10, false);
                        plugin.DispatchDamageTyped(hit);
                        if (hit.IsCancelled || hit.Damage != 10 + listeners)
                            throw new InvalidOperationException("Listener result mismatch");
                    }
                }
                Run(10_000);
                return (mode, fresh, plugin, run:(Action<int>)Run, times:new double[rounds]);
            })).ToArray();
            for (int r = 0; r < rounds; ++r)
                for (int j = 0; j < jobs.Length; ++j)
                {
                    var job = jobs[(r + j) % jobs.Length];
                    long start = Stopwatch.GetTimestamp();
                    job.run(iterations);
                    job.times[r] = (Stopwatch.GetTimestamp() - start) * 1e9 / Stopwatch.Frequency / iterations;
                }
            foreach (var job in jobs)
            {
                long start = GC.GetAllocatedBytesForCurrentThread();
                job.run(iterations);
                double bytes = (GC.GetAllocatedBytesForCurrentThread() - start) / (double)iterations;
                string rows = string.Join(",", job.times.Select(t => t.ToString("F2", System.Globalization.CultureInfo.InvariantCulture)));
                Array.Sort(job.times);
                var path = job.fresh ? "managed-new" : "managed-reuse";
                Console.WriteLine(FormattableString.Invariant(
                    $"SLFORGE_COST path={path} mode={job.mode} n={listeners} iter={iterations} median={job.times[rounds / 2]:F2} managed_B={bytes:F3} ns={rows}"));
                job.plugin.ClearEventSubscriptions();
                var retired = new BeforeDamageEvent(1, 2, 10);
                job.plugin.DispatchDamageTyped(retired);
                if (retired.Damage != 10) throw new InvalidOperationException("Retired handler ran");
            }
        }
        Console.WriteLine("SLFORGE_MANAGED_MATRIX_VERIFIED");
        return 0;
    }
}
