namespace SLForge.SDK;

/// <summary>Completed role assignment, including same-role reassignment. IDs are not durable handles.</summary>
public sealed record RoleChangedEvent(int ConnectionId, uint NetId, int PlayerId,
    RoleTypeId PreviousRole, RoleTypeId NewRole, RoleSpawnFlags SpawnFlags);
