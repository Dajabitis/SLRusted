# Install SLRusted Alpha

Use the archive for your x86_64 operating system. Verify its SHA-256 against
`SHA256SUMS.txt` and compare the binary's `--version` with
`release-manifest.json`. The server binary does not require Cargo or Rust.
Run as a regular user. Keep the installation, configuration and game data private.

On first launch the server prepares the [dedicated server configuration](vanilla-configuration.md)
and [SLForge layout](slforge-installation.md) under its application data root.
The launch scripts select portable `AppData`. The supplied TOML keeps the
server offline and bound to IPv4 loopback.

## Generate private 14.2.9 data

Use the source checkout corresponding to the manifest and locate
`SCPSL_Data` in a legally installed SCP:SL Dedicated Server **14.2.9**.
The current Steam version may differ. The extraction tools need the .NET
8 SDK, Python, UnityPy and TypeTreeGeneratorAPI. From the source root on
Windows:

```powershell
$slData = 'C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server/SCPSL_Data'
dotnet run -c Release --project tools/schema-extract -- "$slData/Managed" data/schema/schema.json
python -I -m venv tools/asset-extract/.venv
$assetPython = './tools/asset-extract/.venv/Scripts/python.exe'
& $assetPython -I -m pip install UnityPy TypeTreeGeneratorAPI
& $assetPython -I tools/asset-extract/extract.py $slData data/world
foreach ($extractSet in 'lockers', 'seasonal', 'chopper', 'colliders') {
    & $assetPython -I tools/asset-extract/extract.py $slData data/world $extractSet
}
```

Copy the locally generated `data/schema` and `data/world` folders into
the extracted archive, preserving case. The same files work on Linux after a
private transfer. They carry the map, waypoints, colliders, prefabs, roles,
items, firearm and grenade data, sound and locomotion parameters. Additional
Oracle captures such as `hitbox_poses.json` are optional for startup and
provide additional gameplay data for private QA. Keep game assemblies,
extracted data, cached keys and captures out of shared repositories and CI.
See the source README for optional extraction and private asset validation.

On Ubuntu 24.04 with the .NET 8 SDK and Python 3.12, you can also extract
locally. Set `SL_DATA` to the path of your own 14.2.9 `SCPSL_Data` directory:

```sh
dotnet run -c Release --project tools/schema-extract -- "$SL_DATA/Managed" data/schema/schema.json
python3 -I -m venv tools/asset-extract/.venv
asset_python=tools/asset-extract/.venv/bin/python
"$asset_python" -I -m pip install UnityPy==1.25.4 TypeTreeGeneratorAPI==0.0.10
"$asset_python" -I tools/asset-extract/extract.py "$SL_DATA" data/world
for target in lockers seasonal chopper colliders; do
    "$asset_python" -I tools/asset-extract/extract.py "$SL_DATA" data/world "$target"
done
```

## Windows x86_64

Extract the ZIP to a directory writable by your account. From that directory:

```powershell
Copy-Item slrusted.example.toml slrusted.toml
.\slrusted.exe --version
.\start-server.cmd
```

Use Direct Connect from an offline 14.2.9 client to `127.0.0.1:7777`.
Type `quit` in the server console to stop the server. If Windows reports a
missing MSVC runtime DLL, install the x64 Microsoft Visual C++ Redistributable.

## Linux x86_64

The GNU build on Ubuntu 24.04.5 uses glibc symbols through `GLIBC_2.35`
and the system GCC runtime (`libgcc_s.so.1`). The glibc symbol floor is a
loader requirement. Use the validated platform versions in the release report.
Run `ldd slrusted` if the loader reports a missing dependency. The Alpha's
disabled SLForge host requires no .NET runtime.

```sh
tar -xzf SLRusted-v0.1.0-alpha.1-linux-x86_64.tar.gz
cd SLRusted-v0.1.0-alpha.1-linux-x86_64
cp slrusted.example.toml slrusted.toml
./slrusted --version
./start-server.sh
```

The archive preserves executable permissions. Start it as your regular user.
Type `quit` in the console, press Ctrl+C or send SIGTERM for graceful
shutdown. Use the same offline Direct Connect address as on Windows.

For an optional systemd installation, create a dedicated `slrusted` system
user and group, make the extracted server and data readable under
`/opt/slrusted`, copy the configuration to `/etc/slrusted/slrusted.toml`, and
place the supplied unit under `/etc/systemd/system`. Set config permissions
so the service account can read it. systemd creates the writable
`/var/lib/slrusted` state directory. After an administrator runs
`systemctl daemon-reload`, use `systemctl start slrusted` and inspect
`journalctl -u slrusted`. `systemctl stop slrusted` sends SIGTERM.

## Configuration and connectivity

Change `[network].port` in `slrusted.toml` to choose another UDP port.
The launchers and service explicitly select offline mode and IPv4 loopback.
Keep `[central_server].listing` and `refresh_keys` disabled. Use one
`AppData` directory per instance for gameplay configuration, bans and
Remote Admin. See the source README and `docs/server-operations.md` for the
server's config precedence and operational settings. Use the
[QA checklist](alpha-qa.md) when reporting client behavior.
