# SLRusted

A dedicated server for SCP: Secret Laboratory, written in Rust. Players join with the normal game.

This is a fork of [klo344343/SLRusted](https://github.com/klo344343/SLRusted) with the things I want in it.
It is unofficial, not affiliated with Northwood Studios, and contains no game files.

**Game version:** `15.0.0-public-beta-2-78f82a89`

## What this fork adds

> [!WARNING]
> My additions in this fork are vibe-coded: AI writes the code. It gets checked, but there can be bugs.

- **LabAPI plugins:** simple ones run, with Harmony patches too. Bigger ones may still miss something. [What works](slforge/labapi/README.md)
- **SLForge:** more events and functions for plugins, plugins from ZIP files, permissions shared with LabAPI. [Guide](slforge/README.md)
- **Map editor:** built into the server and compatible with ProjectMER, with a Tool Gun and OBJ import. [Guide](docs/MAP-EDITOR.md)
- **Ranks and permissions:** the `perm` command, like [LuckPerms](https://luckperms.net/). It replaces the ranks from `config_remoteadmin.txt`. [Commands](docs/PERMISSIONS.md)
- **Profiler:** the `rspark` command shows TPS and what slows the server down, down to the methods of each plugin, and makes an HTML report. Like [spark](https://spark.lucko.me/) for Minecraft. [Guide](docs/RSPARK.md)
- **Game panels:** an egg for Pterodactyl, Pelican and Calagopus. [Guide](docs/EGG.md)
- **Fixes:** bugs found while playing and testing. [Changes](CHANGELOG.md)

## Start

You need [Rust](https://rustup.rs), `cargo install rust-script` and a `data` folder made from your own copy of
the game. [How to make it](docs/OPERATIONS.md) For plugins you also need the [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0).

- Linux: `./slrusted.sh`
- Windows: `slrusted.bat`

This builds the server and starts it. `./slrusted.sh help` shows the rest.

## Fixes from the original

They come from its [`beta`](https://github.com/klo344343/SLRusted/tree/beta) branch, not from `main`. The last ones
were taken on 31 December 2026, up to [`a0d90a28`](https://github.com/klo344343/SLRusted/commit/a0d90a281a177272ec4a54e7041d18754a06cfe1).
