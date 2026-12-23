"""Read selected resource fields with exact Wave 11 metadata."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import scene_values

WAVE11 = "a4cc4a403d97c82c1f1e29e0272576f55753df30ec8533adc870c4636a28d921"


if __name__ == "__main__":
    ref, prior, scripts, contracts, output = map(Path, sys.argv[1:])
    report = scene_values.export(ref, prior, scripts, contracts, wave=WAVE11, asset="resources.assets")
    report["resources"] = report.pop("scene")
    raw = json.dumps(report, indent=2, allow_nan=False)
    with output.open("x", encoding="utf8") as file:
        file.write(raw)
    print(sum(bool(row["known_slots"]) for row in report["resources"]))
