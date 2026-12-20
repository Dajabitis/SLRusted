"""Read installed stock open stdout + independent C# witness. Does not launch anything."""
import argparse
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--stdout", type=Path, required=True)
p.add_argument("--witness", type=Path, required=True)
p.add_argument("--exit", type=int, required=True)
p.add_argument("--expected", choices=("active", "idle"), required=True)
a = p.parse_args()
active = a.expected == "active"
prefix = "CONNECTION_OPENED_PHASE "
stdout = a.stdout.read_text(encoding="utf-8").splitlines()
expected = [
    "zero;;0", f"first-open;41;{int(active)}", "duplicate;;0", "capacity;;0",
    "veto;;0", "close;;0", f"reuse-open;41;{int(active)}", "post-stop-open;46;0",
]
trace = ["enable"] + (["typed:41", "virtual:41"] * 2 if active else []) + ["disable"]
if (a.exit != 0
        or [line for line in stdout if line.startswith("CONNECTION_OPENED_NAMED_PASS")]
        != [f"CONNECTION_OPENED_NAMED_PASS case={a.expected}"]
        or [line[len(prefix):] for line in stdout if line.startswith(prefix)] != expected
        or a.witness.read_text(encoding="utf-8").splitlines() != trace):
    raise SystemExit("FAIL: open native phase, named cost, managed order or status mismatch")
print(f"PASS: Named open {a.expected}; stock native phases={len(expected)}; managed open costs={2 * active}")
