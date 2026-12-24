using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    const string Warhead="AlphaWarheadSyncInfo", NullablePosition="System.Nullable`1<UnityEngine.Vector3>";

    static object SceneWriters(ModuleDefinition game, ModuleDefinition mirror, Dictionary<string,MethodReference> writers)
    {
        var position=Type(mirror,"Mirror.NetworkWriterExtensions").Methods.Single(m=>m.FullName==writers[NullablePosition].FullName);
        var p=position.Body.Instructions.ToArray();
        Check(position.Name=="WriteVector3Nullable" && p.Select(i=>i.OpCode).SequenceEqual(
            new[]{OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Callvirt,OpCodes.Ret}) &&
            p[2].Operand is GenericInstanceMethod g && g.Name=="WriteBlittableNullable" &&
            g.DeclaringType.FullName=="Mirror.NetworkWriter" && g.GenericArguments.Single().FullName=="UnityEngine.Vector3",
            "unexpected nullable position serializer");

        var writer=Type(game,"AlphaWarheadSyncInfoSerializer").Methods.Single(m=>m.FullName==writers[Warhead].FullName);
        var code=writer.Body.Instructions.ToArray();
        Check(writer.Name=="WriteAlphaWarheadSyncInfo" && code.Select(i=>i.OpCode).SequenceEqual(new[]{
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Call,
            OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Ldc_R8,OpCodes.Bne_Un_S,OpCodes.Ret,
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Callvirt,
            OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Ldfld,OpCodes.Callvirt,OpCodes.Ret}),
            "unexpected warhead writer control flow");
        string Field(int n)=>((FieldReference)code[n].Operand).FullName;
        string Call(int n)=>((MethodReference)code[n].Operand).FullName;
        Check(Field(2)=="System.Double AlphaWarheadSyncInfo::StartTime" && Field(5)==Field(2) &&
            Call(3)==writers["System.Double"].FullName && (double)code[6].Operand==0 && code[7].Operand==code[9] &&
            Field(11)=="System.Byte AlphaWarheadSyncInfo::ScenarioId" &&
            Field(15)=="WarheadScenarioType AlphaWarheadSyncInfo::ScenarioType" &&
            Call(12)=="System.Void Mirror.NetworkWriter::WriteByte(System.Byte)" && Call(16)==Call(12),
            "unexpected warhead fields or branch");
        return new { nullable_position=position.Name, warhead_first="StartTime",
            warhead_when_nonzero=new[]{"ScenarioId","ScenarioType"} };
    }
}
