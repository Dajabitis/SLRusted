namespace SLForge.SDK;

/// <summary>A managed plugin instance. The host calls lifecycle methods serially.</summary>
public abstract class Plugin
{
    public abstract void OnEnabled();
    public abstract void OnDisabled();
}
