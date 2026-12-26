namespace UnityEngine;

public class Collider : Component { internal Collider() { } }

/// <summary>The body of a player. The server moves it.</summary>
public class CharacterController : Collider
{
    internal CharacterController(float height) => this.height = height;

    /// <summary>Of the role, without the player's own size.</summary>
    public float height { get; }
}
