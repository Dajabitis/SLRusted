# Isolated dependency for the no-socket witness resource guard

The Windows and WSL witness guard uses `psutil` for physical memory/process
observations. The Linux x86_64 lock records the official CPython abi3 wheel
verified on CPython 3.14, glibc 2.43. Fetch only the exact wheel from the official
[PyPI release metadata](https://pypi.org/pypi/psutil/7.2.2/json), with the hash in
`requirements-witness-linux-x86_64.txt`:

`psutil-7.2.2-cp36-abi3-manylinux2010_x86_64.manylinux_2_12_x86_64.manylinux_2_28_x86_64.whl`

When `venv` and `pip` are available, use an isolated environment and the local
verified wheelhouse (no global package installation):

```sh
python3 -m venv "$venv"
"$venv/bin/python" -I -m pip install --no-index --find-links "$wheelhouse" \
  --require-hashes -r slforge/greenfield/tests/requirements-witness-linux-x86_64.txt
"$venv/bin/python" -I -B -c 'import sys, psutil; print(sys.prefix,psutil.__version__,psutil.__file__)'
```

If `pip`/`ensurepip` are unavailable, use `venv --without-pip` and a verified local
wheel installer; require the full wheel SHA-256, canonical regular members and
all `RECORD` hashes/sizes, installing only the package and its distribution
metadata into that environment's canonical site-packages. Do not copy native
Windows extensions into Linux, install globally, or use unverified archive
extraction. Verify the isolated import path before use.

Run the existing assigned witness scorer with that environment's Python:
`"$venv/bin/python" -I -B slforge/tests/CustomEffectPostWitness/verify_installed.py`
with its required exact test binary, host, nethost, fixture, data, manifest and
new output arguments. Keep the existing source/data pin checks and all three
arms. The WSL guard additionally requires real canonical Windows C/D mounts and
read-only Windows host resource sampling; a missing dependency or failed guard
means BLOCKED, never a guest-only fallback or disabled resource check. The
separate host resource/sole-slot admission remains mandatory. This local
no-socket route proof is not private-CoreCLR or Full Parity acceptance.