using UnityEngine;

namespace AdminToys;

/// <summary>What plugins place in the world. Its properties are at LabAPI's class for it.</summary>
public abstract class AdminToyBase : Mirror.NetworkBehaviour { private protected AdminToyBase() { } }

[Flags]
public enum PrimitiveFlags : byte { None = 0, Collidable = 1, Visible = 2 }

public class PrimitiveObjectToy : AdminToyBase { internal PrimitiveObjectToy() { } }
public class LightSourceToy : AdminToyBase { internal LightSourceToy() { } }
public class TextToy : AdminToyBase { internal TextToy() { } }
public class SpeakerToy : AdminToyBase { internal SpeakerToy() { } }
public class CapybaraToy : AdminToyBase { internal CapybaraToy() { } }
public class ShootingTarget : AdminToyBase { internal ShootingTarget() { } }
public class Scp079CameraToy : AdminToyBase { internal Scp079CameraToy() { } }

public class InvisibleInteractableToy : AdminToyBase
{
    public enum ColliderShape { Box, Sphere, Capsule }
    internal InvisibleInteractableToy() { }
}

public class WaypointToy : AdminToyBase
{
    public const float MaxBounds = 255.9961f;
    internal WaypointToy() { }
}
