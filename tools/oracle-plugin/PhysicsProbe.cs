using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using MEC;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLOracle;

internal static class PhysicsProbe
{
    internal static IEnumerator<float> Record(string output, bool quitWhenDone)
    {
        // Isolate the controlled experiment from Facility's colliders and pickup scripts.
        var origin = new Vector3(0, 800, 0);
        var floor = new GameObject("Physics oracle floor");
        floor.transform.position = origin + new Vector3(0, -0.5f, 0);
        floor.AddComponent<BoxCollider>().size = new Vector3(8, 1, 8);
        var ball = new GameObject("Physics oracle sphere");
        ball.transform.position = origin + new Vector3(0, 1.5f, 0);
        ball.AddComponent<SphereCollider>().radius = 0.2f;
        var body = ball.AddComponent<Rigidbody>();
        body.mass = 2;
        body.angularDamping = 0.05f;
        var material = new PhysicsMaterial("Physics oracle friction")
        {
            staticFriction = 0.8f, dynamicFriction = 0.2f
        };
        var horizontalOrigin = origin + new Vector3(0, 0, 12);
        var slopeOrigin = origin + new Vector3(0, 0, -12);
        var horizontal = CreateSlider(horizontalOrigin, 0f, material, out var horizontalFloor);
        var slope = CreateSlider(slopeOrigin, 25f, material, out var slopeFloor);
        var data = new StringBuilder();
        var sliding = new StringBuilder("[");
        string Number(float value) => value.ToString("R", CultureInfo.InvariantCulture);
        data.Append("{\"fixed_step\":").Append(Number(Time.fixedDeltaTime)).Append(",\"samples\":[");
        for (int tick = 0; tick <= 240; tick++)
        {
            if (tick > 0)
            {
                data.Append(',');
                sliding.Append(',');
            }
            data.Append("{\"height\":").Append(Number(body.position.y - origin.y))
                .Append(",\"sleeping\":").Append(body.IsSleeping() ? "true" : "false").Append('}');
            if (tick == 200)
                body.AddForce(new Vector3(0, 4, 0), ForceMode.Impulse);
            sliding.Append('[').Append(Number(horizontal.position.x - horizontalOrigin.x))
                .Append(',').Append(Number(slope.position.x - slopeOrigin.x)).Append(']');
            if (tick == 20)
                horizontal.AddForce(new Vector3(2, 0, 0), ForceMode.VelocityChange);
            yield return Timing.WaitForOneFrame;
        }
        data.Append("]}");
        File.WriteAllText(Path.Combine(output, "physics.json"), data.ToString());
        File.WriteAllText(Path.Combine(output, "sliding.json"), sliding.Append(']').ToString());
        Object.Destroy(ball);
        Object.Destroy(floor);
        Object.Destroy(horizontal.gameObject);
        Object.Destroy(slope.gameObject);
        Object.Destroy(horizontalFloor);
        Object.Destroy(slopeFloor);
        Object.Destroy(material);
        Logger.Info("SLOracle: recorded Rigidbody drop, rest and wake");
        if (quitWhenDone)
        {
            ServerConsole.AddOutputEntry(default(ServerOutput.ExitActionShutdownEntry));
            Timing.CallDelayed(2f, () => Shutdown.Quit());
        }
    }

    private static Rigidbody CreateSlider(Vector3 origin, float degrees, PhysicsMaterial material, out GameObject floor)
    {
        Quaternion rotation = Quaternion.Euler(0, 0, degrees);
        Vector3 normal = rotation * Vector3.up;
        floor = new GameObject("Physics oracle sliding floor");
        floor.transform.SetPositionAndRotation(origin - normal * 0.5f, rotation);
        var ground = floor.AddComponent<BoxCollider>();
        ground.size = new Vector3(20, 1, 4);
        ground.sharedMaterial = material;
        var slider = new GameObject("Physics oracle slider");
        slider.transform.SetPositionAndRotation(origin + normal * 0.2f, rotation);
        var collider = slider.AddComponent<BoxCollider>();
        collider.size = Vector3.one * 0.4f;
        collider.sharedMaterial = material;
        var body = slider.AddComponent<Rigidbody>();
        body.constraints = RigidbodyConstraints.FreezeRotation;
        return body;
    }
}
