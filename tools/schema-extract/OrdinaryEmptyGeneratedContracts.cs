using System.Text.Json;
using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    // Grouped52 matched effective public declarations with zero declared instance fields
    // and the exact prior W/L generated registration names for these five only.
    // Empty declarations alone do not prove a writer, reader or ordinary payload closure.
    static readonly Dictionary<string,string> Wave19EmptyGenerated = new(StringComparer.Ordinal)
    {
        ["DisplayKit.Messages.AddElementMessage"]="_Write_DisplayKit.Messages.AddElementMessage",
        ["DisplayKit.Messages.RemoveElementMessage"]="_Write_DisplayKit.Messages.RemoveElementMessage",
        ["DisplayKit.Messages.UpdateCanvasMessage"]="_Write_DisplayKit.Messages.UpdateCanvasMessage",
        ["InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect/HumeBlockMsg"]="_Write_InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect/HumeBlockMsg",
        ["PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConfirmationBox/ScpReviveBlockMessage"]="_Write_PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConfirmationBox/ScpReviveBlockMessage",
    };

    static bool EmptyEffectivePublic(TypeDefinition t) => t.DeclaringType is null
        ? t.IsPublic
        : t.IsNestedPublic && EmptyEffectivePublic(t.DeclaringType);

    static void CheckEmptyOrdinaryDeclaration(string n,TypeDefinition t)
    {
        // Stop at the exact allowlist/visibility before any member inquiry.
        Check(Wave19EmptyGenerated.ContainsKey(n) && Messages.Contains(n) && MessageTypes.Contains(n)
            && t.FullName==n && EmptyEffectivePublic(t),"unqualified public ordinary empty declaration: "+n);
        Check(t.IsValueType && !t.IsEnum && !t.HasGenericParameters && t.BaseType?.FullName=="System.ValueType"
            && t.Interfaces.Count(i=>i.InterfaceType.FullName=="Mirror.NetworkMessage")==1,
            "unqualified ordinary empty declaration category: "+n);
        // Field access attribute only; do not read any name/signature/value of a field
        // that would make this declaration nonempty (including a nonpublic field).
        Check(!t.Fields.Any(f=>!f.IsStatic),"ordinary empty declaration has an instance field: "+n);
    }

    static void CheckEmptyOrdinaryWriterReference(string n,MethodReference w,ModuleDefinition game,ModuleDefinition mirror,TypeDefinition target)
    {
        Check(Wave19EmptyGenerated.TryGetValue(n,out var expected) && w.DeclaringType.FullName==Generated
            && w.Name==expected && !w.HasThis && !w.ExplicitThis && !w.HasGenericParameters
            && w.ReturnType.FullName=="System.Void" && w.Parameters.Count==2
            && w.Parameters[0].ParameterType.FullName=="Mirror.NetworkWriter" && w.Parameters[1].ParameterType.FullName==n,
            "unexpected ordinary empty generated writer registration: "+n);
        // FullName alone is insufficient: reject homonymous external refs without
        // resolving them. The exact local TypeDef and pinned Mirror assembly name
        // (including version/public-key identity) must agree with the signature.
        Check(ReferenceEquals(target.Module,game) && target.FullName==n
            && ReferenceEquals(w.Parameters[1].ParameterType,target),"ordinary empty writer parameter T scope differs: "+n);
        Check(mirror.Assembly.Name.Name=="Mirror" && w.Parameters[0].ParameterType.Scope is AssemblyNameReference mirrorScope
            && mirrorScope.FullName==mirror.Assembly.Name.FullName,"ordinary empty writer NetworkWriter scope differs: "+n);
    }

    static void RecordEmptyOrdinaryRegistration(string n,MethodReference w,HashSet<string> registered,ModuleDefinition registrationModule,ModuleDefinition game,ModuleDefinition mirror,TypeDefinition target)
    {
        CheckEmptyOrdinaryWriterReference(n,w,game,mirror,target);
        Check(ReferenceEquals(registrationModule,game) && w.DeclaringType.Scope is ModuleDefinition definingModule
            && ReferenceEquals(definingModule,game),"ordinary empty writer registration is not in the exact game module: "+n);
        // The existing per-module duplicate gate remains in place. Also reject cross-module
        // duplicate registrations for these five, even if they name the same writer.
        Check(registered.Add(n),"duplicate ordinary empty generated writer registration: "+n);
    }

    static void CheckEmptyOrdinaryRegistrationSet(HashSet<string> registered) =>
        Check(registered.SetEquals(Wave19EmptyGenerated.Keys),"ordinary empty generated writer registration set incomplete or extra");

    static void CheckEmptyOrdinaryWriter(string n,MethodDefinition w,ModuleDefinition game,ModuleDefinition mirror,TypeDefinition target)
    {
        CheckEmptyOrdinaryWriterReference(n,w,game,mirror,target);
        // Only the exact public generated method can reach its body. Never inspect a
        // different, inaccessible, abstract, custom or unresolved method body.
        Check(w.IsStatic && w.IsPublic && ReferenceEquals(w.DeclaringType.Module,game) && EmptyEffectivePublic(w.DeclaringType) && w.HasBody,
            "ordinary empty generated method not public/direct: "+n);
        var body=w.Body;
        Check(body.Variables.Count==0 && body.ExceptionHandlers.Count==0,
            "ordinary empty generated writer locals/handlers: "+n);
        var ins=body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
        Check(ins.Length==1 && ins[0].OpCode==OpCodes.Ret && ins[0].Operand is null,
            "ordinary empty generated writer has extra instructions: "+n);
    }

    // Synthetic in-memory Cecil controls: no read of stock DLLs, values or bodies.
    // The test invokes the same production admission and body predicates above.
    internal static int RunEmptyOrdinaryWriterSelfTest()
    {
        const string n="DisplayKit.Messages.AddElementMessage";
        using var module=ModuleDefinition.CreateModule("ordinary-empty-writer-synthetic",ModuleKind.Dll);
        using var mirror=ModuleDefinition.CreateModule("Mirror",ModuleKind.Dll);
        var valueBase=new TypeReference("System","ValueType",module,module.TypeSystem.CoreLibrary);
        var target=new TypeDefinition("DisplayKit.Messages","AddElementMessage",TypeAttributes.Public|TypeAttributes.Sealed,valueBase);
        target.Interfaces.Add(new InterfaceImplementation(new TypeReference("Mirror","NetworkMessage",module,module)));
        module.Types.Add(target);
        var owner=new TypeDefinition("Mirror","GeneratedNetworkCode",TypeAttributes.Public|TypeAttributes.Class,module.TypeSystem.Object);
        module.Types.Add(owner);
        var w=new MethodDefinition(Wave19EmptyGenerated[n],MethodAttributes.Public|MethodAttributes.Static,module.TypeSystem.Void);
        w.Parameters.Add(new ParameterDefinition(new TypeReference("Mirror","NetworkWriter",module,mirror.Assembly.Name)));
        w.Parameters.Add(new ParameterDefinition(target));owner.Methods.Add(w);
        var il=w.Body.GetILProcessor();il.Append(il.Create(OpCodes.Nop));il.Append(il.Create(OpCodes.Ret));
        CheckEmptyOrdinaryDeclaration(n,target);
        CheckEmptyOrdinaryWriter(n,w,module,mirror,target);
        var registered=new HashSet<string>(StringComparer.Ordinal);
        RecordEmptyOrdinaryRegistration(n,w,registered,module,module,mirror,target);
        CheckEmptyOrdinaryRegistrationSet(Wave19EmptyGenerated.Keys.ToHashSet(StringComparer.Ordinal));
        var outcomes=new List<string>();
        void Refuses(string label,string reason,Action action)
        {
            try{action();}catch(InvalidDataException e) when(e.Message.StartsWith(reason,StringComparison.Ordinal))
            {outcomes.Add(label);return;}
            throw new InvalidDataException("ordinary empty negative control unexpectedly accepted: "+label);
        }
        Refuses("unlisted_empty","unqualified public ordinary empty declaration",()=>CheckEmptyOrdinaryDeclaration("Synthetic.UnlistedEmpty",target));
        target.IsPublic=false;
        Refuses("nonpublic_type","unqualified public ordinary empty declaration",()=>CheckEmptyOrdinaryDeclaration(n,target));
        target.IsPublic=true;
        var field=new FieldDefinition("Extra",FieldAttributes.Public,module.TypeSystem.Int32);
        target.Fields.Add(field);
        Refuses("additional_field","ordinary empty declaration has an instance field",()=>CheckEmptyOrdinaryDeclaration(n,target));
        target.Fields.Remove(field);
        w.IsPublic=false;
        Refuses("nonpublic_writer","ordinary empty generated method not public/direct",()=>CheckEmptyOrdinaryWriter(n,w,module,mirror,target));
        w.IsPublic=true;
        var more=il.Create(OpCodes.Ldc_I4_0);var pop=il.Create(OpCodes.Pop);
        il.InsertBefore(w.Body.Instructions.Last(),more);il.InsertAfter(more,pop);
        Refuses("additional_op","ordinary empty generated writer has extra instructions",()=>CheckEmptyOrdinaryWriter(n,w,module,mirror,target));
        il.Remove(pop);il.Remove(more);
        var variable=new VariableDefinition(module.TypeSystem.Int32);w.Body.Variables.Add(variable);
        Refuses("local_variable","ordinary empty generated writer locals/handlers",()=>CheckEmptyOrdinaryWriter(n,w,module,mirror,target));
        w.Body.Variables.Remove(variable);
        var handler=new ExceptionHandler(ExceptionHandlerType.Finally);w.Body.ExceptionHandlers.Add(handler);
        Refuses("exception_handler","ordinary empty generated writer locals/handlers",()=>CheckEmptyOrdinaryWriter(n,w,module,mirror,target));
        w.Body.ExceptionHandlers.Remove(handler);
        Refuses("missing_registration","ordinary empty generated writer registration set incomplete",()=>CheckEmptyOrdinaryRegistrationSet(registered));
        Refuses("duplicate_registration","duplicate ordinary empty generated writer registration",()=>RecordEmptyOrdinaryRegistration(n,w,registered,module,module,mirror,target));
        using var other=ModuleDefinition.CreateModule("ordinary-empty-other-synthetic",ModuleKind.Dll);
        Refuses("wrong_registration_module","ordinary empty writer registration is not in the exact game module",()=>RecordEmptyOrdinaryRegistration(n,w,new HashSet<string>(StringComparer.Ordinal),other,module,mirror,target));
        var originalName=w.Name;w.Name="Other";
        Refuses("wrong_registered_method","unexpected ordinary empty generated writer registration",()=>CheckEmptyOrdinaryWriterReference(n,w,module,mirror,target));
        w.Name=originalName;
        var savedT=w.Parameters[1].ParameterType;
        w.Parameters[1].ParameterType=new TypeReference(target.Namespace,target.Name,module,other.Assembly.Name);
        Refuses("homonymous_external_T","ordinary empty writer parameter T scope differs",()=>CheckEmptyOrdinaryWriterReference(n,w,module,mirror,target));
        w.Parameters[1].ParameterType=savedT;
        var savedWriter=w.Parameters[0].ParameterType;
        w.Parameters[0].ParameterType=new TypeReference("Mirror","NetworkWriter",module,other.Assembly.Name);
        Refuses("homonymous_external_NetworkWriter","ordinary empty writer NetworkWriter scope differs",()=>CheckEmptyOrdinaryWriterReference(n,w,module,mirror,target));
        w.Parameters[0].ParameterType=new TypeReference("Mirror","NetworkWriter",module,new AssemblyNameReference("Mirror",new Version(9,9,9,9)));
        Refuses("homonymous_wrong_Mirror_identity","ordinary empty writer NetworkWriter scope differs",()=>CheckEmptyOrdinaryWriterReference(n,w,module,mirror,target));
        w.Parameters[0].ParameterType=savedWriter;
        CheckEmptyOrdinaryDeclaration(n,target);CheckEmptyOrdinaryWriter(n,w,module,mirror,target);
        Console.WriteLine(JsonSerializer.Serialize(new{result="PASS",positive="synthetic sole Ret (Nop ignored)",negative=outcomes}));
        return 0;
    }
}
