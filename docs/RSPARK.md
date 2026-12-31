# rspark

Shows what the server is busy with and which plugin takes how much of it. The idea is that of
[spark by lucko](https://spark.lucko.me/) for Minecraft. The code is not, and problems with this one do not belong there.

| Command | Shows |
|---|---|
| `rspark tps` | TPS and how long a tick takes, for the last 10 seconds, minute and 5 minutes |
| `rspark health` | CPU, memory, players and objects |
| `rspark plugins` | How long each plugin takes, in the last minute |
| `rspark profiler start [seconds]` | Records for a report, for an hour at most |
| `rspark profiler stop` / `cancel` | Ends it with or without a report |

`profiler` is another name for `rspark`, so `profiler tps` works too. `profiler start`, `profiler stop` and
`profiler cancel` do not need the word twice.

They work in the server console and, for those with the permission `ra.rspark`, in the Remote Admin.

A report is one HTML file in `<app folder>/rspark`. It opens in any browser, is sent nowhere, and has no names, ids or
addresses of players in it.

It has a chart of the tick time, where that time went, and the slowest ticks. Rows with an arrow open: Plugins to those of
LabAPI and of SLForge, Network to receiving and sending, and each plugin to its methods, such as `EventHandlers.OnChangedRole()`, with how often each ran and
how long it took. The longest call is marked from 2 ms on, and in red from 5 ms on. Words with dots under them say what they
mean when the pointer is on them.

## What is measured

- **Tick time** is what the server was busy for, without the waiting between two ticks. At 60 TPS it may be 16.7 ms.
- **Plugins** are those of SLForge and those of LabAPI, each for itself: events, commands, coroutines, components and
  turning them on. What a plugin causes in another one counts for the other one. A lambda has the name of the method that
  it is written in.
- **other** in a plugin of SLForge is what it took besides its methods, such as making the event that they get.
- **LabAPI bridge** is what the bridge itself does for the LabAPI plugins. Code that is not seen as a plugin's own is in
  it too, such as what goes on after an `await`. What a Harmony patch does counts for whoever called the patched method.
- **Network** is **receiving**, with new connections, and **sending**, with making what the players get, such as where
  everyone is. What the server does with what it received is in **Messages from players**.
- **Idle:** with nobody on, the server makes about one tick a second on purpose. The report says so, leaves that time out
  of the TPS, and counts each pass of the server's loop as a tick.
- **Game** is not split further.

## Turning it off

```toml
[rspark]
enabled = false
```

in `slrusted.toml`, with a restart.
