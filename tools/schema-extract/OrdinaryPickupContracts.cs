using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    static object PickupWriters(ModuleDefinition game, ModuleDefinition mirror, Dictionary<string,MethodReference> writers)
    {
        var serializer=Type(game,PickupInfo+"Serializer").Methods.Single(m=>m.FullName==writers[PickupInfo].FullName);
        var code=serializer.Body.Instructions.ToArray();
        Check(serializer.Name=="WritePickupSyncInfo" && code.Select(i=>i.OpCode).SequenceEqual(new[]{
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Conv_I1,OpCodes.Call,
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Call,
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Call,
            OpCodes.Ldarg_0,OpCodes.Ldarga_S,OpCodes.Call,OpCodes.Callvirt,OpCodes.Ret}),
            "unexpected pickup serializer");
        string Field(int n)=>((FieldReference)code[n].Operand).FullName;
        string Call(int n)=>((MethodReference)code[n].Operand).FullName;
        Check(Field(2)==Items+"ItemType "+PickupInfo+"::ItemId" && Call(4)==writers["System.SByte"].FullName &&
            Field(7)=="System.UInt16 "+PickupInfo+"::Serial" && Call(8)==writers["System.UInt16"].FullName &&
            Field(11)=="System.Single "+PickupInfo+"::WeightKg" && Call(12)==writers["System.Single"].FullName &&
            code[14].Operand is ParameterDefinition arg && arg.Index==1 &&
            Call(15)=="System.Byte "+PickupInfo+"::get_SyncedFlags()" &&
            Call(16)=="System.Void Mirror.NetworkWriter::WriteByte(System.Byte)", "unexpected pickup fields");
        var getter=Type(game,PickupInfo).Methods.Single(m=>m.FullName==Call(15)).Body.Instructions;
        Check(getter.Select(i=>i.OpCode).SequenceEqual(new[]{OpCodes.Ldarg_0,OpCodes.Ldfld,OpCodes.Ret}) &&
            ((FieldReference)getter[1].Operand).FullName==PickupInfo+"/PickupFlags "+PickupInfo+"::_flags",
            "unexpected pickup flags");
        var segment=Type(mirror,"Mirror.NetworkWriterExtensions").Methods.Single(m=>m.FullName==writers[Segment].FullName);
        var body=segment.Body.Instructions;
        Check(segment.Name=="WriteArraySegmentAndSize" && body.Select(i=>i.OpCode).SequenceEqual(new[]{
            OpCodes.Ldarg_0,OpCodes.Ldarga_S,OpCodes.Call,OpCodes.Ldarga_S,OpCodes.Call,
            OpCodes.Ldarga_S,OpCodes.Call,OpCodes.Call,OpCodes.Ret}) &&
            new[]{1,3,5}.All(n=>body[n].Operand is ParameterDefinition a && a.Index==1) &&
            new[]{2,4,6}.Select(n=>((MethodReference)body[n].Operand).Name)
                .SequenceEqual(new[]{"get_Array","get_Offset","get_Count"}) &&
            ((MethodReference)body[7].Operand).FullName==
                "System.Void Mirror.NetworkWriterExtensions::WriteBytesAndSize(Mirror.NetworkWriter,System.Byte[],System.Int32,System.Int32)",
            "unexpected pickup segment writer");
        return new { fields=new[]{"ItemId:SByte","Serial:UInt16","WeightKg:Single","_flags:Byte"}, segment=segment.Name };
    }
}
