"""Second stage for candidates the generator's SAT test gave up on: retry each with a long limit.

usage: python3 retry_timeouts.py --log FILE --sat-short NUMLIN_SAT --sat NUMLIN_SAT [--limit 1800]
                                 [--workers 6] [--live live] [--tag climb] [--stop retry.stop]

`nl-gen` with NLGEN_EXACT=sat and NLGEN_TIMEOUT_LOG=FILE appends `n k a e s url` for every candidate
whose uniqueness test hit NLGEN_SAT_TIMEOUT. Those are the candidates that are hardest to decide, so
the unique ones among them tend to be the hard boards. This script follows FILE and gives each
candidate --limit seconds: `--sat-short --short-only` must report no answer with an unused cell,
then `--sat-short --full-cover --max 2` must report exactly one answer; the same build measures the
full-cover conflicts. --sat (a build that has --answer) only returns the answer. Every unique board is appended
to live/TAG_<n>.jsonl in the same form as climb.py, with `exact_secs` (time of the first test) and
`stage: "retry"`. FILE.done records each candidate's verdict, so a restart skips finished ones.
A candidate that hits --limit is not dropped: it is appended to unresolved.jsonl next to FILE, and a
later run with a larger --limit tries it again.
"""
import argparse, json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from puzrs_import import paths_from_edges
from shape import score, shape

ap = argparse.ArgumentParser()
ap.add_argument("--log", required=True)
ap.add_argument("--sat-short", required=True)
ap.add_argument("--sat", required=True)
ap.add_argument("--limit", type=float, default=1800)
ap.add_argument("--workers", type=int, default=6)
ap.add_argument("--live", default="live")
ap.add_argument("--tag", default="climb")
ap.add_argument("--stop", default="retry.stop")
ap.add_argument("--once", action="store_true", help="stop when the log has no unprocessed line")
a = ap.parse_args()
live = Path(a.live); live.mkdir(exist_ok=True)
done_f = Path(a.log + ".done")
unresolved_f = Path(a.log).with_name("unresolved.jsonl")
SYM = "123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


def decode(url):
    w, h, body = url.split("numlin/")[1].split("/")
    w, h = int(w), int(h)
    cells, i = [], 0
    while i < len(body):
        c = body[i]
        if c == "-":
            cells.append(int(body[i + 1:i + 3], 16)); i += 3
        elif c == "+":
            cells.append(int(body[i + 1:i + 4], 16)); i += 4
        elif c in "0123456789abcdef":
            cells.append(int(c, 16)); i += 1
        else:
            cells += [0] * (ord(c) - ord("f")); i += 1
    cells += [0] * (w * h - len(cells))
    return w, h, [[str(v) if v else "." for v in cells[y * w:(y + 1) * w]] for y in range(h)]


def run(binary, opts, url, limit):
    r = subprocess.run(["nice", "-n", "10", binary, *opts, url], capture_output=True, text=True, timeout=limit)
    return dict(l.split(": ", 1) for l in r.stdout.splitlines() if ": " in l), r.stdout


def screened(url):
    """True when another tool (prune.py with screen_local.py) has already proved the board non-unique."""
    return done_f.exists() and any(" local-fail " in l and l.split()[-1] == url for l in open(done_f))


