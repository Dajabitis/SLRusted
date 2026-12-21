# RoundHooksPlugin

A small SLForge C# example using the existing round and player events. It counts
deaths observed since enable or the most recent round start. `rounddeaths`
reports that counter without accessing live game state. The first count after a
mid-round load is not the round's total.

The typed `RoundStarted` subscription resets the counter, logs the round start and
posts one owner-thread action for the welcome broadcast. That action resolves the **current**
roster when it runs, without retaining a player handle or assuming it still has the event's
recipients. Callbacks that
use only event data need no live player lookup. Never block waiting for the
owner queue. A scheduled `RunEvery` callback runs on the owner thread; the wait
does not. `OnDisabled` disposes all four registrations. On unload the host also
stops pending owner work and cancels that plugin generation's timer.

## Compile only

With the .NET 8 SDK, from the repository root:

```powershell
dotnet build slforge/examples/RoundHooksPlugin/RoundHooksPlugin.csproj -c Release --nologo
```

With a prepared restore and no network, use the same command with `--no-restore`.
A successful build produces
`slforge/examples/RoundHooksPlugin/bin/Release/net8.0/RoundHooksPlugin.dll`. The
plugin's manifest is the adjacent source file `plugin.json`. The project has
one project reference to the repository SDK, and needs no game assets or running
server to compile. Compilation alone does not exercise owner scheduling,
event dispatch, or unload.

## Optional local runtime acceptance

Use an already approved, isolated **Named** instance. This example's queued
broadcast uses the live player API; Greenfield's copied roster does not provide
that capability. Stage the built `RoundHooksPlugin.dll` with the source
`plugin.json` (`apiVersion: 2`) in a dedicated example
directory. Use the host's matching SDK; do not copy the SDK DLL into the plugin
directory. Load the directory with `slforge load <directory>`; the manifest ID
is `example.roundhooks`.

1. At round start, expect one counter-reset log, then one broadcast in a later
   owner phase for each living player.
2. After one player death, `rounddeaths` reports 1. The next round resets it.
3. `slforge reload example.roundhooks` should not double the callbacks. After
   `slforge unload example.roundhooks`, the command, logs and broadcasts from
   this plugin no longer appear during a new round; wait beyond one timer
   interval to check that no periodic log remains.

These are acceptance steps, not recorded runtime results.
