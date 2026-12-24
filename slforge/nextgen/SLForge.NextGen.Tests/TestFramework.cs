using System.Reflection;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Marks a public, parameterless instance method as a test case. The harness
/// discovers these by reflection so no external test framework is required.
/// </summary>
[AttributeUsage(AttributeTargets.Method, AllowMultiple = false, Inherited = false)]
public sealed class TestAttribute : Attribute
{
    public TestAttribute()
    {
    }

    public TestAttribute(string name)
    {
        Name = name;
    }

    /// <summary>Optional human-readable label shown instead of the method name.</summary>
    public string? Name { get; }
}

/// <summary>
/// Minimal assertion helpers. Every helper throws <see cref="AssertionException"/>
/// on failure; there are no "soft" assertions and no way to silently pass.
/// </summary>
public static class Assert
{
    public static void True(bool condition, string because)
    {
        if (!condition)
        {
            throw new AssertionException($"Expected true: {because}");
        }
    }

    public static void False(bool condition, string because)
    {
        if (condition)
        {
            throw new AssertionException($"Expected false: {because}");
        }
    }

    public static void Equal<T>(T expected, T actual, string because)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
        {
            throw new AssertionException(
                $"Expected <{Format(expected)}> but was <{Format(actual)}>: {because}");
        }
    }

    public static void NotEqual<T>(T unexpected, T actual, string because)
    {
        if (EqualityComparer<T>.Default.Equals(unexpected, actual))
        {
            throw new AssertionException(
                $"Did not expect <{Format(actual)}>: {because}");
        }
    }

    public static void Null(object? value, string because)
    {
        if (value is not null)
        {
            throw new AssertionException($"Expected null but was <{Format(value)}>: {because}");
        }
    }

    public static void NotNull(object? value, string because)
    {
        if (value is null)
        {
            throw new AssertionException($"Expected non-null: {because}");
        }
    }

    public static void Same(object expected, object actual, string because)
    {
        if (!ReferenceEquals(expected, actual))
        {
            throw new AssertionException(
                $"Expected the same instance but got different instances: {because}");
        }
    }

    public static void NotSame(object expected, object actual, string because)
    {
        if (ReferenceEquals(expected, actual))
        {
            throw new AssertionException(
                $"Expected different instances but got the same instance: {because}");
        }
    }

    public static void SequenceEqual<T>(IEnumerable<T> expected, IEnumerable<T> actual, string because)
    {
        var expectedList = expected.ToList();
        var actualList = actual.ToList();
        if (expectedList.Count != actualList.Count ||
            !expectedList.SequenceEqual(actualList))
        {
            throw new AssertionException(
                $"Expected sequence [{string.Join(", ", expectedList.Select(item => Format(item)))}] " +
                $"but was [{string.Join(", ", actualList.Select(item => Format(item)))}]: {because}");
        }
    }

    public static void Contains(string expectedSubstring, string? actual, string because)
    {
        if (actual is null || !actual.Contains(expectedSubstring, StringComparison.Ordinal))
        {
            throw new AssertionException(
                $"Expected text containing <{expectedSubstring}> but was <{actual ?? "<null>"}>: {because}");
        }
    }

    public static void Empty<T>(IEnumerable<T> collection, string because)
    {
        var list = collection.ToList();
        if (list.Count != 0)
        {
            throw new AssertionException(
                $"Expected an empty collection but found {list.Count} item(s): {because}");
        }
    }

    public static void NotEmpty<T>(IEnumerable<T> collection, string because)
    {
        if (!collection.Any())
        {
            throw new AssertionException($"Expected a non-empty collection: {because}");
        }
    }

    /// <summary>Asserts that <paramref name="action"/> throws exactly <typeparamref name="TException"/> or a subtype.</summary>
    public static TException Throws<TException>(Action action, string because)
        where TException : Exception
    {
        try
        {
            action();
        }
        catch (TException exception)
        {
            return exception;
        }
        catch (Exception exception)
        {
            throw new AssertionException(
                $"Expected {typeof(TException).Name} but {exception.GetType().Name} was thrown " +
                $"({exception.Message}): {because}", exception);
        }

        throw new AssertionException(
            $"Expected {typeof(TException).Name} but no exception was thrown: {because}");
    }

    public static void DoesNotThrow(Action action, string because)
    {
        try
        {
            action();
        }
        catch (Exception exception)
        {
            throw new AssertionException(
                $"Expected no exception but {exception.GetType().Name} was thrown " +
                $"({exception.Message}): {because}", exception);
        }
    }

    private static string Format(object? value) => value switch
    {
        null => "<null>",
        string text => text,
        _ => Convert.ToString(value, System.Globalization.CultureInfo.InvariantCulture) ?? "<null>",
    };
}

/// <summary>Thrown when an assertion fails; distinguishes test failures from unexpected errors.</summary>
public sealed class AssertionException : Exception
{
    public AssertionException(string message)
        : base(message)
    {
    }

    public AssertionException(string message, Exception inner)
        : base(message, inner)
    {
    }
}

public sealed record TestResult(string DisplayName, bool Passed, string? FailureMessage, Exception? Error, TimeSpan Duration);

public sealed class TestRunSummary
{
    public List<TestResult> Results { get; } = new();

