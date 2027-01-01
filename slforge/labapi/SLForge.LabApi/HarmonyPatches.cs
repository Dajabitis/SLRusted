using System.Collections;
using System.Reflection;
using System.Runtime.Loader;
using LabApi.Features.Console;

namespace SLForge.LabApi;

/// <summary>
/// Harmony for the plugins. It changes the runtime itself and cannot be unloaded, so it is loaded once
/// for the whole server and outlives reloads of the bridge. The bridge reaches it only by reflection.
/// </summary>
internal static class HarmonyPatches
{
    public const string AssemblyName = "0Harmony";

    private const string OwnId = "slforge.labapi";

    /// <summary>The plugin that is being enabled.</summary>
    public static Assembly? Running { get; set; }

    private static Assembly? _harmony;
    private static readonly HashSet<MethodBase> Reported = [];

    /// <summary>The method that the effects of a player go through when the role changes.</summary>
    private static readonly MethodInfo EffectsOnRoleChanged =
        typeof(PlayerEffectsController).GetMethod("OnRoleChanged", BindingFlags.Instance | BindingFlags.NonPublic)!;

    /// <summary>The methods of the stand-ins that something patches, as <c>Type.Method</c>.</summary>
    private static readonly HashSet<string> PatchedNames = [];

    public static bool IsPatched(string method) => PatchedNames.Contains(method);

    /// <summary>A plugin decides what a role change does to effects.</summary>
    public static bool ChangesRoleEffects { get; private set; }

    public static Assembly Load()
    {
        if (_harmony is not null)
            return _harmony;
        _harmony = AssemblyLoadContext.Default.Assemblies.FirstOrDefault(loaded => loaded.GetName().Name == AssemblyName);
        if (_harmony is null)
        {
            using Stream file = typeof(HarmonyPatches).Assembly.GetManifestResourceStream($"{AssemblyName}.dll")!;
            _harmony = AssemblyLoadContext.Default.LoadFromStream(file);
        }
        object harmony = Activator.CreateInstance(Harmony, OwnId)!;
        Type patch = _harmony.GetType("HarmonyLib.HarmonyMethod", throwOnError: true)!;
        object prefix = Activator.CreateInstance(patch, ((Delegate)PatchRunningPlugin).Method)!;
        Harmony.GetMethod("Patch")!.Invoke(harmony, [Harmony.GetMethod("PatchAll", Type.EmptyTypes), prefix, null, null, null]);
        return _harmony;
    }

    /// <summary>
    /// <c>PatchAll()</c> takes the assembly of its caller from the stack, where the runtime may have left
    /// the plugin out. While a plugin is being enabled it is known.
    /// </summary>
    private static bool PatchRunningPlugin(object __instance)
    {
        if (Running is null)
            return true;
        Harmony.GetMethod("PatchAll", [typeof(Assembly)])!.Invoke(__instance, [Running]);
        return false;
    }

    private static Type Harmony => _harmony!.GetType("HarmonyLib.Harmony", throwOnError: true)!;

    private static IEnumerable<MethodBase> Patched() =>
        ((IEnumerable<MethodBase>)Harmony.GetMethod("GetAllPatchedMethods", Type.EmptyTypes)!.Invoke(null, null)!).ToArray();

    /// <summary>The ids that patch a method, with the assemblies their patches are in.</summary>
    private static IEnumerable<(string Owner, Assembly From)> PatchesOf(MethodBase method)
    {
        object? info = Harmony.GetMethod("GetPatchInfo", [typeof(MethodBase)])!.Invoke(null, [method]);
        if (info is null)
            yield break;
        foreach (string kind in new[] { "Prefixes", "Postfixes", "Transpilers", "Finalizers" })
            foreach (object patch in (System.Collections.IEnumerable)info.GetType().GetField(kind)!.GetValue(info)!)
                yield return ((string)patch.GetType().GetField("owner")!.GetValue(patch)!,
                    ((MethodInfo)patch.GetType().GetProperty("PatchMethod")!.GetValue(patch)!).Module.Assembly);
    }

