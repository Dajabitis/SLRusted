using System;
using System.Collections.Generic;
using System.IO;
using InventorySystem;
using MEC;
using UnityEngine;
using UnityEngine.SceneManagement;
using Logger = LabApi.Features.Console.Logger;
using Object = UnityEngine.Object;

namespace SLOracle;

/// Measures the native pickup prefabs as passive rigid bodies. No item is spawned on the
/// network and no inventory, projectile, fuse, or damage script runs during the experiment.
internal static class PickupProbe
{
    private static readonly ItemType[] Items = {
        ItemType.KeycardJanitor, ItemType.GunCOM15, ItemType.Medkit,
        ItemType.GrenadeHE, ItemType.GrenadeFlash, ItemType.SCP018,
    };

    internal static IEnumerator<float> Record(string output, Action? shutdown)
    {
        var cleanup = new List<GameObject>();
        var scene = SceneManager.CreateScene("SLOracle.Pickups", new CreateSceneParameters(LocalPhysicsMode.Physics3D));
        var physics = scene.GetPhysicsScene();
        float dt = Time.fixedDeltaTime;
        try
        {
            var json = new OraclePlugin.JsonWriter();
            json.BeginObject();
            json.Key("format").String("sloracle-passive-pickups-v1");
            json.Key("game_version").String(GameCore.Version.VersionString);
            json.Key("fixed_step").Float(dt);
            json.Key("cases").BeginArray();
            foreach (var item in Items)
            {
                if (!InventoryItemLoader.AvailableItems.TryGetValue(item, out var template)
                    || template.PickupDropModel == null)
                    throw new InvalidOperationException($"Missing pickup prototype for {item}");
                var pickup = template.PickupDropModel;
                foreach (bool throwInput in new[] { false, true })
                {
                    var floor = new GameObject("Oracle pickup floor");
                    cleanup.Add(floor);
                    SceneManager.MoveGameObjectToScene(floor, scene);
                    floor.transform.position = Vector3.down * 0.5f;
                    floor.AddComponent<BoxCollider>().size = new Vector3(12f, 1f, 12f);

                    // Set up the clone under an inactive parent. Remove authored scripts
                    // before enabling physics, and leave the prefab colliders/materials intact.
                    var fixture = new GameObject("Oracle pickup fixture");
                    cleanup.Add(fixture);
                    fixture.SetActive(false);
                    SceneManager.MoveGameObjectToScene(fixture, scene);
                    var clone = Object.Instantiate(pickup.gameObject, fixture.transform);
                    foreach (var script in clone.GetComponentsInChildren<MonoBehaviour>(true))
                        if (script != null) Object.DestroyImmediate(script);
                    var body = clone.GetComponent<Rigidbody>() ?? throw new InvalidOperationException($"Missing Rigidbody for {item}");
                    fixture.SetActive(true);
                    body.position = Vector3.up * 1.5f;
                    body.rotation = pickup.transform.rotation;
                    body.isKinematic = false;
                    body.linearVelocity = throwInput ? new Vector3(2f, 0f, 0f) : Vector3.zero;
                    body.angularVelocity = throwInput ? new Vector3(0f, 2f, 1f) : Vector3.zero;
                    body.WakeUp();
                    Physics.SyncTransforms();

                    json.BeginObject();
                    json.Key("item").String(item.ToString());
                    json.Key("asset_id").Number((ulong)pickup.netIdentity.assetId);
                    json.Key("input").String(throwInput ? "velocity_and_spin" : "drop");
                    json.Key("mass").Float(body.mass);
                    json.Key("center_of_mass"); Vector(json, body.centerOfMass);
                    json.Key("inertia_tensor"); Vector(json, body.inertiaTensor);
                    json.Key("inertia_tensor_rotation"); Rotation(json, body.inertiaTensorRotation);
                    json.Key("linear_damping").Float(body.linearDamping);
                    json.Key("angular_damping").Float(body.angularDamping);
                    json.Key("gravity").Bool(body.useGravity);
                    json.Key("collision_detection").String(body.collisionDetectionMode.ToString());
                    json.Key("samples").BeginArray();
                    for (int tick = 0; tick <= 100; tick++)
                    {
                        if (tick != 0) physics.Simulate(dt);
                        json.BeginObject();
                        json.Key("tick").Number((long)tick);
                        json.Key("position"); Vector(json, body.position);
                        json.Key("rotation"); Rotation(json, body.rotation);
                        json.Key("velocity"); Vector(json, body.linearVelocity);
                        json.Key("angular_velocity"); Vector(json, body.angularVelocity);
                        json.Key("sleeping").Bool(body.IsSleeping());
                        json.EndObject();
                    }
                    json.EndArray().EndObject();
                    Object.DestroyImmediate(fixture);
                    Object.DestroyImmediate(floor);
                    yield return Timing.WaitForOneFrame;
                }
            }
            json.EndArray().EndObject();
            File.WriteAllText(Path.Combine(output, "passive-pickups-v1.json"), json.ToString());
            Logger.Info("SLOracle: recorded passive native pickups");
        }
        finally
        {
            foreach (var item in cleanup) if (item != null) Object.DestroyImmediate(item);
            SceneManager.UnloadSceneAsync(scene);
            shutdown?.Invoke();
        }
    }

    private static void Vector(OraclePlugin.JsonWriter json, Vector3 v) =>
        json.BeginArray().Float(v.x).Float(v.y).Float(v.z).EndArray();

    private static void Rotation(OraclePlugin.JsonWriter json, Quaternion q) =>
        json.BeginArray().Float(q.x).Float(q.y).Float(q.z).Float(q.w).EndArray();
}
