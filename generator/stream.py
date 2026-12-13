"""Send every new board from running generators to verification as soon as it appears (for the live catalog).

usage:
  python3 stream.py --solver RS --sat SAT [--workers 2] [--interval 5] [--until FILE] OUT.txt:TAG[:MAXLONG] ...

Watches each OUT.txt (puzrs `nl-gen -p` output). A board that is new and not the same type
(distinct.same_type) as a board already accepted or being verified under the same TAG is verified
right away by puzrs_import.py (DFS, then SAT on timeout) in one of --workers parallel slots.
Unique boards with turn >= 0.20 and long <= MAXLONG (default 0.35) are appended to live/TAG_<n>.jsonl
with a "t" (ISO time) field. A board skipped because a same-type board was being verified is looked at
again if that verification fails. State lives in live/seen.txt and live/accepted.jsonl, so restarts
resume. Without --until it runs one pass and waits for the verifications; with --until it keeps
watching until FILE exists and nothing is left to verify.
"""
import argparse, json, os, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from distinct import boards, positions, same_type

ap = argparse.ArgumentParser()
ap.add_argument("specs", nargs="+")
ap.add_argument("--solver", required=True)
ap.add_argument("--sat", required=True)
ap.add_argument("--timeout", type=float, default=120)
ap.add_argument("--sat-timeout", type=float, default=3600)
ap.add_argument("--workers", type=int, default=2)
ap.add_argument("--interval", type=float, default=5)
ap.add_argument("--until")
ap.add_argument("--live", default="live")
a = ap.parse_args()
live = Path(a.live); live.mkdir(exist_ok=True)
seen_f, acc_f = live / "seen.txt", live / "accepted.jsonl"
seen = set(seen_f.read_text().split("\n")) if seen_f.exists() else set()
acc = [dict(r, pos=frozenset(map(tuple, r["pos"]))) for r in map(json.loads, open(acc_f))] if acc_f.exists() else []
imp = str(Path(__file__).resolve().parent / "puzrs_import.py")
lock = threading.Lock()
flying, waiting = [], []      # 検証中の型 / 検証中の型と同型なので保留した盤
pool = ThreadPoolExecutor(a.workers)
futures = []


def log(*x):
    print(time.strftime("%H:%M:%S"), *x, flush=True)


def verify(item):
    tag, maxlong, w, h, block, pos = item
    with tempfile.TemporaryDirectory() as d:
        src, out = Path(d) / "one.txt", Path(d) / "one.jsonl"
        src.write_text("\n".join(block) + "\n")
        subprocess.run(["nice", "-n", "10", sys.executable, imp, str(src), "--solver", a.solver, "--timeout", str(a.timeout),
                        "--sat", a.sat, "--sat-timeout", str(a.sat_timeout), "--jobs", "1", "--out", str(out)],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        recs = [json.loads(l) for l in open(out)] if out.exists() else []
    r = recs[0] if recs else {}
    # 唯一解ならすべて載せる（形の良し悪しはカタログのクオリティで並べる）。varied は旧基準を満たすか。
    ok = bool(r.get("unique") and r.get("answer"))
    r["varied"] = r.get("turn", 0) >= 0.20 and r.get("long", 1) <= maxlong
    log(tag, w, "ok" if ok else "ng", r.get("status"), r.get("solver"), r.get("turn"), r.get("long"))
    with lock:
        flying.remove(item)
        if ok:
            r["t"] = time.strftime("%Y-%m-%dT%H:%M:%S"); r["tag"] = tag
            with open(live / f"{tag}_{w}.jsonl", "a") as f:
                f.write(json.dumps(r, ensure_ascii=False) + "\n")
            acc.append({"tag": tag, "w": w, "h": h, "pos": pos})
            with open(acc_f, "a") as f:
                f.write(json.dumps({"tag": tag, "w": w, "h": h, "pos": sorted(pos)}) + "\n")
        retry = [x for x in waiting if x[0] == tag and x[2] == w and x[3] == h]
        for x in retry:
            waiting.remove(x)
    for x in retry:
        consider(x)


def same(item, others):
    tag, _, w, h, _, pos = item
    return any(o["tag"] == tag and o["w"] == w and o["h"] == h and same_type(pos, o["pos"], w, h) for o in others)


def consider(item):
    with lock:
        if same(item, acc):
            return
        if same(item, [{"tag": x[0], "w": x[2], "h": x[3], "pos": x[5]} for x in flying]):
            waiting.append(item); return
        flying.append(item)
    log("send", item[0], item[2])
    futures.append(pool.submit(verify, item))


def scan():
    for spec in a.specs:
        path, tag, *ml = spec.split(":")
        if not os.path.exists(path):
            continue
        for w, h, block, rows in list(boards(open(path).read())):
            key = "|".join(block[1:])
            if key in seen:
                continue
            seen.add(key)
            with open(seen_f, "a") as f:
                f.write(key + "\n")
            consider((tag, float(ml[0]) if ml else 0.35, w, h, block, positions(w, h, rows)))


while True:
    scan()
    if not a.until:
        break
    with lock:
        idle = not flying
    if idle and os.path.exists(a.until):
        scan()
        with lock:
            if not flying:
                break
    time.sleep(a.interval)
pool.shutdown(wait=True)
log("done")
