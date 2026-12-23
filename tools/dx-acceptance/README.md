# DX static acceptance check

`check_dx.py` is a read-only, Python 3 standard-library gate over the DX artifacts:

- all nine template folders, their metadata/manifest shapes, required files and placeholder wiring;
- the eleven developer guides and all relative links under `docs/dx`;
- the presence of the CLI, Inspector and analyzer static-check entry points;
- that the standalone analyzers were not added to the production solution.

Run from the repository root:

```powershell
python -I tools/dx-acceptance/check_dx.py
```

It does not run a `.NET` build, restore packages, launch a game/server, or load a
plugin assembly. The separate commands for the executable Python tool tests and
the analyzer static contract check are recorded in `docs/dx/status/BUILD-QUEUE.md`.
