# Security

## Reporting

**Do not open a public issue.** Use a [private report](https://github.com/Dajabitis/SLRusted/security/advisories/new):
only you and the maintainer see it. You can find it later under **Security**, **Report a vulnerability**.

Write what someone can do with it, how to repeat it, and the version line from the console. A short description is
enough to start. Remove tokens and other people's data.

Report for example:

- a packet or a player that stops or freezes the server
- getting in with somebody else's account, or past a ban, the whitelist or the login
- Remote Admin or console commands without the permission for them
- reading or writing files of the server from outside
- a cheat that the server could refuse but lets through

Something that is wrong but gives nobody an advantage is an ordinary [bug](https://github.com/Dajabitis/SLRusted/issues/new/choose).

If the [original](https://github.com/klo344343/SLRusted) has the problem too, it is passed on to its author in private.
Please keep it to yourself until there is a fix.

This is a hobby project, so there is no promised time for an answer.

## Supported versions

Only the newest state of `dev` gets fixes. Update first and check whether the problem is still there.

## Trying things out

Test only on your own server, never on servers of others or on those of Northwood.

## For server owners

- **Plugins can do everything the server can.** Install only those you trust.
- Keep `verkey.txt`, tokens and webhook links to yourself, and look through a log before you post it.
- Do not run the server as root or administrator.
- Give away Remote Admin permissions one by one. `perm log` shows who changed what. [Permissions](docs/PERMISSIONS.md)
- `online = false` turns the login off, so anyone can take any name. Use it only for tests.
