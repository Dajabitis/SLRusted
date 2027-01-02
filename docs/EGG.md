# SLRusted in a game panel

The egg `tools/egg/egg-slrusted.json` is for Pterodactyl, Pelican and Calagopus (PTDL_v2, x86-64).

## Install

1. Download `egg-slrusted.json` from the [releases](https://github.com/Dajabitis/SLRusted/releases) and import it
   in the panel's admin area.
2. Create a server with it. Give it at least 2 GB of memory and 4 GB of disk. The installation gets SLRusted from
   GitHub and the SCP:SL dedicated server from Steam (about 650 MB, without an account), makes `data` from it and
   deletes it again. This takes a few minutes.
3. Press **Start**.

If the installation failed, Start prints `install.log` with the reason.

## Settings in the panel

| Variable | Default | What it does |
|---|---|---|
| `REPO_URL` | `https://github.com/Dajabitis/SLRusted` | The link of the repository SLRusted comes from, for example your own fork. It can be on GitHub, GitLab, Gitea or Forgejo. The server runs what it downloads, so only use a repository you trust. |
| `CHANNEL` | `release` | `release` is the newest version with a number, `nightly` the build of the newest commit, which can have bugs. |
| `AUTO_UPDATE` | off | Gets the newest version of the channel at every start and restart. |
| `USER_UPLOAD` | off | Nothing comes from the repository: upload your own `slrusted.zip` to the main folder and press **Reinstall**. The three above do nothing then. |
| `STEAM_BRANCH` | `public-beta` | The branch of the dedicated server that `data` is made from. |

Another repository has to be public and needs releases with `slrusted.zip` and `slrusted.zip.sha256`; the code alone is
not enough. A fork on GitHub makes them with the workflows below, once Actions are turned on in it. Elsewhere, add them
to a release yourself: `./slrusted.sh package` makes the first in `dist`, and `sha256sum slrusted.zip > slrusted.zip.sha256`
there the second. The channel `nightly` is a prerelease with the tag `nightly`. On GitLab the files are links of the
release with the `direct_asset_path` `/slrusted.zip` and `/slrusted.zip.sha256`, and as it has no prereleases, the newest
release is also what `release` gets.

## Update

Press **Reinstall**, or turn on `AUTO_UPDATE` and restart. `slrusted.toml`, `slforge.toml`, configs, plugins
and maps stay. A `data` folder that is there stays too, also one you have uploaded yourself. **Reinstall** makes it anew
only when a file is missing, the package is for another build of the game, or the package reads more from the game than
the folder has. If that last one fails, the old folder stays.

`data/world/version.json` holds the version of the folder. Keep it when you upload `data` yourself: without it the folder
counts as an old one. The server warns at start when its `data` is too old.

`AUTO_UPDATE` never keeps the server from starting:

- When the repository cannot be reached, the installed version starts.
- When a new version ends before "Server started", the next start goes back to the one before and waits for a newer one.
- A version that reads more from the game is installed and runs with the old `data`. Press **Reinstall** to get the rest.
- A version for another build of the game, or one that needs a file `data` does not have, is not installed; the console says to press **Reinstall**.

A package supports one build of the game. When Steam already gives a newer one, the installation stops
and says so; it needs a package made for that build. `VERSION` and `BUILD` in
`tools/asset-extract/make_data.py` name it.

## Without a panel

`slrusted.zip` also runs on a Linux computer or server (x86-64) by itself. It needs `curl`, `unzip` and Python. Unpack it
into an empty folder, and there:

```sh
bash install.sh
SERVER_PORT=7777 bash start.sh
```

The first command is needed once and after an update. It downloads the SCP:SL dedicated server from Steam, makes `data`
and deletes the download again, in about three minutes. A `data` folder you already have can be put there before, and
then nothing is downloaded. On Debian and Ubuntu it installs Python's `venv` when that is missing, which needs root.

The server listens on all addresses of the computer. `quit` in its console stops it. To update, unpack the new
`slrusted.zip` over the old files and run `install.sh` again. Settings and plugins stay, and `data` unless it is too old.

## Releases on GitHub

A release has `slrusted.zip` for game panels, `egg-slrusted.json`, and `slrusted-windows.zip` with only the server
program for Windows: no `data` and nothing for plugins. `./slrusted.sh package --windows` makes that one. The egg
reads `slrusted.zip.sha256` to see whether there is a newer version and whether the download is whole.

- **Nightly:** after every commit on `dev` that has passed `Check`, `nightly.yml` replaces the files of the
  prerelease `nightly`. Commits that change only `.md` files make no new one.
- **With a number:** Actions, **Release**, **Run workflow**, then the version in `VERSION`. It checks and packages
  the newest commit of `dev`, and only then makes the tag and the release. Its text is what is new in
  `CHANGELOG.md` since the last release, below the text you can add; the first release needs one. Afterwards the
  headings in `CHANGELOG.md` get the version in a commit on `dev`, so pull it.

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

## Files

`.config` is a hidden folder; it was called `AppData` before, and an update renames it.

- `slrusted.toml`: the server's own settings, such as `slots` and `tickrate`. The panel sets the port.
- `.config/config/<port>/config_gameplay.txt`: `server_name` and the game's other settings.
- `.config/LabAPI/plugins/<port>` and `.config/LabAPI/dependencies/<port>`: LabAPI plugins.
- `.config/SLForge/plugins/<port>`: SLForge plugins. `start.sh` puts the LabAPI bridge there.
