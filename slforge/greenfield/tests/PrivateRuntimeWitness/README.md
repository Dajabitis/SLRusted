# Private runtime witness (FDD, no global install required)

This manual fixture-free probe does not start a game server or need any game data.
It is intentionally separate from PB2 Full Parity acceptance.

Use the official single-version runtime distribution matching the platform and
runtimeconfig (initial diagnostic: .NET 8.0.34). Verify the runtime archive's
publisher SHA-512 before extraction; do not copy a mixed global installation or
assume NuGet runtime files are a complete runtime root. Preserve notices.

1. Build PrivateRuntimeWitness.csproj for Release with an installed .NET SDK.
   It is a framework-dependent component, not a self-contained app.
2. Build the slforge-host Cargo example private_runtime_witness with --locked
   and --jobs 2.
3. In a fresh process run the example with absolute paths: trusted official
   nethost.dll/libnethost.so, the built PrivateRuntimeWitness.dll, then the
   extracted version-pinned dotnet root.
4. Require exit 0. Check runtime.version, runtime.directory, runtime.fx_deps,
   and all three actual process module paths (hostfxr, hostpolicy, coreclr).
   Same-root rebind must succeed; a different/default profile bind must fail.
5. In another fresh process give a NEW nonexistent absolute root, while the
   global runtime remains installed. Require nonzero exit, an explicit private
   root diagnostic, and no managed PASS or runtime.module lines. Never mutate
   global runtime or environment settings.

The installed-runtime FDD configuration remains the default. To use the private
root in a server installation, set `slforge.dotnet_root` in the legacy server
TOML (relative to the server's working directory), or `dotnet_root` in the
AppData SLForge configuration (relative to the SLForge directory). An absolute
path is also accepted. Existing legacy explicit keys retain precedence.
The runtime selection is process-wide. The normal host still requires explicit
trusted nethost and host assembly paths, and an invalid private root prevents
managed host startup rather than silently falling back.

No support claim for production .NET 8 (out of support); qualification of a
supported .NET LTS must remain separate from this layout proof.