    /// <summary>Number of tests the reflection discovery produced for this run.</summary>
    public int Discovered { get; internal set; }

    /// <summary>Number of discovered tests the runner actually invoked (including failures).</summary>
    public int Executed { get; internal set; }

    public int Passed => Results.Count(r => r.Passed);

    public int Failed => Results.Count(r => !r.Passed);

    /// <summary>
    /// Discovered tests that were not executed. The harness has no permitted skip
    /// path, so this must be zero; a non-zero value fails the run.
    /// </summary>
    public int Skipped => Math.Max(0, Discovered - Executed);

    public int Total => Results.Count;

    /// <summary>True only when every discovered test was executed and recorded.</summary>
    public bool AccountingConsistent =>
        Discovered > 0 &&
        Executed == Discovered &&
        Skipped == 0 &&
        Results.Count == Executed;

    public bool Success => AccountingConsistent && Failed == 0;
}

/// <summary>
/// Reflection-based runner. Tests run in stable (ordinal type name, then method name)
/// order so the console output is deterministic across machines.
/// </summary>
public static class TestRunner
{
    public static IReadOnlyList<(string TypeName, string MethodName, string DisplayName)> Discover(
        Assembly assembly,
        string? filter = null)
    {
        var discovered = new List<(string, string, string)>();

        foreach (var type in assembly.GetTypes().OrderBy(t => t.FullName, StringComparer.Ordinal))
        {
            if (type.IsAbstract || type.IsInterface)
            {
                continue;
            }

            foreach (var method in type.GetMethods(BindingFlags.Public | BindingFlags.Instance)
                         .Where(m => m.GetCustomAttribute<TestAttribute>() is not null)
                         .OrderBy(m => m.Name, StringComparer.Ordinal))
            {
                if (method.GetParameters().Length != 0)
                {
                    throw new InvalidOperationException(
                        $"{type.FullName}.{method.Name} is marked [Test] but takes parameters.");
                }

                if (method.ReturnType != typeof(void))
                {
                    throw new InvalidOperationException(
                        $"{type.FullName}.{method.Name} is marked [Test] but does not return void.");
                }

                var displayName = method.GetCustomAttribute<TestAttribute>()!.Name
                    ?? $"{type.Name}.{method.Name}";

                if (filter is not null &&
                    !displayName.Contains(filter, StringComparison.OrdinalIgnoreCase) &&
                    !type.FullName!.Contains(filter, StringComparison.OrdinalIgnoreCase))
                {
                    continue;
                }

                discovered.Add((type.FullName!, method.Name, displayName));
            }
        }

        return discovered;
    }

    public static TestRunSummary RunAll(Assembly assembly, TextWriter output, string? filter = null)
    {
        var summary = new TestRunSummary();
        var discovered = Discover(assembly, filter);
        summary.Discovered = discovered.Count;

        foreach (var test in discovered)
        {
            summary.Executed++;
            var started = DateTime.UtcNow;
            Exception? failure = null;

            try
            {
                var type = assembly.GetType(test.TypeName, throwOnError: true)!;
                var method = type.GetMethod(test.MethodName, BindingFlags.Public | BindingFlags.Instance)
                    ?? throw new MissingMethodException(test.TypeName, test.MethodName);
                var instance = Activator.CreateInstance(type)
                    ?? throw new InvalidOperationException($"Could not construct {test.TypeName}.");

                try
                {
                    method.Invoke(instance, null);
                }
                finally
                {
                    if (instance is IDisposable disposable)
                    {
                        disposable.Dispose();
                    }
                }
            }
            catch (TargetInvocationException exception) when (exception.InnerException is not null)
            {
                failure = exception.InnerException;
            }
            catch (Exception exception)
            {
                failure = exception;
            }

            var duration = DateTime.UtcNow - started;
            var passed = failure is null;
            summary.Results.Add(new TestResult(
                test.DisplayName,
                passed,
                passed ? null : failure!.Message,
                failure,
                duration));

            // One line per test, flushed immediately so a hang is visible.
            output.WriteLine(passed
                ? $"PASS  {test.DisplayName}"
                : $"FAIL  {test.DisplayName} :: {failure!.GetType().Name}: {failure.Message}");
            if (failure is not null && failure is not AssertionException)
            {
                output.WriteLine("      " + failure.StackTrace?.Replace("\n", "\n      "));
            }
        }

        output.WriteLine();
        output.WriteLine("======================================================================");
        output.WriteLine($"TOTAL: {summary.Total}   PASSED: {summary.Passed}   FAILED: {summary.Failed}   " +
                         $"(status: {(summary.Success ? "PASS" : "FAIL")})");
        output.WriteLine($"ACCOUNTING: discovered={summary.Discovered} executed={summary.Executed} " +
                         $"passed={summary.Passed} failed={summary.Failed} skipped={summary.Skipped} " +
                         $"(accounting: {(summary.AccountingConsistent ? "OK" : "MISMATCH")})");
        output.WriteLine("======================================================================");

        if (summary.Total == 0)
        {
            output.WriteLine("No tests were discovered. This is a failure, not an empty pass.");
        }

        if (!summary.AccountingConsistent)
        {
            output.WriteLine("Accounting mismatch: discovered != executed, a skip occurred, or results " +
                             "do not cover every discovered test. This is a failure.");
        }

        return summary;
    }
}