def one(job):
    config, url = job
    if screened(url):                      # 待っている間に別の検査で不採用と分かった候補は飛ばす
        return
    t0 = time.time()
    try:
        d, _ = run(a.sat_short, ["--short-only"], url, a.limit)
        secs = time.time() - t0
        if d.get("short-circuit") == "yes":
            verdict = "short"
        elif d.get("short-circuit") != "no":
            verdict = "error"
        else:
            d, _ = run(a.sat_short, ["--full-cover", "--max", "2"], url, a.limit)
            verdict = "unique" if d.get("solutions (up to 2)") == "1" else "multi"
    except subprocess.TimeoutExpired:
        # 時間切れも捨てない: 条件と URL を unresolved.jsonl に残す。--limit を上げて起動し直すと、もう一度試す。
        verdict, secs = f"timeout limit={a.limit:g}", time.time() - t0
        with open(unresolved_f, "a") as f:
            f.write(json.dumps({"t": time.strftime("%Y-%m-%dT%H:%M:%S"), "stage": "retry", "config": config, "url": url,
                                "limit": a.limit}) + "\n")
    if verdict == "unique":
        w, h, toks = decode(url)
        _, o = run(a.sat_short, ["--full-cover", "--stats", "--max", "2"], url, 3600)   # 難しさは最新ビルドで測る
        cf = int(re.search(r"conflicts: (\d+)", o).group(1))
        full, _ = run(a.sat, ["--full-cover", "--max", "2", "--answer"], url, 3600)
        answer = paths_from_edges(h, w, full["answer-h"].split(","), full["answer-v"].split(","), toks)
        q, parts = score(w, h, toks, answer, True, cf)
        t, lg = shape(w, answer)
        rows = ["".join("." if x == "." else SYM[int(x) - 1] for x in rr) for rr in toks]
        rec = {"w": w, "h": h, "rows": rows, "status": "complete", "solver": "sat", "solutions": 1, "unique": True,
               "steps": None, "elapsed": secs, "pairs": len(answer), "empty_cells": 0, "answer": answer, "turn": t,
               "long": lg, "conf": cf, "score": q, "parts": parts, "config": config,
               "t": time.strftime("%Y-%m-%dT%H:%M:%S"), "tag": a.tag, "stage": "retry", "exact_secs": round(secs, 1)}
        with open(live / f"{a.tag}_{w}.jsonl", "a") as f:
            f.write(json.dumps(rec) + "\n")
        verdict += f" score={q} conf={cf}"
    line = f"{time.strftime('%Y-%m-%d %H:%M:%S')} {verdict} secs={secs:.1f} {' '.join(map(str, config))} {url}"
    with open(done_f, "a") as f:
        f.write(line + "\n")
    print(line, flush=True)


def pending(seen):
    out = []
    if os.path.exists(a.log):
        for l in open(a.log):
            p = l.split()
            if len(p) == 6 and p[5] not in seen:
                seen.add(p[5])
                out.append((list(map(int, p[:5])), p[5]))
    return out


def settled(line):
    """A finished candidate; an earlier timeout counts only if its limit was at least this run's."""
    m = re.search(r" timeout limit=([\d.]+) ", line)
    return not m or float(m.group(1)) >= a.limit


seen = {l.split()[-1] for l in open(done_f) if settled(l)} if done_f.exists() else set()
def priority(job):
    """壁際 0・隣接禁止（-a -e）の候補を先に、その中では回り道率の低い順（低いほど唯一解になりやすい）。"""
    config, url = job
    try:
        w, h, body = url.split("numlin/")[1].split("/")[:3]
        w, h = int(w), int(h)
        cells, i = [], 0
        while i < len(body):
            c = body[i]
            if c == "-":
                cells.append(int(body[i + 1:i + 3], 16)); i += 3
            elif c in "0123456789abcdef":
                cells.append(int(c, 16)); i += 1
            else:
                cells += [0] * (ord(c) - ord("g") + 1); i += 1
        pos = {}
        for idx, v in enumerate(cells):
            if v:
                pos.setdefault(v, []).append((idx // w, idx % w))
        dist = sum(abs(p[0][0] - p[1][0]) + abs(p[0][1] - p[1][1]) for p in pos.values() if len(p) == 2)
        detour = (w * h - len(pos)) / dist if dist else 9.0
    except Exception:
        detour = 9.0
    return (0 if config[2] and config[3] else 1, detour)


with ThreadPoolExecutor(a.workers) as ex:
    running, queue = [], []
    while not os.path.exists(a.stop):
        running = [f for f in running if not f.done()]
        queue += pending(seen)
        queue.sort(key=priority)
        while queue and len(running) < a.workers:      # 空きができたときに、その時点でいちばん優先の候補を出す
            running.append(ex.submit(one, queue.pop(0)))
        if a.once and not running and not queue:
            break
        time.sleep(5)
    for f in running:                      # 止めるときは待ち行列を捨て、動いているものだけ終わるのを待つ
        f.cancel()
print("stopped", flush=True)
