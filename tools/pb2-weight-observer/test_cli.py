"""CLI contract exercising the real pinned model and built DLL using disposable SYNTHETIC captures."""
import argparse
import contextlib
import csv
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import uuid

spec = importlib.util.spec_from_file_location("verify", Path(__file__).with_name("verify.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)

def run(args):
    build = json.loads(args.build_receipt.read_bytes())
    rows = v.read_model(args.model.read_bytes())
    run_id = str(uuid.uuid4())
    with tempfile.TemporaryDirectory(prefix="SYNTHETIC-pb2-weight-",dir=args.scratch) as name:
        d=Path(name)
        capture=d/f"template-weights-{run_id}.tsv"
        server_log=d/"synthetic-only.log"
        out=d/"derived.json"
        marker=f"SYNTHETIC ONLY: PB2 weight capture complete: 36 registered templates; {run_id}\n"
        header="\t".join(("pb2-template-weights-v1",v.VERSION,"MapGenerated",run_id,build["observer_mvid"],v.GAME,v.API,v.VERSIONING))
        lines=[header,v.COLUMNS]+["\t".join((r["item_id"],r["item_type_name"],r["prefab"],r["item_class"],r["local_model_f32_bits_hex"])) for r in rows]
        original=("\n".join(lines)+"\n").encode()
        capture.write_bytes(original);server_log.write_bytes(marker.encode())
        argv=["--capture",str(capture),"--out",str(out),"--server-log",str(server_log),"--run-id",run_id,
              "--model",str(args.model),"--observer",str(args.observer),"--build-receipt",str(args.build_receipt)]
        assert v.main(argv)==0 and json.loads(out.read_bytes())["model_bit_equal"]==36
        orig_receipt=out.read_bytes()
        with contextlib.redirect_stderr(io.StringIO()):
            assert v.main(argv)==2 and out.read_bytes()==orig_receipt
        out.unlink()
        fields=lines[2].split("\t");fields[-1]="40000000"
        capture.write_bytes(("\n".join(lines[:2]+["\t".join(fields)]+lines[3:])+"\n").encode())
        assert v.main(argv)==1 and len(json.loads(out.read_bytes())["differences"])==1
        out.unlink()
        capture.write_bytes(original)
        for log in ("",marker*2):
            server_log.write_bytes(log.encode())
            with contextlib.redirect_stderr(io.StringIO()):
                assert v.main(argv)==2 and not out.exists()
        server_log.write_bytes(marker.encode())
        other=d/"wrong-observer.dll";other.write_bytes(b"synthetic-not-an-assembly")
        wrong=list(argv);wrong[wrong.index("--observer")+1]=str(other)
        with contextlib.redirect_stderr(io.StringIO()):
            assert v.main(wrong)==2 and not out.exists()
    print("SYNTHETIC ONLY: CLI 6/6 (positive, immutable receipt, measured discrepancy, absent/repeated marker, wrong DLL); stock not run")

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("model","observer","build-receipt","scratch"):
        p.add_argument("--"+key,type=Path,required=True)
    run(p.parse_args())
