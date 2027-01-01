# Contributing

Bug reports, ideas and pull requests are welcome.

## Reporting

Pick a form under [New issue](https://github.com/Dajabitis/SLRusted/issues/new/choose). The version line from the
console and the steps that lead to the bug help the most. What could be used against a server goes to a
[private report](SECURITY.md).

A bug that the [original](https://github.com/klo344343/SLRusted) has too can be reported here as well.

## Changing the code

1. Fork the repository and make a branch from `dev`.
2. Build and start the server with `./slrusted.sh`, or `slrusted.bat` on Windows. [What you need](README.md#build-it-yourself)
3. Make one change per pull request. For something big, open an issue first, so that no work is wasted.
4. Open the pull request against `dev`.

[Architecture](docs/ARCHITECTURE.md) shows where things are.

### What matters

- **Like the game.** When the game does something in a certain way, the server does it too. Look at how the installed
  dedicated server of the supported version behaves, and take values from the game data, not from a guess.
- **Your own code.** Describe what the game does and write it yourself. Do not paste decompiled code.
- **Do not trust the client.** Check lengths, ranges and owners of everything a player sends. A bad packet must never
  stop the server.
- **A fix comes with a test** that fails without it.
- **AI is fine.** Most of this fork is written with it. Read and test what it made before you send it.

### Checks

GitHub runs Clippy and the tests that need no game files. To run the same for the crate you changed:

```sh
cargo clippy --locked -p sl-game --all-targets -- -D warnings
cargo test --locked -p sl-game
```

Some tests need the `data` folder or other files that are not in the repository, and fail or are skipped without them. Say
in the pull request which ones you could not run.

Format only the files you changed, not the whole project with `cargo fmt --all`. Otherwise fixes from the original
are hard to take over:

```sh
rustfmt --edition 2024 --config skip_children=true path/to/file.rs
```

### License

What you send is under the license of the part you change: [GPL-3.0](LICENSE) with the
[exception for plugins](PLUGIN-EXCEPTION.md) for the server, MIT for the SLForge SDK, the plugin templates and the LabAPI
bridge. Send only what you may give away like that.

### Never commit

- Game files, decompiled code or the `data` folder
- `.config`, logs, keys, tokens, IP addresses and user IDs
- Plugins or libraries of others without their permission
