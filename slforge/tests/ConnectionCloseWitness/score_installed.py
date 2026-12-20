"""Read installed stock close stdout + independent C# witness. Does not launch anything."""
import argparse
from pathlib import Path

p = argparse.ArgumentParser()
p.add_argument("--stdout", type=Path, required=True)
p.add_argument("--witness", type=Path, required=True)
p.add_argument("--exit", type=int, required=True)
p.add_argument("--expected", choices=("active", "idle"), required=True)
a = p.parse_args()
active = a.expected == "active"
prefix = "CONNECTION_CLOSED_PHASE "
stdout = a.stdout.read_text(encoding="utf-8").splitlines()
expected = [
    "first-open;open:41;0", "refused-and-unknown;;0", "request-only;;0",
    f"first-close;close:41;{int(active)}", "repeat-close;;0",
    "reuse-open;open:41;0", f"reuse-close;close:41;{int(active)}",
    "pre-stop-open;open:46;0", "post-stop-close;close:46;0",
]
trace = ["enable"] + (["typed:41", "virtual:41"] * 2 if active else []) + ["disable"]
if (a.exit != 0
        or [line for line in stdout if line.startswith("CONNECTION_CLOSED_NAMED_PASS")]
        != [f"CONNECTION_CLOSED_NAMED_PASS case={a.expected}"]
        or [line[len(prefix):] for line in stdout if line.startswith(prefix)] != expected
        or a.witness.read_text(encoding="utf-8").splitlines() != trace):
    raise SystemExit("FAIL: close native phase, named cost, managed order or status mismatch")
print(f"PASS: Named close {a.expected}; stock native phases={len(expected)}; managed close costs={2 * active}")
