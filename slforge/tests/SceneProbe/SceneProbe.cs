using System.Numerics;
using SlForge.Examples.FireLight;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

// Public APIs only. The real Rust harness independently checks net IDs/counts
// around owner drain, reload, restart and unload (no sockets).
public sealed class SceneProbe : Plugin
{
    static readonly List<string> Trace = [];
    SceneTransform? retained;
    SceneTransform? retainedEmber;
    string LogPath => Path.Combine(DataDirectory!, "scene.log");

    static void Require(bool ok, string why)
    {
        if (!ok) throw new InvalidOperationException(why);
    }

    static void Reject(Action call, string code)
    {
        try { call(); }
        catch (ServiceCallException error) when (error.Code == code) { return; }
        throw new InvalidOperationException("Did not reject " + code);
    }

    public sealed class Supply : Component
    {
        Pickup pickup;
        protected override bool ReceivesUpdates => true;
        protected override void Awake() => Trace.Add("awake");
        protected override void OnEnable()
        {
            Trace.Add("enable");
            if (pickup.IsAssigned) return;
            var world = Transform.World;
            pickup = Pickups.Spawn(ItemTypeId.Medkit, world.Position, world.Rotation);
            Require(pickup.Exists, "Spawned item missing in the live pickup registry");
        }
        protected override void OnDisable() => Trace.Add("disable");
        protected override void OnUpdate(float deltaSeconds)
        {
            Require(deltaSeconds == 0.125f, "Wrong server delta");
            Trace.Add("update");
            Object.Destroy();
            Require(pickup.Exists, "Nested destroy ran inside callback");
            Trace.Add("returned");
        }
        protected override void OnDestroy()
        {
            if (pickup.IsAssigned) pickup.Destroy();
            Trace.Add("destroy");
        }
    }

    public sealed class Failed : Component
    {
        protected override void Awake()
        {
            Object.Destroy();
            throw new InvalidOperationException("fixture init failure");
        }
        protected override void OnEnable() => Trace.Add("unexpected");
        protected override void OnDestroy() => Trace.Add("failed-destroy");
    }

    public sealed class RemoveOnly : Component
    {
        protected override void OnDisable()
        {
            Trace.Add("terminal-disable");
            Object.Destroy();
        }

        protected override void OnDestroy()
        {
            Trace.Add("terminal-destroy");
            Object.Destroy();
        }
    }

    public sealed class StopOnDisable : Component
    {
        protected override void OnDisable() => Object.Destroy();
        protected override void OnDestroy() => Trace.Add("idle-destroy");
    }

    public sealed class Sentinel : Component
    {
        protected override void OnDestroy() => Trace.Add("retired");
    }

    public override void OnEnabled()
    {
        Patches.Damage.Prefix("scene-probe:damage", static args => DamagePrefix.Continue(args.Amount + 2.0f));
        Events.Server.RoundRestarted(args =>
        {
            Reject(() => _ = retained!.Position, "stale_epoch");
            Require(Trace.Count(s => s == "retired") == 1, "Previous round not retired exactly once");
            retained = SceneObject.Create("Fresh round").Transform;
            File.AppendAllText(LogPath, "restart\n");
        });
        OnServerReady(Run);
        Commands.Register("scene-probe-queue-timer", _ =>
        {
            // Deliberately keep the timer owned by this plugin generation.
            RunOnce(TimeSpan.Zero, () =>
                File.AppendAllText(Path.Combine(DataDirectory!, "timer.log"), "delivered\n"));
            return "Scene timer queued.";
        });
    }

    void CheckStickyEmber(Vector3 anchor)
    {
        Require(AdminToys.List.Count == 0, "Existing toy would make the ember fixture ambiguous");
        var ember = StationaryStickyEmber.Place(anchor);
        var toy = AdminToys.List.Single();
        Require(toy.Position == anchor && toy.Scale == new Vector3(0.2f), "Incorrect initial ember pose");
        SceneObject.Advance(5f, 1);
        var half = toy.Refresh();
        Require(half.Position == anchor && half.Scale == new Vector3(0.125f), "Incorrect ember midpoint");
        SceneObject.Advance(5f, 1);
        Require(!toy.Exists, "The owning scene did not retire the ember after ten seconds");
        Reject(() => _ = ember.ActiveSelf, "stale_scene_handle");
        File.AppendAllText(Path.Combine(DataDirectory!, "sticky-ember.log"), "expired\n");
    }

