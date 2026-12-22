namespace MixedDependency;

public static class VersionMarker
{
    public static string FullIdentityWitness() => typeof(VersionMarker).Assembly.GetName().FullName;
}
