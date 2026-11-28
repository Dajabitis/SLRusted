# Local DLL inventory

The metadata-only utility does not load or execute assemblies. Build it with
`dotnet build tools/slforge-inventory/SLForge.Inventory.csproj`, then run:

```powershell
dotnet tools/slforge-inventory/bin/Debug/net8.0/SLForge.Inventory.dll <dll-directory> <local-output.json>
```

It records file paths, hashes, PE machine, CLI flags and metadata, framework attribute,
assembly identity, and reference identities. Missing framework attributes are unknown, not
evidence of a particular runtime. IL-only metadata does not prove that a plugin works outside
Unity or that its native dependencies exist. Dependency resolution and API signature analysis
are not yet implemented. Game-derived inventories belong in ignored local storage and must
not be committed. The original files are read only.