    void Run()
    {
        Directory.CreateDirectory(DataDirectory!);
        bool first = !File.Exists(LogPath);
        SceneObject.Advance(0.125f, 1); // No objects yet.
        var original = Map.Pickups.Single();
        CheckStickyEmber(original.Position + 2f * Vector3.UnitY);
        var root = SceneObject.Create("Entrance");
        var child = SceneObject.Create("MedicalStation");
        var anchor = original.Position;
        root.Transform.World = new(anchor, Quaternion.CreateFromAxisAngle(Vector3.UnitY, MathF.PI / 2), new(2, 1, 1));
        child.Transform.LocalPosition = Vector3.UnitX;
        child.SetParent(root, false);
        var world = child.Transform.Position;
        Require(Vector3.Distance(world, anchor - Vector3.UnitZ * 2) < 0.001f, "Bad TRS");
        Reject(() => root.SetParent(child, false), "parent_cycle");
        child.SetParent(null, true);
        Require(Vector3.Distance(child.Transform.Position, world) < 0.001f, "World drift");
        child.SetParent(root, true);
        Require(root.Children.Single().Equals(child) && child.Parent!.Equals(root), "Bad parent");
        Require(Vector3.Distance(child.Transform.LocalPosition, Vector3.UnitX) < 0.001f, "Bad local pose");

        Trace.Clear();
        var check = SceneObject.Create("Lifecycle");
        var terminal = check.AddComponent<RemoveOnly>();
        var sibling = check.AddComponent<StopOnDisable>();
        check.RemoveComponent(terminal);
        Require(Trace.SequenceEqual(["terminal-disable", "terminal-destroy"]), "Terminal callbacks diverged");
        Require(check.GetComponent<StopOnDisable>() == sibling, "Terminal disable retired a sibling");
        check.ActiveSelf = false;
        Require(Trace.SequenceEqual(["terminal-disable", "terminal-destroy", "idle-destroy"]), "Normal disable lost deferred destroy");
        Reject(() => _ = check.ActiveSelf, "stale_scene_handle");
        Trace.Clear();
        try { child.AddComponent<Failed>(); throw new Exception("Failed Awake accepted"); }
        catch (InvalidOperationException e) when (e.InnerException?.Message == "fixture init failure") { }
        Require(!child.HasComponent<Failed>(), "Failed init still registered");
        var supply = child.AddComponent<Supply>();
        Require(child.TryGetComponent<Supply>(out var same) && ReferenceEquals(supply, same), "Typed lookup");
        supply.Enabled = false;
        SceneObject.Advance(0.125f, 1);
        supply.Enabled = true;
        root.ActiveSelf = false;
        Require(child.ActiveSelf && !child.ActiveInHierarchy, "Inactive parent ignored");
        SceneObject.Advance(0.125f, 1);
        root.ActiveSelf = true;
        var stale = child.Transform;
        SceneObject.Advance(0.125f, 1);
        Require(Trace.SequenceEqual(["failed-destroy", "awake", "enable", "disable", "enable", "disable",
            "enable", "update", "returned", "disable", "destroy"]), string.Join(",", Trace));
        Require(Map.Pickups.Single().Equals(original), "Nested destruction harmed a foreign pickup");
        Reject(() => _ = stale.Position, "stale_scene_handle");
        Reject(() => _ = child.Transform, "stale_scene_handle");
        Reject(() => _ = supply.Enabled, "stale_scene_handle");
        Reject(() => child.AddComponent<Supply>(), "stale_scene_handle");

        root.AddComponent<Sentinel>();
        if (first) root.AddComponent<Supply>(); // Leave a live resource for reload.
        retained = root.Transform;
        if (first) retainedEmber = StationaryStickyEmber.Place(anchor + 2f * Vector3.UnitY).Transform;
        File.AppendAllText(LogPath, "verified\n");
    }

    public override void OnDisabled()
    {
        Reject(() => _ = retained!.Position, "stale_epoch");
        if (retainedEmber is SceneTransform oldEmber) Reject(() => _ = oldEmber.Position, "stale_epoch");
        Require(Trace.Count(s => s == "retired") == 1, "Unload cleanup missing or duplicated");
        Require(Trace.Count(s => s == "destroy") == Trace.Count(s => s == "awake"), "Pickup release missing");
        File.AppendAllText(LogPath, "retired\n");
    }
}

/// <summary>A different plugin epoch whose original logical object survives scene-probe reload.</summary>
public sealed class SceneObserver : Plugin
{
    public override void OnEnabled()
    {
        // This is a logical scene only: on startup no live Game API borrow is published.
        var retained = SceneObject.Create("Independent consumer");
        retained.Transform.Position = Vector3.One;
        Commands.Register("scene-observer-check", _ =>
            retained.Name == "Independent consumer" && retained.Transform.Position == Vector3.One
                ? "Observer scene intact."
                : "Observer scene changed.");
        Commands.Register("scene-observer-after-restart", context =>
        {
            try { return $"Unexpected old position: {retained.Transform.Position}"; }
            catch (ServiceCallException error) when (error.Code == "stale_epoch") { }

            var fresh = SceneObject.Create("Independent consumer after restart");
            var position = new Vector3(2, 3, 4);
            fresh.Transform.Position = position;
            return fresh.Transform.Position == position
                ? "Observer created a fresh scene."
                : "Observer's fresh scene changed.";
        });
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "observer.log"), "enabled\n");
    }

    public override void OnDisabled() { }
}
