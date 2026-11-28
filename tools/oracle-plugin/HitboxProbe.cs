using System;
using System.IO;
using System.Linq;
using PlayerRoles;
using PlayerRoles.FirstPersonControl;
using PlayerRoles.FirstPersonControl.Thirdperson;
using PlayerRoles.FirstPersonControl.Thirdperson.Subcontrollers;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLOracle;

/// <summary>Reference transforms evaluated by Unity's Animator, including avatar retargeting.</summary>
internal static class HitboxProbe
{
    private const int SamplesPerSecond = 60;
    private const float SetupAdvance = 10f;
    private const float MovingWarmup = 1f;
    private const int CaptureSeconds = 2;
    // Include the typical flat-ground jump and a landing from the settled airborne pose.
    private static readonly int[] LandingAirborneFrames = { 26, 28, 30, 32, 34, CaptureSeconds * SamplesPerSecond };

    internal static void Record(string output)
    {
        var json = new OraclePlugin.JsonWriter();
        json.BeginObject().Key("sample_rate").Number(SamplesPerSecond)
            .Key("moving_warmup").Float(MovingWarmup).Key("models").BeginArray();
        int count = 0;
        var rig = new GameObject("SLOracle hitbox sampling root");
        rig.SetActive(false);
        try
        {
            foreach (var pair in PlayerRoleLoader.AllRoles.OrderBy(pair => pair.Key))
            {
                if (pair.Value is not IFpcRole role || role.FpcModule.CharacterModelTemplate == null)
                    continue;
                var prefab = role.FpcModule.CharacterModelTemplate;
                if (prefab.GetComponent<CharacterModel>() == null)
                    continue;
                // SCP-939's override reads its live Focus ability. A detached prefab has no role.
                if (pair.Key == RoleTypeId.Scp939)
                    continue;
                var model = new OraclePlugin.JsonWriter();
                try
                {
                    RecordModel(model, pair.Key, role.FpcModule, prefab, rig.transform);
                    json.Raw(model.ToString());
                    count++;
                }
                catch (Exception e)
                {
                    Logger.Error($"SLOracle: could not sample {pair.Key}: {e}");
                }
            }
        }
        finally
        {
            UnityEngine.Object.Destroy(rig);
        }
        json.EndArray().EndObject();
        string path = Path.Combine(output, "hitbox_poses.json");
        File.WriteAllText(path, json.ToString());
        Logger.Info($"SLOracle: sampled {count} character models -> {path}");
    }

    private static void RecordModel(OraclePlugin.JsonWriter json, RoleTypeId role,
        FirstPersonMovementModule fpc, GameObject prefab, Transform rig)
    {
        var instance = UnityEngine.Object.Instantiate(prefab, rig, false);
        foreach (var script in instance.GetComponentsInChildren<MonoBehaviour>(true))
            script.enabled = false;
        var model = instance.GetComponent<CharacterModel>();
        var anim = instance.GetComponentInChildren<Animator>(true);
        bool animated = anim != null && anim.runtimeAnimatorController != null && model is AnimatedCharacterModel;
        try
        {
            // Use a private instance with no owner, networking or physics movement. The
            // native Animator still evaluates its controller and avatar on the server.
            instance.SetActive(true);
            instance.transform.SetLocalPositionAndRotation(Vector3.zero, Quaternion.identity);
            instance.transform.SetParent(null, false);
            if (animated)
            {
                anim!.cullingMode = AnimatorCullingMode.AlwaysAnimate;
                anim.applyRootMotion = false;
            }
            json.BeginObject().Key("role").Number((int)role).Key("prefab").String(prefab.name)
                .Key("animated").Bool(animated).Key("scenarios").BeginArray();
            var hitboxes = model.Hitboxes;
            if (animated && model is AnimatedCharacterModel animatedModel)
            {
                Sample(json, "standing", animatedModel, anim!, hitboxes, Vector2.zero, 0f);
                SampleStandingJump(json, animatedModel, anim!, hitboxes);
                if (fpc.WalkSpeed > 0f)
                {
                    Sample(json, "forward_walk", animatedModel, anim!, hitboxes, Vector2.up, 1f);
                    Sample(json, "backward_walk", animatedModel, anim!, hitboxes, Vector2.down, 1f);
                    Sample(json, "left_walk", animatedModel, anim!, hitboxes, Vector2.left, 1f);
                    Sample(json, "right_walk", animatedModel, anim!, hitboxes, Vector2.right, 1f);
                    if (fpc.SprintSpeed > fpc.WalkSpeed)
                        Sample(json, "forward_sprint", animatedModel, anim!, hitboxes, Vector2.up, fpc.SprintSpeed / fpc.WalkSpeed);
                }
            }
            else
            {
                json.BeginObject().Key("name").String("static").Key("normalized_speed").Float(0f)
                    .Key("frames").BeginArray();
                WriteFrame(json, 0, hitboxes, 0f);
                json.EndArray().EndObject();
            }
            json.EndArray().EndObject();
        }
        finally
        {
            UnityEngine.Object.Destroy(instance);
        }
    }

