# SLRusted

A dedicated server for SCP: Secret Laboratory, written in Rust. Players join with the normal game.

This is a fork of [klo344343/SLRusted](https://github.com/klo344343/SLRusted) with the things I want in it.
It is unofficial, not affiliated with Northwood Studios, and contains no game files.

**Game version:** `15.0.0-public-beta-2-78f82a89`

## What this fork adds

> [!WARNING]
> My additions in this fork are vibe-coded: AI writes the code. It gets checked, but there can be bugs.

- **LabAPI plugins:** simple ones run, with Harmony patches too. Bigger ones may still miss something.
- **SLForge:** more events and functions for plugins, plugins from ZIP files, permissions shared with LabAPI.
- **Map editor:** built into the server and compatible with ProjectMER, with a Tool Gun and OBJ import.
- **Ranks and permissions:** the `perm` command, like [LuckPerms](https://luckperms.net/). It replaces the ranks from `config_remoteadmin.txt`. They can also be changed [in the browser](https://dajabitis.github.io/SLRusted-PermEditor/).
- **Profiler:** the `rspark` command shows TPS and what slows the server down, down to the methods of each plugin, and makes an HTML report. Like [spark](https://spark.lucko.me/) for Minecraft.
- **Game panels:** an egg for Pterodactyl, Pelican and Calagopus.
- **Fixes:** bugs found while playing and testing.

## Download

Ready packages are in the [releases](https://github.com/Dajabitis/SLRusted/releases):

- **Game panel:** import `egg-slrusted.json`. It downloads and installs the rest. [How to use it](docs/EGG.md)
- **Linux:** `slrusted.zip`, with plugins. Unpack it into an empty folder, run `bash install.sh` once, then
  `SERVER_PORT=7777 bash start.sh`. [More](docs/EGG.md#without-a-panel)
- **Windows:** `slrusted-windows.zip` has only the server program, without plugins. You make the `data` folder yourself.

`Nightly` there is the newest build and can have bugs.

## Build it yourself

You need [Rust](https://rustup.rs), `cargo install rust-script` and a `data` folder made from your own copy of
the game. [How to make it](docs/OPERATIONS.md#2-private-data-generation) For plugins you also need the [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0).

- Linux: `./slrusted.sh`
- Windows: `slrusted.bat`

This builds the server and starts it. `./slrusted.sh help` shows the rest.

## Fixes from the original

They come from its [`beta`](https://github.com/klo344343/SLRusted/tree/beta) branch, not from `main`. The last ones
were taken on 1 January 2027, up to [`8f2635a2`](https://github.com/klo344343/SLRusted/commit/8f2635a2fe3b7fd46ef43ebcb2b7e443fe3e9438).

## Documentation

| Guide | Purpose |
| --- | --- |
| [Game data](docs/OPERATIONS.md#2-private-data-generation) | Making the `data` folder from your copy of the game |
| [Configuration](docs/OPERATIONS.md#3-local-startup-and-configuration) | Starting the server and its settings |
| [Game panels](docs/EGG.md) | Installing and updating with the egg |
| [Ranks and permissions](docs/PERMISSIONS.md) | The `perm` command |
| [Map editor](docs/MAP-EDITOR.md) | Maps, schematics, the Tool Gun and OBJ import |
| [Custom worlds](docs/CUSTOM-WORLD.md) | Building a world without the facility |
| [Profiler](docs/RSPARK.md) | Finding what slows the server down |
| [LabAPI plugins](slforge/labapi/README.md) | Installing them and what works |
| [SLForge](slforge/README.md) | First steps with SLForge plugins |
| [SLForge plugin guides](docs/dx/README.md) | Events, commands, configuration, packaging and moving from LabAPI or EXILED |
| [Architecture](docs/ARCHITECTURE.md) | How the code is laid out |
| [Operations](docs/OPERATIONS.md) | Building, testing and packaging in detail |
| [Contributing](CONTRIBUTING.md) | Reporting bugs and changing the code |
| [Security](SECURITY.md) | Reporting security problems in private |
| [Changelog](CHANGELOG.md) | What has changed |
| [Archive](docs/archive/README.md) | Old reports and plans |

## License

| Part | License |
| --- | --- |
| The server | [GPL-3.0](LICENSE), with an [exception for plugins](PLUGIN-EXCEPTION.md) |
| [SLForge SDK](docs/SLFORGE-SDK-LICENSE.md), plugin templates and the [LabAPI bridge](slforge/labapi/LICENSE) | MIT |
| Your plugins | Any you like |

You may run and change the server without publishing anything. Who gives it to others, changed or not, has to give them
the source too. SCP: Secret Laboratory belongs to Northwood Studios, and nothing of it is in this repository.
