#if SLORACLE_15
using System.Globalization;
using UnityEngine;

namespace SLOracle;

/// Data-only extension for the opted-in Gate B observer's existing frame sample.
/// It does not update the Animator, change the chamber, or select a callback phase.
internal static class GateBAnimatorObservation
{
    internal static void Write(
        OraclePlugin.JsonWriter json,
        Animator animator,
        AnimatorStateInfo current,
        bool inTransition)
    {
        const int Layer = 0;
        json.Key("animator_observation").BeginObject();
        json.Key("layer").Number((long)Layer);
        json.Key("update_mode").String(animator.updateMode.ToString());
        json.Key("enabled").Bool(animator.enabled);
        json.Key("sample_in_fixed_time_step").Bool(Time.inFixedTimeStep);
        Number(json, "observed_fixed_time_s_precise", Time.fixedTimeAsDouble);
        Number(json, "observed_fixed_delta_s", Time.fixedDeltaTime);
        Number(json, "animator_speed", animator.speed);

        json.Key("current");
        State(json, current);
        if (!inTransition)
        {
            json.Key("next").Raw("null");
            json.Key("transition_state").Raw("null");
        }
        else
        {
            var next = animator.GetNextAnimatorStateInfo(Layer);
            var transition = animator.GetAnimatorTransitionInfo(Layer);
            json.Key("next");
            State(json, next);
            json.Key("transition_state").BeginObject();
            json.Key("full_path_hash").Number((long)transition.fullPathHash);
            Number(json, "normalized_time", transition.normalizedTime);
            Number(json, "duration", transition.duration);
            json.Key("duration_unit").String(transition.durationUnit.ToString());
            json.Key("any_state").Bool(transition.anyState);
            json.EndObject();
        }
        json.EndObject();
    }

    private static void State(OraclePlugin.JsonWriter json, AnimatorStateInfo state)
    {
        json.BeginObject();
        json.Key("full_path_hash").Number((long)state.fullPathHash);
        Number(json, "normalized_time", state.normalizedTime);
        Number(json, "length_s", state.length);
        Number(json, "speed", state.speed);
        Number(json, "speed_multiplier", state.speedMultiplier);
        json.EndObject();
    }

    private static void Number(OraclePlugin.JsonWriter json, string key, double value)
    {
        // Keep unavailable measurements valid JSON without inventing a zero.
        json.Key(key).Raw(double.IsNaN(value) || double.IsInfinity(value)
            ? "null"
            : value.ToString("R", CultureInfo.InvariantCulture));
    }
}
#endif
