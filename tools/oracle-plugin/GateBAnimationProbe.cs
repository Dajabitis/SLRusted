#if SLORACLE_15
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Interactables.Interobjects;
using MEC;
using Mirror;
using UnityEngine;

namespace SLOracle;

/// Local Dedicated oracle: record both Gate B trips after the native Animator update.
internal static class GateBAnimationProbe
{
    internal static IEnumerator<float> Record(string output, int seed, Action? shutdown)
    {
        try
        {
            var chamber = ElevatorChamber.AllChambers.OfType<DiagonalCargoElevatorChamber>()
                .Single(c => c.AssignedGroup.ToString() == "GateB");
            var root = chamber.transform;
            var platform = root.Find("Trim_Elevator_GateB/Platform");
            if (platform == null) throw new InvalidOperationException("Gate B platform missing");
            var safety = platform.Find("Safety Rotation Axis");
            var barrier = safety == null ? null : safety.Find("Bridge_safety");
            var animator = chamber.GetComponentsInChildren<Animator>(true)
                .Single(a => a.runtimeAnimatorController != null && a.runtimeAnimatorController.name == "Cargo Elevator");
            if (safety == null || barrier == null) throw new InvalidOperationException("Gate B safety hierarchy missing");
            var collider = barrier.GetComponent<Collider>();
            if (collider == null) throw new InvalidOperationException("Gate B barrier collider missing");
            var json = new OraclePlugin.JsonWriter();
            json.BeginObject(); json.Key("format").String("sloracle-gate-b-animation-v1");
            json.Key("game_version").String(GameCore.Version.VersionString);
            json.Key("unity_version").String(Application.unityVersion);
            json.Key("seed").Number((long)seed);
            json.Key("fixed_delta_time").Float(Time.fixedDeltaTime);
            json.Key("net_id").Number((ulong)chamber.netId);
            json.Key("samples").BeginArray();
            for (int trip = 0; trip < 2; trip++)
            {
                if (!chamber.IsReadyForUserInput) throw new InvalidOperationException("Gate B not ready before trip");
                chamber.ServerSetDestination(chamber.NextLevel, false);
                bool traveled = false;
                double deadline = NetworkTime.time + 60.0;
                do
                {
                    yield return Timing.WaitForOneFrame;
                    if (!chamber.IsReadyForUserInput) traveled = true;
                    json.BeginObject();
                    json.Key("trip").Number((long)trip);
                    json.Key("network_time").Raw(NetworkTime.time.ToString("R", CultureInfo.InvariantCulture));
                    json.Key("frame").Number((long)Time.frameCount);
                    json.Key("fixed_time").Float(Time.fixedTime);
                    json.Key("delta_time").Float(Time.deltaTime);
                    json.Key("sequence").String(chamber.CurSequence.ToString());
                    json.Key("destination").Number((long)chamber.DestinationLevel);
                    json.Key("previous").Number((long)chamber.PreviousLevel);
                    json.Key("transition").Bool(animator.IsInTransition(0));
                    var state = animator.GetCurrentAnimatorStateInfo(0);
                    json.Key("state_hash").Number((long)state.fullPathHash);
                    json.Key("normalized_time").Float(state.normalizedTime);
                    json.Key("clips").BeginArray();
                    foreach (var clip in animator.GetCurrentAnimatorClipInfo(0))
                    { json.BeginObject(); json.Key("name").String(clip.clip.name); json.Key("weight").Float(clip.weight); json.EndObject(); }
                    foreach (var clip in animator.GetNextAnimatorClipInfo(0))
                    { json.BeginObject(); json.Key("name").String(clip.clip.name); json.Key("weight").Float(clip.weight); json.EndObject(); }
                    json.EndArray();
                    json.Key("root"); DoorAnimationProbe.Pose(json, root);
                    json.Key("platform"); DoorAnimationProbe.Pose(json, platform);
                    json.Key("safety"); DoorAnimationProbe.Pose(json, safety);
                    json.Key("barrier"); DoorAnimationProbe.Pose(json, barrier);
                    json.Key("collider_enabled").Bool(collider.enabled);
                    json.Key("collider_trigger").Bool(collider.isTrigger);
                    json.EndObject();
                } while ((!traveled || !chamber.IsReadyForUserInput) && NetworkTime.time < deadline);
                if (!traveled || !chamber.IsReadyForUserInput) throw new TimeoutException("Gate B trip did not finish");
            }
            json.EndArray().EndObject();
            File.WriteAllText(Path.Combine(output, "gate-b-animation-v1.json"), json.ToString());
        }
        finally { shutdown?.Invoke(); }
    }
}
#endif
