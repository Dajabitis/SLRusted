using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    const string Inter = "Interactables.Interobjects.", Basic=Inter+"BasicDoor", Checkpoint=Inter+"CheckpointDoor",
        Pryable=Inter+"PryableDoor", Elevator=Inter+"ElevatorDoor", Airlock=Inter+"AirlockController",
        AudioLog="MapGeneration.Spawnables.AudioLog", Color="UnityEngine.Color", Vector2="UnityEngine.Vector2",
        Workstation="InventorySystem.Items.Firearms.Attachments.WorkstationController",
        Phone="PlayerRoles.Voice.LandlinePhones.LandlinePhone", Scp914="Scp914.Scp914Controller",
        Bowl="Interactables.Interobjects.Scp330Interobject";
    static readonly HashSet<string> Enums = new(StringComparer.Ordinal)
    { Flags, Faction, Phone+"/PhoneState", "Scp914.Scp914KnobSetting", "LightContainmentZoneDecontamination.AnnouncementType" };
    static readonly Dictionary<string,(string Writer,string[] Fields)> Blittable = new(StringComparer.Ordinal)
    { [Color]=("WriteColor",["r","g","b","a"]), [Vector2]=("WriteVector2",["x","y"]) };
    // Exact associated behaviour types in the separately verified 396-entry PB2 room cohort plus
    // declared parents. These are type memberships, not proof of complete attached components.
    static readonly Dictionary<string,string> Bases = new(StringComparer.Ordinal)
    {
        [Door]=Network, [Generator]=GeneratorBase, [GeneratorBase]=Structure, [Structure]=Network,
        [Basic]=Door, [Inter+"BreakableDoor"]=Basic, [Checkpoint]=Door, [Pryable]=Basic, [Elevator]=Basic,
        [Inter+"BasicNonInteractableDoor"]=Basic, [Inter+"DiagonalCargoElevatorDoor"]=Elevator,
        [Inter+"DummyDoor"]=Door, [Airlock]=Network, ["MapGeneration.Spawnables.BreakableGlass"]=Network,
        [AudioLog]=Network, ["RoomLightController"]=Network, [Workstation]=Network, [Phone]=Network, [Scp914]=Network, [Bowl]=Network
    };
    static readonly HashSet<string> Rpcs = new(StringComparer.Ordinal)
    {
        "System.Void "+GeneratorBase+"::RpcDenied("+Flags+")",
        "System.Void "+Basic+"::RpcPlayBeepSound()", "System.Void "+Basic+"::PlayDeniedButtonAnims("+Flags+")",
        "System.Void "+Checkpoint+"::RpcPlayWarningSound()", "System.Void "+Checkpoint+"::RpcPlayDeniedBeep()",
        "System.Void "+Checkpoint+"::PlayDeniedButtonAnims("+Flags+")", "System.Void "+Pryable+"::RpcPryGate()",
        "System.Void "+Airlock+"::RpcAlarm()", "System.Void "+AudioLog+"::RpcPlayLog(System.Single)",
        "System.Void "+Scp914+"::RpcPlaySound(System.Byte)", "System.Void "+Bowl+"::RpcMakeSound()"
    };
    static string[] QualifyLayout(string type, ModuleDefinition unity,ModuleDefinition mirror, MethodReference registration)
    {
        var layout=Blittable[type];var t=Type(unity,type);var members=t.Fields.Where(f=>!f.IsStatic).ToArray();
        Check(t.IsValueType && t.IsSequentialLayout && t.PackingSize<=0 && t.ClassSize<=0
            && members.Select(f=>f.Name).SequenceEqual(layout.Fields)
            && members.All(f=>f.IsPublic && f.FieldType.FullName=="System.Single"),"unqualified value layout: "+type);
        var w=Type(mirror,"Mirror.NetworkWriterExtensions").Methods.Single(m=>m.FullName==registration.FullName);
        var body=w.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
        Check(body.Select(i=>i.OpCode).SequenceEqual(new[]{ OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Callvirt,OpCodes.Ret })
            && body[2].Operand is GenericInstanceMethod g && g.Name=="WriteBlittable" && g.DeclaringType.FullName=="Mirror.NetworkWriter"
            && g.GenericArguments.Count==1 && g.GenericArguments[0].FullName==type && registration.Name==layout.Writer,
            "unqualified registered value writer: "+type);
        return members.Select(f=>f.Name+":"+f.FieldType.FullName).ToArray();
    }
}
