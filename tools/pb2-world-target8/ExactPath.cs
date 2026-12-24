using System;

namespace SLRusted.Pb2Observations;

/// <summary>Resolve only one declared path below a known root. Siblings are compared by name only.</summary>
public static class ExactPath
{
    public static bool MatchesRoot(string visible, string authored) =>
        String.Equals(visible, authored, StringComparison.Ordinal) ||
        String.Equals(visible, authored + "(Clone)", StringComparison.Ordinal);

    public static string Resolve<T>(T root, string path, Func<T, int> count, Func<T, int, T> at,
        Func<T, string> name, out T target) where T : class
    {
        target = null;
        T current = root;
        foreach (string part in path.Split('/'))
        {
            if (part.Length == 0 || part == "." || part == "..")
                throw new ArgumentException("Expected literal path segments.");
            int total = count(current);
            if (total < 0 || total > 8192) return "sibling_limit";
            T match = null;
            for (int i = 0; i < total; i++)
            {
                T child = at(current, i);
                if (!String.Equals(name(child), part, StringComparison.Ordinal)) continue;
                if (match != null) return "ambiguous_segment";
                match = child;
            }
            if (match == null) return "missing_segment";
            current = match;
        }
        target = current;
        return "present";
    }
}
