using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Loader.Features.Plugins;
using PlayerRoles.FirstPersonControl.Thirdperson;
using PlayerRoles.PlayableScps.Scp953;
using PlayerRoles.PlayableScps.Scp953.Animations;
using PlayerRoles.Ragdolls;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLOracle;

public sealed class Pb2CapturePlugin : Plugin
{
    public override string Name => "SLOracle PB2 SCP953 Capture";
    public override string Description => "Opt-in, local, passive animation reference capture.";
    public override string Author => "SLRusted";
    public override Version Version => new(0, 1, 0);
    public override Version RequiredApiVersion => new(LabApi.Features.LabApiProperties.CurrentVersion.Major, 0, 0);

    private Pb2GrappleCapture? _capture;
    private bool _started;
    private string _output = "";
    private int _attackerSlot;
    private int _victimSlot;

    public override void Enable()
    {
        if (Environment.GetEnvironmentVariable("SLORACLE_PB2_CAPTURE") != "1")
            return;

        if (GameCore.Version.VersionString != "15.0.0-public-beta-2-78f82a89"
            || !int.TryParse(Environment.GetEnvironmentVariable("SLORACLE_PB2_ATTACKER_SLOT"), out _attackerSlot)
            || !int.TryParse(Environment.GetEnvironmentVariable("SLORACLE_PB2_VICTIM_SLOT"), out _victimSlot)
            || _attackerSlot <= 0 || _victimSlot <= 0 || _attackerSlot == _victimSlot)
        {
            Logger.Error("PB2 capture requires the exact reference version and two distinct local fixture slots.");
            return;
        }

        _output = Environment.GetEnvironmentVariable("SLORACLE_OUT") ?? "";
        if (!Path.IsPathRooted(_output) || !Directory.Exists(_output))
        {
            Logger.Error("PB2 capture requires an existing absolute private output directory.");
            return;
        }
        ServerEvents.MapGenerated += OnMapGenerated;
    }

    public override void Disable()
    {
        ServerEvents.MapGenerated -= OnMapGenerated;
        if (_capture != null)
        {
            _capture.Stop("plugin_disabled");
            UnityEngine.Object.Destroy(_capture.gameObject);
            _capture = null;
        }
    }

    private void OnMapGenerated(MapGeneratedEventArgs _)
    {
        if (_started)
        {
            if (_capture != null)
                _capture.Stop("map_changed");
            return;
        }
        _started = true;
        var owner = new GameObject("SLOracle PB2 observation");
        try
        {
            _capture = owner.AddComponent<Pb2GrappleCapture>();
            _capture.Begin(Path.Combine(_output, "scp953-pb2-observations.tsv"), _attackerSlot, _victimSlot);
        }
        catch (Exception)
        {
            UnityEngine.Object.Destroy(owner);
            Logger.Error("PB2 capture could not open its new observation file.");
        }
    }
}

// A LateUpdate observation is not a guarantee of ordering relative to native scripts.
[DefaultExecutionOrder(32000)]
public sealed class Pb2GrappleCapture : MonoBehaviour
{
    private const float MaximumSeconds = 180f;
    private const int MaximumRows = 120000;
    private static readonly HumanBodyBones[] Bones =
    {
        HumanBodyBones.Hips, HumanBodyBones.Spine, HumanBodyBones.Chest, HumanBodyBones.Head,
        HumanBodyBones.LeftUpperArm, HumanBodyBones.LeftLowerArm, HumanBodyBones.LeftHand,
        HumanBodyBones.RightUpperArm, HumanBodyBones.RightLowerArm, HumanBodyBones.RightHand,
        HumanBodyBones.LeftUpperLeg, HumanBodyBones.LeftLowerLeg, HumanBodyBones.LeftFoot,
        HumanBodyBones.RightUpperLeg, HumanBodyBones.RightLowerLeg, HumanBodyBones.RightFoot,
    };

    private StreamWriter? _stream;
    private int _attackerSlot;
    private int _victimSlot;
    private float _startedAt;
    private int _rows;
    private ReferenceHub? _attacker;
    private ReferenceHub? _victim;
    private Scp953GrapplePhysicsSimulator? _simulator;
    private BasicRagdoll? _corpse;
    private ushort _corpseSerial;
    private readonly List<AnimatorClipInfo> _clips = new();
    private bool _corpseRemoved;
    private bool _corpseMatched;
    private bool _sawDestroyed;
    private bool _subscribed;

