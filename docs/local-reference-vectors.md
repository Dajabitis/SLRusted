> **Historical reference — not current acceptance.** Kept at this path because source code or tooling refers to it. Version-specific claims and measurements apply only to the original recorded run. See [current status](../STATUS.md) and [documentation index](HISTORY.md).

# Local game reference vectors

The game-generated Mirror and authentication vectors are not distributed. The
corresponding tests skip when their local files are absent and fail if a file is
present but invalid. Generate them from your own licensed 14.2.9 installation:

```powershell
$env:SL_MANAGED = 'D:\SteamLibrary\steamapps\common\SCP Secret Laboratory Dedicated Server\SCPSL_Data\Managed'
New-Item -ItemType Directory -Force 'crates/mirror-proto/tests/fixtures' | Out-Null
New-Item -ItemType Directory -Force 'crates/sl-auth/tests/fixtures' | Out-Null
dotnet build -c Release tools/litenet-harness "-p:SlManaged=$env:SL_MANAGED"
dotnet tools/litenet-harness/bin/Release/net10.0/litenet-harness.dll mirror-vectors crates/mirror-proto/tests/fixtures/mirror_vectors.json
dotnet tools/litenet-harness/bin/Release/net10.0/litenet-harness.dll auth-vectors crates/sl-auth/tests/fixtures/game_auth_vectors.json
```

Adjust `SL_MANAGED` to your own installation. Both output files are git-ignored;
keep them local. The harness build and generated outputs require the game's own
assemblies and are not evidence of client acceptance.
