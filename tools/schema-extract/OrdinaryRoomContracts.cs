using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    const string Inter = "Interactables.Interobjects.", Basic=Inter+"BasicDoor", Checkpoint=Inter+"CheckpointDoor",
        Pryable=Inter+"PryableDoor", Elevator=Inter+"ElevatorDoor", Airlock=Inter+"AirlockController",
        AudioLog="MapGeneration.Spawnables.AudioLog", Color="UnityEngine.Color";
    // Exact associated behaviour types in the separately verified 396-entry PB2 room cohort plus
    // declared parents. These are type memberships, not proof of complete attached components.
    static readonly Dictionary<string,string> Bases = new(StringComparer.Ordinal)
    {
        [Door]=Network, [Generator]=GeneratorBase, [GeneratorBase]=Structure, [Structure]=Network,
        [Basic]=Door, [Inter+"BreakableDoor"]=Basic, [Checkpoint]=Door, [Pryable]=Basic, [Elevator]=Basic,
        [Inter+"BasicNonInteractableDoor"]=Basic, [Inter+"DiagonalCargoElevatorDoor"]=Elevator,
        [Inter+"DummyDoor"]=Door, [Airlock]=Network, ["MapGeneration.Spawnables.BreakableGlass"]=Network,
        [AudioLog]=Network, ["RoomLightController"]=Network
    };
    static readonly HashSet<string> Rpcs = new(StringComparer.Ordinal)
    {
        "System.Void "+GeneratorBase+"::RpcDenied("+Flags+")",
        "System.Void "+Basic+"::RpcPlayBeepSound()", "System.Void "+Basic+"::PlayDeniedButtonAnims("+Flags+")",
        "System.Void "+Checkpoint+"::RpcPlayWarningSound()", "System.Void "+Checkpoint+"::RpcPlayDeniedBeep()",
        "System.Void "+Checkpoint+"::PlayDeniedButtonAnims("+Flags+")", "System.Void "+Pryable+"::RpcPryGate()",
        "System.Void "+Airlock+"::RpcAlarm()", "System.Void "+AudioLog+"::RpcPlayLog(System.Single)"
    };
    static string[] QualifyColor(ModuleDefinition unity,ModuleDefinition mirror, MethodReference registration)
    {
        var t=Type(unity,Color);var members=t.Fields.Where(f=>!f.IsStatic).ToArray();
        Check(t.IsValueType && t.IsSequentialLayout && t.PackingSize<=0 && t.ClassSize<=0
            && members.Select(f=>f.Name).SequenceEqual(new[]{"r","g","b","a"})
            && members.All(f=>f.IsPublic && f.FieldType.FullName=="System.Single"),"unqualified Color layout");
        var w=Type(mirror,"Mirror.NetworkWriterExtensions").Methods.Single(m=>m.FullName==registration.FullName);
        var body=w.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
        Check(body.Select(i=>i.OpCode).SequenceEqual(new[]{ OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Callvirt,OpCodes.Ret })
            && body[2].Operand is GenericInstanceMethod g && g.Name=="WriteBlittable" && g.DeclaringType.FullName=="Mirror.NetworkWriter"
            && g.GenericArguments.Count==1 && g.GenericArguments[0].FullName==Color && registration.Name=="WriteColor",
            "unqualified registered Color writer");
        return members.Select(f=>f.Name+":"+f.FieldType.FullName).ToArray();
    }
}
