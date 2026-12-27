# Commands

> **Evidence.** IMPLEMENTED API read from
> [`Commands.cs`](../../slforge/SLForge.SDK/Plugin/Commands.cs) and
> [`AdminCommands.cs`](../../slforge/SLForge.SDK/Plugin/AdminCommands.cs).
> Permission checks are performed by the host before dispatch. This guide is
> STATIC VERIFIED, not RUNTIME VERIFIED.

Commands are registered on the plugin instance and die with its generation:

```csharp
using SLForge.SDK.Plugin;

public override void OnEnabled()
{
    Commands.RegisterAdmin(
        "example-admin-hello",
        AdminPermission.Broadcasting,
        ctx => $"Hello, {ctx.Args.Count} argument(s).");
}
```

`AdminPermission.Broadcasting` is a built-in Remote Admin permission. The host
checks it on every command surface before calling the handler.

## Registration choices

| API | Handler | Permission |
|---|---|---|
| `Commands.Register(name, handler, permission = null)` | Immediate, returns `string?` | Built-in name or custom string; `null` = public |
| `Commands.Register(name, aliases, handler, permission = null)` | Immediate | Same |
| `Commands.RegisterQueued(name, handler, permission)` | Owner-queued callback | Built-in names only |
| `Commands.RegisterQueued(name, aliases, handler, permission)` | Owner-queued callback | Built-in names only |
| `Commands.RegisterAdmin(name, permission, handler, params aliases)` | Immediate | Required `AdminPermission` |
| `Commands.RegisterQueuedAdmin(name, permission, handler, params aliases)` | Owner-queued callback | Required `AdminPermission` |
| `Commands.RegisterPublic(name, handler, params aliases)` | Immediate | None (explicitly public) |
| `Commands.RegisterPublicQueued(name, handler, params aliases)` | Owner-queued callback | None |

Prefer `RegisterAdmin`/`RegisterPublic` (and their queued forms) so the access
intent is explicit. The built-in permission values are static members of
`AdminPermission` and accept a built-in name through `TryParse`; see
[`AdminCommands.cs`](../../slforge/SLForge.SDK/Plugin/AdminCommands.cs) for the
full list. An arbitrary custom permission name is accepted only by the
string-permission `Register` family; the admin helpers require a
built-in `AdminPermission`. Groups get custom permissions in
[`permissions.json`](../../slforge/README.md#permissions).

A permission check is done before dispatch. A sender without the required grant
gets no handler call — including a client-console sender. The effective sender
mask is exposed as `ctx.Permissions`; the server console carries all bits.

## Names and surfaces

- Names are matched case-insensitively using invariant lowercasing. They must be
  a single token of at most 64 characters with no whitespace or control
  characters, and must not start with `/`, `!`, `@` or `$`.
- The same name cannot be registered twice by one plugin (that throws). Across
  plugins, the first loaded plugin claiming a name wins.
- Built-in server commands always win. A plugin command runs only for a name the
  server does not already have.
- Surfaces are the server console, Remote Admin, query and client console. Server
  console does not take a leading `/`; Remote Admin and client console use the
  bare name too.
- Aliases follow the same validation. The returned `IDisposable` unregisters the
  whole registration early; unload/reload removes it automatically.

## The invocation context

`PluginCommandContext` is immutable to the handler and provides:

- `Name` — the command name as typed (the matched name/alias);
- `Args` — an immutable copy split by the server's query splitter;
- `SenderKind` — `ServerConsole`, `RemoteAdmin`, `Query` or `ClientConsole`;
- `ConnectionId`, `PlayerIncarnation` — set for player senders; console/query
  contexts have no player identity;
- `Permissions` — the sender's effective permission mask.

Resolving the sender depends on where the handler runs:

- **Immediate handler:** cannot use the live gameplay API. Return a response
  string (printed to the sender) or `null` for no output. Use it to validate
  arguments and either answer from copied data or admit work with
  `TryPostToOwner`/`RunOnServerAsync`.
- **Queued handler:** runs later in the plugin owner queue. It can use only the
  capabilities the active host offers:
  - `TryGetPlayer(out Player)` / `GetPlayer()` resolve a live sender in the
    **Named** host. They return `false`/throw when the sender is stale or gone.
  - `TryGetScopedSenderIdentity(out PlayerIdentity)` copies the sender identity
    in the **Greenfield** host. It is not a live object and returns `false` for a
    non-player, stale incarnation or unsupported resolver.
  - Both paths re-check the captured incarnation, so a reused connection/slot
    cannot silently redirect the action.

The queued registration returns the literal acknowledgement `"Queued."`; it does
not mean the handler has run. If the queue is full or the generation stopped, the
registration's handler wrapper answers that the queue is unavailable instead.
See [Scheduling](Scheduling.md) and [Thread Safety](Thread-Safety.md).

## Queued pattern

```csharp
Commands.RegisterQueuedAdmin(
    "notify",
    AdminPermission.Broadcasting,
    ctx =>
    {
        // Runs on the owner queue, not inline. The context is a copy.
        var message = string.Join(' ', ctx.Args);
        if (message.Length == 0) return;

        // Greenfield: work from a copied identity, not a live player handle.
        if (!ctx.TryGetScopedSenderIdentity(out var sender)) return;
        // ... perform the owner-safe action here ...
    },
    "announce");
```

Validate against `ctx.Args` before queueing when the answer should be immediate;
queue only work that must touch live state on the owner thread. Do not block an
immediate handler waiting for queued work.

## Common pitfalls

- Registering a command for a name that already exists as a built-in — your
  handler will not run.
- Treating `"Queued."` as proof of execution or of permission beyond the
  pre-dispatch grant.
- Storing a `Player` across a queued callback instead of re-resolving identity.
- Expecting `TryGetPlayer` to work on Greenfield, or expecting
  `TryGetScopedSenderIdentity` to yield a mutable live player.
- Using a custom permission with a queued registration. Queued registrations
  accept built-in permission names only.
- Relying on `Commands.Register` without a permission as "admin-only"; a missing
  permission means public, including client console. Use `RegisterAdmin` or
  `RegisterPublic` deliberately.

## Related

- [Events](Events.md) — callback lifetime and owner-thread rules also apply here.
- [Thread Safety](Thread-Safety.md) — queued work and sender resolution.
- [Migration from EXILED](Migration-EXILED.md) and
  [Migration from LabAPI](Migration-LabAPI.md) — command attribute mapping.
