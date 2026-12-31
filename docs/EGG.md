# SLRusted in a game panel

The egg `tools/egg/egg-slrusted.json` is for Pterodactyl, Pelican and Calagopus (PTDL_v2, x86-64).

## Make the package

```sh
./slrusted.sh package
```

writes `dist/slrusted.zip` and `dist/egg-slrusted.json`. It needs `zig`, `cargo-zigbuild`, the .NET 10
SDK, Python and `zip`. The packaged server runs with glibc 2.36 or later. Nothing from the game is in the ZIP.
`LICENSE-NOTICE.txt` in it says which license is for what and where the source of the build is.
`THIRD-PARTY-NOTICES.txt` has the licenses of the libraries; `tools/egg/notices.py` collects them.

The package brings its own .NET 10, Microsoft's portable one, so the server also runs in an image without
.NET. `dotnet_root` in `.config/SLForge/slforge.toml` selects it; an update adds the line to older files.
With `# ` before it, the image's own .NET is used.

## Install

1. Import `egg-slrusted.json` in the panel's admin area and create a server with it. Give it at least
   2 GB of memory and 4 GB of disk. The first installation only says that the package is missing.
2. Upload `slrusted.zip` to the main folder of the server.
3. Press **Reinstall**. It downloads the SCP:SL dedicated server from Steam (about 650 MB, without an
   account), makes `data` from it and deletes it again. This takes a few minutes.
4. Press **Start**.

If the installation failed, Start prints `install.log` with the reason.

## Update

Upload the new `slrusted.zip` and press **Reinstall**. `slrusted.toml`, `slforge.toml`, configs, plugins
and maps stay. A `data` folder that is there stays too, also one you have uploaded yourself. It is made anew only
when a file is missing or the package is for another build of the game.

A newer package can read more from the game; `install.log` says so. To get that, delete the `data` folder before the
Reinstall.

A package supports one build of the game. When Steam already gives a newer one, the installation stops
and says so; it needs a package made for that build. `VERSION` and `BUILD` in
`tools/asset-extract/make_data.py` name it.

## Files

`.config` is a hidden folder; it was called `AppData` before, and an update renames it.

- `slrusted.toml`: the server's own settings, such as `slots` and `tickrate`. The panel sets the port.
- `.config/config/<port>/config_gameplay.txt`: `server_name` and the game's other settings.
- `.config/LabAPI/plugins/<port>` and `.config/LabAPI/dependencies/<port>`: LabAPI plugins.
- `.config/SLForge/plugins/<port>`: SLForge plugins. `start.sh` puts the LabAPI bridge there.
