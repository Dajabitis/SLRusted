using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    const string BasicRagdoll="PlayerRoles.Ragdolls.BasicRagdoll", DynamicRagdoll="PlayerRoles.Ragdolls.DynamicRagdoll";
    const string TargetData="System.Void AdminToys.ShootingTarget::TargetRpcReceiveData(Mirror.NetworkConnection,System.Single,System.Single,UnityEngine.Vector3,PlayerStatsSystem.DamageHandlerBase)";
    static readonly Dictionary<string,(string Owner,string Method,string[] Calls)> ResourceWriters = new(StringComparer.Ordinal)
    {
        ["RecyclablePlayerId"]=("RecyclablePlayerIdReaderWriter","WriteRecyclablePlayerId",["WriteByte"]),
        [CommandData+"[]"]=(Generated,"_Write_"+CommandData+"[]",["WriteArray"]),
        ["System.String[]"]=(Generated,"_Write_System.String[]",["WriteArray"]),
        [ItemId+"[]"]=(Generated,"_Write_"+ItemId+"[]",["WriteArray"]),
        ["System.UInt16[]"]=(Generated,"_Write_System.UInt16[]",["WriteArray"]),
        ["PlayerRoles.RoleTypeId"]=("PlayerRoles.PlayerRoleEnumsReadersWriters","WriteRoleType",["WriteSByte"]),
        ["RelativePositioning.RelativePosition"]=("RelativePositioning.RelativePositionSerialization","WriteRelativePosition",["Write"]),
        ["MapGeneration.RoomIdentifier"]=("AdminToys.RoomReaderWriters","WriteRoomIdentifier",
            ["WriteBool","WriteSByte","WriteSByte","WriteSByte","WriteByte","WriteByte","WriteByte"]),
        ["ReferenceHub"]=("Utils.Networking.ReferenceHubReaderWriter","WriteReferenceHub",["WriteRecyclablePlayerId"]),
        ["PlayerStatsSystem.DamageHandlerBase"]=("PlayerStatsSystem.DamageHandlerReaderWriter","WriteDamageHandler",
            ["WriteByte","WriteAdditionalData"]),
        ["PlayerRoles.Ragdolls.RagdollData"]=("PlayerRoles.Ragdolls.RagdollDataReaderWriter","WriteRagdollData",
            ["WriteByte","WriteString","WriteDamageHandler","WriteRelativePosition","WriteLowPrecisionQuaternion",
             "WriteVector3","WriteDouble","WriteUShort","WriteReferenceHub"])
    };

    // Call sites include mutually exclusive branches. Do not treat them as linear writes.
    static object ResourceDispatch(ModuleDefinition game, Dictionary<string,MethodReference> writers)
    {
        var result=new SortedDictionary<string,string[]>(StringComparer.Ordinal);
        foreach(var (name,expected) in ResourceWriters)
        {
            var method=Type(game,expected.Owner).Methods.Single(m=>m.FullName==writers[name].FullName);
            var calls=method.Body.Instructions.Where(i=>i.OpCode==OpCodes.Call || i.OpCode==OpCodes.Callvirt)
                .Select(i=>(MethodReference)i.Operand).Where(m=>m.Name.StartsWith("Write",StringComparison.Ordinal)).ToArray();
            Check(method.Name==expected.Method && calls.Select(m=>m.Name).SequenceEqual(expected.Calls),
                "unexpected resource serializer dispatch: "+name);
            result.Add(name,calls.Select(m=>m.FullName).ToArray());
        }
        return result;
    }
}
