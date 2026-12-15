using System;
using SLForge.SDK.Plugin;

public sealed class PatchFixture : Plugin
{
    public override void OnDisabled()
    {
        try { Patches.Damage.Prefix("late:invalid", a => DamagePrefix.Continue(a.Amount)); }
        catch (InvalidOperationException) { return; }
        throw new InvalidOperationException("Registration remained enabled during teardown");
    }

    public override void OnEnabled()
    {
        if (Id == "patch-conflict")
        {
            // The first registration MUST roll back when the second conflicts.
            Patches.Damage.Prefix("conflict:first", _ => DamagePrefix.Skip(90), order: -100);
            Patches.Damage.Replace("conflict:second", _ => 91);
            return;
        }

        if (Id == "patch-calc")
        {
            Patches.Damage.Postfix("calc:post", (a, result) => a.Amount == 8 ? -1 : result + 1);
            Patches.Damage.Replace("calc:replacement", a => a.Amount == 11
                ? throw new InvalidOperationException("fixture replacement")
                : a.Amount * 2);
            Patches.Damage.Prefix("mixed:b", a => a.Amount switch
            {
                2 => DamagePrefix.Skip(8),
                3 => throw new InvalidOperationException("fixture prefix"),
                4 => DamagePrefix.Continue(float.NaN),
                5 => DamagePrefix.Skip(-1),
                6 => DamagePrefix.Continue(11),
                _ => DamagePrefix.Continue(a.Amount + 1),
            }, order: 10);
            return;
        }

        if (!Id.StartsWith("patch-cost-", StringComparison.Ordinal) ||
            !int.TryParse(Id.AsSpan("patch-cost-".Length), out var count) || count is not (0 or 1 or 10 or 100))
            throw new InvalidOperationException(Id);
        for (int i = 0; i < count; ++i)
            Patches.Damage.Prefix($"cost:{i}", static a => DamagePrefix.Continue(a.Amount + 1));
    }
}