    /// <summary>Looks at what is patched now, and names patches that will never run.</summary>
    public static void Refresh()
    {
        if (_harmony is null)
            return;
        ChangesRoleEffects = false;
        PatchedNames.Clear();
        foreach (MethodBase method in Patched())
        {
            (string, Assembly From)[] patches = [.. PatchesOf(method)];
            if (patches.Length == 0)
                continue;
            ChangesRoleEffects |= method == EffectsOnRoleChanged;
            bool isStandIn = PluginAssemblies.IsStandIn(method.Module.Assembly);
            if (isStandIn)
                PatchedNames.Add($"{method.DeclaringType?.Name}.{method.Name}");
            if (isStandIn && !method.IsDefined(typeof(ServerCallsAttribute)) && Reported.Add(method))
                Logger.Write("LabAPI", "WARN", $"{patches[0].From.GetName().Name} patches {method.DeclaringType?.Name}.{method.Name}, "
                    + "which the server itself never calls. The patch only sees calls from plugins");
        }
        PatchedMethods.Refresh();
    }

    /// <summary>Takes back what the plugins of a load context have patched and left behind, and the bridge's own.</summary>
    public static void Remove(AssemblyLoadContext plugins)
    {
        ChangesRoleEffects = false;
        PatchedNames.Clear();
        Reported.Clear();
        if (_harmony is null)
            return;
        string[] owners = [.. Patched().SelectMany(PatchesOf)
            .Where(patch => AssemblyLoadContext.GetLoadContext(patch.From) == plugins).Select(patch => patch.Owner).Append(OwnId).Distinct()];
        // By owner, as UnpatchAll() looks for the method of a patch, and that may be the one of an older bridge.
        Type kind = _harmony.GetType("HarmonyLib.HarmonyPatchType", throwOnError: true)!;
        MethodInfo unpatch = Harmony.GetMethod("Unpatch", [typeof(MethodBase), kind, typeof(string)])!;
        object harmony = Activator.CreateInstance(Harmony, OwnId)!;
        foreach (MethodBase method in Patched())
            foreach (string owner in PatchesOf(method).Select(patch => patch.Owner).Intersect(owners).ToArray())
                unpatch.Invoke(harmony, [method, Enum.Parse(kind, "All"), owner]);
        ForgetUnpatched();
        _harmony = null;
        PatchedMethods.Refresh();
    }

    /// <summary>
    /// Harmony keeps the methods it has patched, and what it made of them, after the patches are gone. It
    /// outlives the plugins and the bridge, so that would hold both in memory after every reload.
    /// </summary>
    private static void ForgetUnpatched()
    {
        IDictionary state = Kept("HarmonySharedState", "state");
        IDictionary originals = Kept("HarmonySharedState", "originals");
        IDictionary detours = Kept("PatchTools", "detours");
        HashSet<MethodBase> patched = [.. Patched().Where(method => PatchesOf(method).Any())];
        foreach (MethodBase method in detours.Keys.Cast<MethodBase>().Where(method => !patched.Contains(method)).ToArray())
        {
            ((IDisposable)detours[method]!).Dispose();
            detours.Remove(method);
        }
        foreach (MethodBase method in state.Keys.Cast<MethodBase>().Where(method => !patched.Contains(method)).ToArray())
            state.Remove(method);
        // The key is what runs in place of the method.
        foreach (object running in originals.Keys.Cast<object>().Where(running => !patched.Contains((MethodBase)originals[running]!)).ToArray())
            originals.Remove(running);
    }

    private static IDictionary Kept(string type, string field) =>
        (IDictionary)_harmony!.GetType($"HarmonyLib.{type}", throwOnError: true)!.GetField(field, BindingFlags.Static | BindingFlags.NonPublic)!.GetValue(null)!;
}