    internal void Begin(string path, int attackerSlot, int victimSlot)
    {
        _attackerSlot = attackerSlot;
        _victimSlot = victimSlot;
        _startedAt = Time.realtimeSinceStartup;
        _stream = new StreamWriter(new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.Read), new UTF8Encoding(false));
        _stream.WriteLine("pb2-scp953-observation-v1\tlate_update_and_ragdoll_events\tlocal_fixture_only");
        RagdollManager.ServerOnRagdollCreated += OnCorpseCreated;
        RagdollManager.OnRagdollRemoved += OnCorpseRemoved;
        _subscribed = true;
        Row("begin");
    }

    private void LateUpdate()
    {
        if (_stream == null)
            return;
        try
        {
            if (Time.realtimeSinceStartup - _startedAt >= MaximumSeconds || _rows >= MaximumRows)
            {
                Stop("limit_reached");
                return;
            }
            Observe();
        }
        catch (Exception)
        {
            Stop("observer_error");
        }
    }

    private void Observe()
    {
        if (!ReferenceHub.TryGetHub(_attackerSlot, out var attacker)
            || !ReferenceHub.TryGetHub(_victimSlot, out var victim))
        {
            if (!ReferenceEquals(_attacker, null) || !ReferenceEquals(_victim, null))
                Stop("fixture_actor_left");
            return;
        }
        if (ReferenceEquals(_attacker, null) && ReferenceEquals(_victim, null))
        {
            _attacker = attacker;
            _victim = victim;
            Row("fixture_bound");
        }
        else if (!ReferenceEquals(_attacker, attacker) || !ReferenceEquals(_victim, victim))
        {
            Stop("fixture_actor_changed");
            return;
        }

        if (ReferenceEquals(_simulator, null))
        {
            if (!Scp953GrapplePhysicsSimulator.TryGetDraggedInstance(attacker, out var candidate))
                return;
            if (!ReferenceHub.TryGetHubNetID(candidate.VictimAliveNetId, out var target)
                || !ReferenceEquals(target, victim))
            {
                Stop("unexpected_grapple_target");
                return;
            }
            int matches = 0;
            foreach (var active in Scp953GrapplePhysicsSimulator.ActivelyDraggedInstances)
            {
                if (active.AttackerNetId == candidate.AttackerNetId)
                    matches++;
            }
            if (matches != 1)
            {
                Stop("ambiguous_fixture_grapple");
                return;
            }
            _simulator = candidate;
            Row("grapple_bound");
        }
        if (_simulator == null)
        {
            Stop("simulator_removed");
            return;
        }

        var simulator = _simulator;
        if (!ReferenceEquals(_corpse, null) && !_corpseMatched)
        {
            if (_corpseSerial == simulator.VictimRagdollSerial)
            {
                _corpseMatched = true;
                Row("corpse_matched");
            }
            else if (simulator.VictimsFate != Scp953GrapplePhysicsSimulator.Fate.DraggedAlive)
            {
                Stop("corpse_serial_mismatch");
                return;
            }
        }
        Row(FormattableString.Invariant($"state\t{simulator.VictimsFate}\t{simulator.IsDragged}\t{simulator.PhysicsDestroyed}\t{_corpseMatched}\t{_corpseRemoved}"));
        Pose("shell", simulator.transform);
        if (!simulator.PhysicsDestroyed && simulator.Animator != null)
        {
            var animator = simulator.Animator;
            Pose("animator_root", animator.transform);
            var phase = animator.GetCurrentAnimatorStateInfo(0);
            Row(FormattableString.Invariant($"animator_state\t{phase.fullPathHash}\t{phase.normalizedTime:R}"));
            _clips.Clear();
            animator.GetCurrentAnimatorClipInfo(0, _clips);
            foreach (var clip in _clips)
            {
                if (clip.clip == null)
                    continue;
                string name = clip.clip.name.Replace('\t', ' ').Replace('\r', ' ').Replace('\n', ' ');
                if (name.Length > 96)
                {
                    Stop("clip_name_out_of_bounds");
                    return;
                }
                Row(FormattableString.Invariant($"clip\t{name}\t{clip.weight:R}"));
            }
            if (animator.isHuman)
            {
                foreach (var bone in Bones)
                {
                    var transform = animator.GetBoneTransform(bone);
                    if (transform != null)
                        Pose(bone.ToString(), transform);
                }
            }
            if (attacker.roleManager.CurrentRole is Scp953Role active
                && active.FpcModule.CharacterModelInstance is Scp953Model model
                && model.TryGetSubcontroller<PounceAnimation>(out var pounce)
                && pounce.RootAttachmentPoint != null)
                Pose("attacker_attachment", pounce.RootAttachmentPoint);
            if (simulator.VictimPovSource != null)
                Pose("victim_pov", simulator.VictimPovSource);
            if (simulator.HandIKPose != null)
                Pose("victim_hand", simulator.HandIKPose);
        }
        if (_corpseMatched && !_corpseRemoved && _corpse != null)
            Pose("matched_corpse", _corpse.transform);
        if (simulator.PhysicsDestroyed && !_sawDestroyed)
        {
            if (!_corpseMatched)
            {
                Stop("terminal_corpse_not_matched");
                return;
            }
            _sawDestroyed = true;
            Row("animator_destroyed_observed");
            _stream?.Flush();
        }
    }

    private void OnCorpseCreated(ReferenceHub owner, BasicRagdoll ragdoll)
    {
        if (_stream == null || !ReferenceEquals(owner, _victim))
            return;
        try
        {
            if (!ReferenceEquals(_corpse, null))
            {
                Stop("ambiguous_fixture_corpse");
                return;
            }
            _corpse = ragdoll;
            _corpseSerial = ragdoll.Info.Serial;
            Row("fixture_corpse_created");
        }
        catch (Exception)
        {
            Stop("corpse_observer_error");
        }
    }

    private void OnCorpseRemoved(BasicRagdoll ragdoll)
    {
        if (_stream == null || !ReferenceEquals(ragdoll, _corpse))
            return;
        try
        {
            _corpseRemoved = true;
            Row("fixture_corpse_removed");
            _stream?.Flush();
        }
        catch (Exception)
        {
            Stop("corpse_observer_error");
        }
    }

    private void Pose(string label, Transform transform)
    {
        Vector3 p = transform.position;
        Quaternion q = transform.rotation;
        Vector3 lp = transform.localPosition;
        Quaternion lq = transform.localRotation;
        Row(FormattableString.Invariant($"pose\t{label}\t{p.x:R}\t{p.y:R}\t{p.z:R}\t{q.x:R}\t{q.y:R}\t{q.z:R}\t{q.w:R}\t{lp.x:R}\t{lp.y:R}\t{lp.z:R}\t{lq.x:R}\t{lq.y:R}\t{lq.z:R}\t{lq.w:R}"));
    }

    private void Row(string content)
    {
        if (_stream == null || _rows >= MaximumRows || Time.realtimeSinceStartup - _startedAt >= MaximumSeconds)
            return;
        _stream.WriteLine(FormattableString.Invariant($"{Time.frameCount}\t{Time.realtimeSinceStartup - _startedAt:R}\t{Time.deltaTime:R}\t{content}"));
        _rows++;
    }

    internal void Stop(string reason)
    {
        if (_subscribed)
        {
            RagdollManager.ServerOnRagdollCreated -= OnCorpseCreated;
            RagdollManager.OnRagdollRemoved -= OnCorpseRemoved;
            _subscribed = false;
        }
        var stream = _stream;
        _stream = null;
        if (stream == null)
            return;
        try
        {
            stream.WriteLine(FormattableString.Invariant($"{Time.frameCount}\t{Time.realtimeSinceStartup - _startedAt:R}\t{Time.deltaTime:R}\tend_observation_only\t{reason}"));
        }
        catch (Exception)
        {
            Logger.Error("PB2 observation file could not be finalized.");
        }
        finally
        {
            try
            {
                stream.Dispose();
            }
            catch (Exception)
            {
                Logger.Error("PB2 observation file could not be closed.");
            }
        }
    }

    private void OnDestroy() => Stop("observer_destroyed");
}
