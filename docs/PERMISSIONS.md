# Ranks and permissions

`perm` in the server console, or in the Remote Admin for who has `ra.PermissionsManagement`. Everything is kept in
`<AppData>/SLForge/permissions.db`, which the servers of all ports share. A change counts at once, also for players who
are on the server, and within about a second on the other ports.

Ranks and members in `config_remoteadmin.txt` are not used. Its other settings are, such as `override_password`, whose
`override_password_role` names a rank of `perm`.

## The first owner

At first there is only `default`, so nobody has the Remote Admin. In the server console:

```text
perm creategroup owner
perm group owner setweight 100
perm group owner setname OWNER
perm group owner permission set ra.* true
perm group owner permission set .* true
perm user 76561198000000000@steam parent set owner
```

## Commands

`<id>` is a user id with its ending, `@steam` or `@discord`, or the number of a player who is on the server. Nicknames
do not work, because anybody can take one.

| Command | What it does |
|---|---|
| `perm user <id> info` | ranks and permissions |
| `perm user <id> permission set <permission> true/false` | gives or refuses |
| `perm user <id> permission unset <permission>` | removes the entry |
| `perm user <id> permission check <permission>` | the answer, and what decides |
| `perm user <id> parent set <rank>` | makes it the only rank |
| `perm user <id> parent add <rank>`, `parent remove <rank>` | several ranks |
| `perm user <id> clear` | removes everything the player has |
| `perm group <rank> ...` | `info`, `permission ...`, `parent add/remove` to inherit, `clear`, `listmembers` |
| `perm group <rank> setname <text>` | the badge in the game, without a text none |
| `perm group <rank> setcolor <color>` | one of the game's colors |
| `perm group <rank> setweight <0-255>` | see below |
| `perm group <rank> sethidden true/false` | hidden until the player shows it |
| `perm creategroup <rank>`, `perm deletegroup <rank>`, `perm listgroups` | ranks |
| `perm search <permission>` | who has it |
| `perm permissions [text]` | those of the Remote Admin, and those plugins have told about |
| `perm log`, `perm log user <id>`, `perm log group <rank>` | changes and refusals |
| `perm verbose on/off` | shows what plugins ask |
| `perm export <name>` | a backup with the log in `SLForge/permissions-backup/<name>.db` |
| `perm export line` | everything but the log as one line, to be copied to another server; only from the server console |
| `perm import <name or line> confirm` | replaces everything with it, only from the server console; what was there is saved first |
| `perm reload` | reads the database again |

The line starts with `perm1:`. Without `confirm` the server only says what is in it, and one that was not copied whole is
refused. It holds user IDs, so do not post it. A Linux terminal takes about 4000 characters at once, a game panel
takes more; `perm export line` says so when it is longer.

The [permission editor](https://dajabitis.github.io/SLRusted-PermEditor/) changes such a line in the browser and gives
the `perm import` command for it. Nothing is sent anywhere. The import replaces everything, also what was changed on
the server after the export.

## What counts

- `myplugin.*` gives one level, such as `myplugin.heal`. `myplugin.*.*` gives up to two, `myplugin.^*` all levels, and
  `.*` everything of plugins.
- The Remote Admin's permissions are `ra.Noclip` and so on, and `ra.*` is all of them. `.*` does not give them.
- The map editor has [permissions of its own](MAP-EDITOR.md#permissions): `ra.map-editor`, or `ra.map-editor.<command>` for a part.
- The player's own entries win over those of ranks. Then the rank with more weight wins, and between equal ones a refusal.
- A rank's own entries win over inherited ones. In one place the more exact entry wins.
- `default` is for players without another rank. It has weight 0 and shows no badge.

## Who may change what

- The weight of a rank decides which one the game shows, and nobody can kick or ban somebody with more weight.
- Nobody can change a rank or a player of their own weight or above, themselves included, nor give such a rank or weight.
- Nobody can give a permission they do not have, in whatever way it would come about.
- `setgroup` follows the same rules. It lasts until the player leaves, and that rank then counts in place of theirs.
- The server console may do everything.
- `pm` still lists groups and members. To change them use `perm`.