    private static void Sample(OraclePlugin.JsonWriter json, string name, AnimatedCharacterModel model,
        Animator anim, HitboxIdentity[] hitboxes, Vector2 direction, float normalizedSpeed)
    {
        anim.Rebind();
        anim.Update(SetupAdvance);
        SetGrounded(anim, true);
        model.UpdateAnimatorParameters(direction, normalizedSpeed, 0f);
        if (model.GetComponent<IdlePoseRetainerSubcontroller>() != null)
            model.WalkLayerWeight = normalizedSpeed == 0f ? 0f : 1f;
        float step = 1f / SamplesPerSecond;
        for (int frame = 0; frame < MovingWarmup * SamplesPerSecond; frame++)
            anim.Update(step);
        SampleFrames(json, name, model, anim, hitboxes, normalizedSpeed);
    }

    private static void SampleStandingJump(OraclePlugin.JsonWriter json, AnimatedCharacterModel model,
        Animator anim, HitboxIdentity[] hitboxes)
    {
        int groundedHash = Animator.StringToHash("Grounded");
        if (!anim.parameters.Any(parameter => parameter.nameHash == groundedHash &&
                parameter.type == AnimatorControllerParameterType.Bool))
            return;
        PrepareStandingAirborne(model, anim);
        SampleFrames(json, "standing_airborne", model, anim, hitboxes, 0f);
        foreach (int airborneFrames in LandingAirborneFrames)
        {
            PrepareStandingAirborne(model, anim);
            float step = 1f / SamplesPerSecond;
            for (int i = 0; i < airborneFrames; i++)
                anim.Update(step);
            SetGrounded(anim, true);
            SampleFrames(json, "standing_landing", model, anim, hitboxes, 0f, airborneFrames);
        }
    }

    private static void PrepareStandingAirborne(AnimatedCharacterModel model, Animator anim)
    {
        anim.Rebind();
        SetGrounded(anim, true);
        model.UpdateAnimatorParameters(Vector2.zero, 0f, 0f);
        if (model.GetComponent<IdlePoseRetainerSubcontroller>() != null)
            model.WalkLayerWeight = 0f;
        anim.Update(SetupAdvance);
        SetGrounded(anim, false);
    }

    private static void SetGrounded(Animator anim, bool grounded)
    {
        foreach (var parameter in anim.parameters)
        {
            if (parameter.type == AnimatorControllerParameterType.Bool && parameter.name is "Grounded" or "IsGrounded")
                anim.SetBool(parameter.nameHash, grounded);
        }
    }

    private static void SampleFrames(OraclePlugin.JsonWriter json, string name, AnimatedCharacterModel model,
        Animator anim, HitboxIdentity[] hitboxes, float normalizedSpeed, int? airborneFrames = null)
    {
        float step = 1f / SamplesPerSecond;
        json.BeginObject().Key("name").String(name).Key("normalized_speed").Float(normalizedSpeed);
        if (airborneFrames.HasValue)
            json.Key("airborne_frames").Number(airborneFrames.Value);
        json.Key("frames").BeginArray();
        for (int frame = 0; frame <= CaptureSeconds * SamplesPerSecond; frame++)
        {
            WriteFrame(json, frame, hitboxes, model.WalkCycleRaw);
            anim.Update(step);
        }
        json.EndArray().EndObject();
    }

    private static void WriteFrame(OraclePlugin.JsonWriter json, int frame, HitboxIdentity[] hitboxes, float phase)
    {
        json.BeginObject().Key("frame").Number(frame).Key("walk_cycle");
        if (float.IsNaN(phase) || float.IsInfinity(phase))
            json.Raw("null");
        else
            json.Float(phase);
        json.Key("matrices").BeginArray();
        // The instance root has identity translation and rotation. Unity includes every
        // ancestor's transformation and the prefab's scale in localToWorldMatrix.
        foreach (var hitbox in hitboxes)
        {
            var matrix = hitbox.transform.localToWorldMatrix;
            json.BeginArray();
            for (int row = 0; row < 3; row++)
                for (int column = 0; column < 4; column++)
                    json.Float(matrix[row, column]);
            json.EndArray();
        }
        json.EndArray();
        if (frame % (SamplesPerSecond / 4) == 0)
            WriteRays(json, hitboxes);
        json.EndObject();
    }

    private static void WriteRays(OraclePlugin.JsonWriter json, HitboxIdentity[] hitboxes)
    {
        foreach (var hitbox in hitboxes)
            hitbox.SetColliders(true);
        Physics.SyncTransforms();
        json.Key("rays").BeginArray();
        foreach (float x in new[] { -0.25f, 0f, 0.25f })
        foreach (float y in new[] { 0.4f, 1.2f, 1.65f })
        {
            var origin = new Vector3(x, y, -5f);
            var ray = new Ray(origin, Vector3.forward);
            float limit = 10f;
            int target = -1;
            for (int i = 0; i < hitboxes.Length; i++)
            foreach (var collider in hitboxes[i].TargetColliders)
            {
                if (collider.Raycast(ray, out var hit, limit) && hit.distance < limit)
                {
                    limit = hit.distance;
                    target = i;
                }
            }
            json.BeginObject().Key("origin").BeginArray().Float(x).Float(y).Float(origin.z).EndArray()
                .Key("hitbox").Number(target).Key("distance").Float(limit).EndObject();
        }
        json.EndArray();
    }
}
