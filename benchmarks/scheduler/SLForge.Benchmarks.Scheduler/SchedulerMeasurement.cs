using System.Diagnostics;
using System.Text.Json;
using SLForge.Benchmarks.Measurement;
using SLForge.Benchmarks.NotRun;
using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.Benchmarks.Scheduler;

/// <summary>
/// Real standalone NextGen scheduler measurement driven by the public
/// DeferredScheduler and a fixed GameClock. Each sample contains complete
/// scenario cycles whose timer units total the manifest's measuredOps. A cycle
/// includes the case's fixed schedule, ticks and teardown. The legacy lane has
/// no public fixed-clock drain boundary, so it remains NOT RUN.
/// </summary>
internal static class SchedulerMeasurement
{
    private static Action Noop => static () => { };

    public static int Run(string[] args, IReadOnlyDictionary<string, string> recordedTypes)
    {
        if (BenchmarkSupport.PeekOption(args, "--lane") != "nextgen")
            return NotRunHarness.Run(args, "scheduler", recordedTypes);

        try
        {
            BenchmarkContext context = BenchmarkSupport.Load(args, "scheduler");
            SchedulerWorkload workload = BuildWorkload(context);
            if (context.MeasuredOps % workload.UnitsPerCycle != 0)
                throw new InvalidOperationException(
                    $"{context.CaseId}: measuredOps {context.MeasuredOps} is not divisible by the fixed " +
                    $"cycle unit count {workload.UnitsPerCycle}.");
            if (context.BatchOps <= 0)
                throw new InvalidOperationException("batchOps must be positive.");

            int measuredCycles = context.MeasuredOps / workload.UnitsPerCycle;
            int warmupCycles = context.WarmupOps == 0
                ? 0
                : Math.Max(1, context.WarmupOps / workload.UnitsPerCycle);

            long totalCycles = (long)(warmupCycles + measuredCycles) * context.Repetitions;
            long executed = 0;
            long cancelled = 0;
            long pendingAfter = 0;
            var samples = new List<Sample>(context.Repetitions * measuredCycles);
            double nanosecondsPerTick = 1_000_000_000d / Stopwatch.Frequency;

            // The one allowed full blocking collection runs before the phase, never
            // between samples or repetitions (REV-0605).
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();

            for (int repetition = 0; repetition < context.Repetitions; repetition++)
            {
                for (int index = 0; index < warmupCycles; index++)
                {
                    CycleResult warmup = workload.RunCycle();
                    executed += warmup.Executed;
                    cancelled += warmup.Cancelled;
                    pendingAfter += warmup.PendingAfter;
                }

                // A scheduler batch is one complete fixed-tick cycle: cycles cannot be
                // split without changing the workload. Each measured cycle is retained
                // as its own per-batch sample; the effective batchOps is UnitsPerCycle.
                for (int index = 0; index < measuredCycles; index++)
                {
                    long beforeAllocated = GC.GetAllocatedBytesForCurrentThread();
                    long before = Stopwatch.GetTimestamp();
                    CycleResult result = workload.RunCycle();
                    long after = Stopwatch.GetTimestamp();
                    long afterAllocated = GC.GetAllocatedBytesForCurrentThread();

                    executed += result.Executed;
                    cancelled += result.Cancelled;
                    pendingAfter += result.PendingAfter;
                    samples.Add(new Sample(
                        workload.UnitsPerCycle,
                        Math.Max(1L, (long)Math.Round((after - before) * nanosecondsPerTick)),
                        Math.Max(0L, afterAllocated - beforeAllocated)));
                }
            }

            if (executed != totalCycles * workload.ExpectedExecutedPerCycle)
                throw new InvalidOperationException(
                    $"{context.CaseId}: executed {executed} callback(s); expected " +
                    $"{totalCycles * workload.ExpectedExecutedPerCycle} for {totalCycles} cycles.");
            if (cancelled != totalCycles * workload.ExpectedCancelledPerCycle)
                throw new InvalidOperationException(
                    $"{context.CaseId}: cancelled {cancelled} handle(s); expected " +
                    $"{totalCycles * workload.ExpectedCancelledPerCycle} for {totalCycles} cycles.");
            if (pendingAfter != totalCycles * workload.ExpectedPendingAfterPerCycle)
                throw new InvalidOperationException(
                    $"{context.CaseId}: pending-after-cycle count {pendingAfter}; expected " +
                    $"{totalCycles * workload.ExpectedPendingAfterPerCycle}.");

            var checks = new Dictionary<string, object?>(workload.Checks)
            {
                ["cyclesMeasuredPerSample"] = measuredCycles,
                ["warmupCyclesPerSample"] = warmupCycles,
                ["totalCycles"] = totalCycles,
                ["executedCallbacks"] = executed,
                ["cancelledHandles"] = cancelled,
                ["pendingAfterCycle"] = pendingAfter,
                ["timerUnitsPerCycle"] = workload.UnitsPerCycle,
                ["operationUnit"] = "one timer/work item in a complete fixed-tick scenario cycle"
            };

            return BenchmarkSupport.WriteMeasured(
                context,
                samples.ToArray(),
                recordedTypes,
                checks,
                "Real NextGen DeferredScheduler workload on a fixed GameClock through public APIs. " +
                "Each retained per-batch sample is one complete fixed-tick scenario cycle; the effective " +
                "batchOps equals the cycle's timer/work units because a cycle cannot be split. Fixed scenario inputs " +
                "and timer counts are preserved. This is a standalone-lane measurement: the pair remains " +
                "NOT COMPARABLE because no public legacy fixed-clock drain boundary exists. No pair comparison " +
                "or performance claim is valid from this file alone.",
                effectiveBatchOps: workload.UnitsPerCycle);
        }
        catch (BenchmarkConfigurationException error)
        {
            Console.Error.WriteLine($"Configuration error: {error.Message}");
            return 2;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"Benchmark harness failed: {error.Message}");
            return 1;
        }
    }

    private static SchedulerWorkload BuildWorkload(BenchmarkContext context)
    {
        JsonElement inputs = context.Inputs;
        string category = GetString(context.CaseRoot, "category");
        int nextGeneration = 0;
        GenerationId NewId()
        {
            nextGeneration++;
            return GenerationId.FromValue("bench-scheduler", nextGeneration);
        }

        return category switch
        {
            "timers" => BuildOneShot(context, inputs, NewId),
            "periodic" => BuildPeriodic(context, inputs, NewId),
            "queue" => BuildBacklog(context, inputs, NewId),
            "cancellation" => BuildCancellation(context, inputs, NewId),
            "unload" => BuildUnload(context, inputs, NewId),
            "load" => BuildLoad(context, inputs, NewId),
            _ => throw new InvalidOperationException(
                $"{context.CaseId}: unsupported scheduler category '{category}' for real measurement.")
        };
    }

    private static SchedulerWorkload BuildOneShot(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int timerCount = GetInputInt(inputs, "timerCount");
        int dueTick = GetInputInt(inputs, "dueTick");
        int ticksRun = GetInputInt(inputs, "ticksRun");
        return new SchedulerWorkload(
            "one-shot timers scheduled at a fixed due tick and drained over fixed ticks",
            timerCount,
            expectedExecutedPerCycle: timerCount,
            expectedCancelledPerCycle: 0,
            expectedPendingPerCycle: 0,
            checks: new Dictionary<string, object?>
            {
                ["timerCount"] = timerCount,
                ["dueTick"] = dueTick,
                ["ticksRun"] = ticksRun
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < timerCount; index++)
                        scheduler.ScheduleAt(generation, dueTick, Noop, label: "one-shot");
                    long executed = 0;
                    for (int tick = 0; tick < ticksRun; tick++)
                    {
                        clock.Advance(1);
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, 0, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static SchedulerWorkload BuildPeriodic(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int timerCount = GetInputInt(inputs, "timerCount");
        int periodTicks = GetInputInt(inputs, "periodTicks");
        int ticksRun = GetInputInt(inputs, "ticksRun");
        if (periodTicks <= 0)
            throw new InvalidOperationException($"{context.CaseId}: periodTicks must be positive.");
        long executionsPerTimer = ticksRun / periodTicks;
        return new SchedulerWorkload(
            "periodic timers with a fixed initial delay and period, drained over fixed ticks",
            timerCount,
            expectedExecutedPerCycle: timerCount * executionsPerTimer,
            expectedCancelledPerCycle: 0,
            expectedPendingPerCycle: timerCount,
            checks: new Dictionary<string, object?>
            {
                ["timerCount"] = timerCount,
                ["periodTicks"] = periodTicks,
                ["ticksRun"] = ticksRun,
                ["expectedExecutionsPerTimer"] = executionsPerTimer
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < timerCount; index++)
                    {
                        scheduler.ScheduleRepeating(
                            generation,
                            periodTicks,
                            Noop,
                            initialDelayTicks: periodTicks,
                            label: "periodic");
                    }

                    long executed = 0;
                    for (int tick = 0; tick < ticksRun; tick++)
                    {
                        clock.Advance(1);
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, 0, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static SchedulerWorkload BuildBacklog(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int queueDepth = GetInputInt(inputs, "queueDepth");
        int maxEntriesPerTick = GetInputInt(inputs, "maxEntriesPerTick");
        int ticksRun = GetInputInt(inputs, "ticksRun");
        if (maxEntriesPerTick <= 0)
            throw new InvalidOperationException($"{context.CaseId}: maxEntriesPerTick must be positive.");
        return new SchedulerWorkload(
            "queue filled beyond the per-tick budget and drained with carried-over work",
            queueDepth,
            expectedExecutedPerCycle: queueDepth,
            expectedCancelledPerCycle: 0,
            expectedPendingPerCycle: 0,
            checks: new Dictionary<string, object?>
            {
                ["queueDepth"] = queueDepth,
                ["maxEntriesPerTick"] = maxEntriesPerTick,
                ["ticksRun"] = ticksRun
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock, maxEntriesPerTick: maxEntriesPerTick);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < queueDepth; index++)
                        scheduler.ScheduleAt(generation, 1, Noop, label: "backlog");

                    long executed = 0;
                    for (int tick = 0; tick < ticksRun; tick++)
                    {
                        clock.Advance(1);
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, 0, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static SchedulerWorkload BuildCancellation(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int timerCount = GetInputInt(inputs, "timerCount");
        int cancelCount = GetInputInt(inputs, "cancelCount");
        int dueTick = GetInputInt(inputs, "dueTick");
        if (cancelCount != timerCount)
            throw new InvalidOperationException(
                $"{context.CaseId}: cancelCount {cancelCount} must equal timerCount {timerCount} for this fixed case.");
        return new SchedulerWorkload(
            "timers scheduled then cancelled before their due tick",
            timerCount,
            expectedExecutedPerCycle: 0,
            expectedCancelledPerCycle: timerCount,
            expectedPendingPerCycle: 0,
            checks: new Dictionary<string, object?>
            {
                ["timerCount"] = timerCount,
                ["cancelCount"] = cancelCount,
                ["dueTick"] = dueTick,
                ["cancellationApi"] = "DeferredScheduler.CancelAll"
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < timerCount; index++)
                        scheduler.ScheduleAt(generation, dueTick, Noop, label: "cancelled");
                    int cancelled = scheduler.CancelAll();

                    long executed = 0;
                    for (int tick = 0; tick < dueTick; tick++)
                    {
                        clock.Advance(1);
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, cancelled, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static SchedulerWorkload BuildUnload(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int timerCount = GetInputInt(inputs, "timerCount");
        int unloadAtTick = GetInputInt(inputs, "unloadAtTick");
        int ticksRun = GetInputInt(inputs, "ticksRun");
        return new SchedulerWorkload(
            "generation timers revoked by PluginGeneration.Unload before the due tick",
            timerCount,
            expectedExecutedPerCycle: 0,
            expectedCancelledPerCycle: 0,
            expectedPendingPerCycle: 0,
            checks: new Dictionary<string, object?>
            {
                ["timerCount"] = timerCount,
                ["unloadAtTick"] = unloadAtTick,
                ["ticksRun"] = ticksRun,
                ["unloadApi"] = "PluginGeneration.Unload"
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < timerCount; index++)
                        scheduler.ScheduleAt(generation, unloadAtTick, Noop, label: "generation-unload");

                    long executed = 0;
                    for (int tick = 0; tick < ticksRun; tick++)
                    {
                        clock.Advance(1);
                        if (tick + 1 == unloadAtTick)
                            generation.Unload();
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, 0, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static SchedulerWorkload BuildLoad(
        BenchmarkContext context,
        JsonElement inputs,
        Func<GenerationId> newId)
    {
        int timerCount = GetInputInt(inputs, "timerCount");
        int dueTick = GetInputInt(inputs, "dueTick");
        int ticksRun = GetInputInt(inputs, "ticksRun");
        int generationCount = GetInputInt(inputs, "generationCount");
        if (generationCount != 1)
            throw new InvalidOperationException(
                $"{context.CaseId}: generationCount {generationCount} is not supported by this fixed case.");
        return new SchedulerWorkload(
            "one enabled generation schedules timers that run on a fixed clock",
            timerCount,
            expectedExecutedPerCycle: timerCount,
            expectedCancelledPerCycle: 0,
            expectedPendingPerCycle: 0,
            checks: new Dictionary<string, object?>
            {
                ["timerCount"] = timerCount,
                ["dueTick"] = dueTick,
                ["ticksRun"] = ticksRun,
                ["generationCount"] = generationCount,
                ["loadApi"] = "PluginGeneration.Enable"
            },
            runCycle: () =>
            {
                var clock = new GameClock(0);
                var scheduler = new DeferredScheduler(clock);
                PluginGeneration generation = new(newId(), clock);
                generation.Enable();
                try
                {
                    for (int index = 0; index < timerCount; index++)
                        scheduler.ScheduleAt(generation, dueTick, Noop, label: "generation-load");

                    long executed = 0;
                    for (int tick = 0; tick < ticksRun; tick++)
                    {
                        clock.Advance(1);
                        executed += RunDue(scheduler);
                    }

                    return new CycleResult(executed, 0, scheduler.PendingCount);
                }
                finally
                {
                    scheduler.Dispose();
                    generation.Unload();
                }
            });
    }

    private static long RunDue(DeferredScheduler scheduler)
    {
        DeferredRunResult result = scheduler.RunDue();
        if (result.Faults.Count != 0)
            throw new InvalidOperationException(
                $"DeferredScheduler.RunDue reported {result.Faults.Count} fault(s): " +
                $"{result.Faults[0].Exception.GetType().Name}: {result.Faults[0].Exception.Message}");
        return result.Executed;
    }

    private static int GetInputInt(JsonElement inputs, string name)
    {
        JsonElement value = GetRequiredProperty(inputs, name);
        return value.GetInt32();
    }

    private static string GetString(JsonElement element, string name)
    {
        JsonElement value = GetRequiredProperty(element, name);
        return value.GetString() ?? throw new InvalidOperationException($"Property '{name}' must be a string.");
    }

    private static JsonElement GetRequiredProperty(JsonElement element, string name)
    {
        if (element.ValueKind != JsonValueKind.Object || !element.TryGetProperty(name, out JsonElement value))
            throw new InvalidOperationException($"Missing required JSON property '{name}'.");
        return value;
    }

    private readonly record struct CycleResult(long Executed, long Cancelled, long PendingAfter);

    private sealed class SchedulerWorkload(
        string operationUnit,
        int unitsPerCycle,
        long expectedExecutedPerCycle,
        long expectedCancelledPerCycle,
        long expectedPendingPerCycle,
        Dictionary<string, object?> checks,
        Func<CycleResult> runCycle)
    {
        public string OperationUnit { get; } = operationUnit;
        public int UnitsPerCycle { get; } = unitsPerCycle;
        public long ExpectedExecutedPerCycle { get; } = expectedExecutedPerCycle;
        public long ExpectedCancelledPerCycle { get; } = expectedCancelledPerCycle;
        public long ExpectedPendingAfterPerCycle { get; } = expectedPendingPerCycle;
        public Dictionary<string, object?> Checks { get; } = checks;
        public Func<CycleResult> RunCycle { get; } = runCycle;
    }
}
