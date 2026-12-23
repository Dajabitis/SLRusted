$ErrorActionPreference = 'Stop'
$code = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'ExactPath.cs')) + @"

public static class ResolverFixture
{
    private sealed class Node
    {
        public readonly string Name;
        public readonly Node[] Kids;
        public Node(string n, params Node[] kids) { Name=n; Kids=kids; }
    }
    private static void Require(bool ok, string why) { if (!ok) throw new Exception(why); }
    private static string Resolve(Node root, string path, out Node found)
    {
        return ExactPath.Resolve(root,path,n=>n.Kids.Length,(n,i)=>n.Kids[i],n=>n.Name,out found);
    }
    public static int Run()
    {
        var want=new Node("gate"); var root=new Node("root",new Node("other",new Node("gate")),new Node("A",want));
        Require(Resolve(root,"A/gate",out Node found)=="present" && Object.ReferenceEquals(want,found),"exact");
        Require(Resolve(root,"gate",out found)=="missing_segment" && found==null,"no descendant fallback");
        Require(Resolve(root,"a/gate",out found)=="missing_segment","ordinal");
        Require(Resolve(new Node("root",new Node("A"),new Node("A")),"A",out found)=="ambiguous_segment" && found==null,"ambiguous");
        Require(ExactPath.MatchesRoot("A(Clone)","A") && ExactPath.MatchesRoot("A","A") && !ExactPath.MatchesRoot("A (Clone)","A") && !ExactPath.MatchesRoot("a","A"),"root suffix");
        Require(ExactPath.Resolve(root,"A",_=>9000,(n,i)=>throw new Exception("unexpected"),n=>n.Name,out found)=="sibling_limit","limit");
        try { Resolve(root,"A/../gate",out found); throw new Exception("accepted parent"); } catch (ArgumentException) { }
        return 7;
    }
}
"@
Add-Type -TypeDefinition $code -Language CSharp
[SLRusted.Pb2Observations.ResolverFixture]::Run()
