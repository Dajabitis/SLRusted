"""Read installed stock open stdout + independent C# witness. Does not launch anything."""
import argparse
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--stdout", type=Path, required=True)
p.add_argument("--witness", type=Path, required=True)
p.add_argument("--exit", type=int, required=True)
p.add_argument("--expected", choices=("active", "idle"), required=True)
p.add_argument("--backend", choices=("named", "green", "off", "old-off", "old-requested"), default="named")
p.add_argument("--stderr", type=Path)
a = p.parse_args()
active = a.expected == "active" and a.backend in {"named", "green"}
prefix = "CONNECTION_OPENED_PHASE "
stdout = a.stdout.read_text(encoding="utf-8-sig").splitlines()
libtest_prefix = "test slforge::tests::public_api::connection_opened_named_boot::installed_connection_opened_named_control ... "
stdout = [line.removeprefix(libtest_prefix) for line in stdout]
expected = [
    "zero;;0", f"first-open;41;{int(active)}", "duplicate;;0", "capacity;;0",
    "veto;;0", "close;;0", f"reuse-open;41;{int(active)}", "post-stop-open;46;0",
]
trace = ["enable"] + (["typed:41", "virtual:41"] * 2 if active else []) + ["disable"]
if a.backend == "old-requested":
    raw = "\n".join(stdout) + ("\n" + a.stderr.read_text(encoding="utf-8") if a.stderr else "")
    if (a.exit != 0 or "test result: ok. 1 passed;" not in raw
            or raw.count("CONNECTION_OPENED_OLD_REFUSED_AND_RETIRED") != 1
            or "private Greenfield connection state post requested but its full event prefix is unsupported" not in raw
            or any(line.startswith(prefix) for line in stdout)
            or a.witness.read_text(encoding="utf-8").splitlines() != ["enable", "disable"]):
        raise SystemExit("FAIL: old provider not precisely refused and retired")
    print("PASS: old provider refused and retired")
    raise SystemExit(0)

marker = ("CONNECTION_OPENED_NAMED_PASS" if a.backend == "named" else "CONNECTION_OPENED_PASS")
expected_marker = (f"{marker} case={a.expected}" if a.backend == "named"
                   else f"{marker} backend={a.backend} case={a.expected}")
if (a.exit != 0 or not any("test result: ok. 1 passed;" in line for line in stdout)
        or [line for line in stdout if line.startswith(marker)] != [expected_marker]
        or [line[len(prefix):] for line in stdout if line.startswith(prefix)] != expected
        or a.witness.read_text(encoding="utf-8").splitlines() != trace):
    raise SystemExit("FAIL: open native phase, named cost, managed order or status mismatch")
print(f"PASS: {a.backend} open {a.expected}; stock native phases={len(expected)}; managed open costs={2 * active}")
