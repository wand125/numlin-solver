"""Climb toward high-scoring point-symmetric Numberlink boards by adjusting generator settings.

usage: python3 climb.py --cli NLGEN --sat NUMLIN_SAT --start N,K,A,E [--threads 4] [--round 600]
                        [--verify 6] [--tag climb] [--stop FILE]

A config is (n, k, a, e, s): an n x n board with k pairs, `-a` (no adjacent clues) when a=1, `-e e`
(no clues in the outer e rings), clue placement symmetry `-s s` (180 = point symmetric, 90 = 4-fold;
4-fold full-cover boards need even n and even k). Old 4-value configs mean s=180. Each round generates for --round seconds with one config, keeps one
board per type (distinct.same_type), ranks them by full-cover SAT conflicts and verifies the top
--verify by SAT (no short-circuit solution, exactly one full-cover solution). Every unique board is
written to live/TAG_<n>.jsonl with its score (shape.score) and config, so the catalog shows it.
The next config is a neighbour of the best-scoring config so far (fewer pairs, bigger board,
toggle -a, change -e, switch 180/90 symmetry), or the best one again. A config that produced no board is not dropped:
each failure doubles its round length (up to --max-round) and halves its chance of being picked,
so hard (high-scoring) settings still get long runs.
State: climb_state.json (configs and their best scores), climb.log.

The generator inherits the environment, so its exact uniqueness test can be switched to cspuz:
NLGEN_EXACT=sat NLGEN_SAT=<numlin_sat with flow constraints> NLGEN_SAT_TIMEOUT=90, and
NLGEN_TIMEOUT_LOG=FILE to keep the candidates that hit the limit for retry_timeouts.py.
NUMLIN_SAT_SHORT=<same build> makes the verification use it for the short-circuit test.
"""
import argparse, json, os, random, re, signal, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent))
from distinct import boards, positions, same_type
from puzrs_import import sat_check
from shape import score

ap = argparse.ArgumentParser()
ap.add_argument("--cli", required=True)
ap.add_argument("--sat", required=True)
ap.add_argument("--start", required=True)
ap.add_argument("--threads", type=int, default=4)
ap.add_argument("--round", type=int, default=600)
ap.add_argument("--verify", type=int, default=6)
ap.add_argument("--tag", default="climb")
ap.add_argument("--stop", default="climb.stop")
ap.add_argument("--live", default="live")
ap.add_argument("--max-n", type=int, default=40)
ap.add_argument("--min-n", type=int, default=10)   # 大盤専用の探索は 26 などにする
ap.add_argument("--max-round", type=int, default=14400)
ap.add_argument("--fixed", action="store_true")     # 条件を動かさず --start のまま回し続ける（壁際 0・隣接禁止などの指定用）
a = ap.parse_args()
live = Path(a.live); live.mkdir(exist_ok=True)
state_f = Path("climb_state.json")
state = json.loads(state_f.read_text()) if state_f.exists() else {"configs": {}}
# 対称を足す前の 4 値の条件は点対称（180）として読み替える
state["configs"] = {(k_ if k_.count(",") == 4 else k_ + ",180"): v for k_, v in state["configs"].items()}
for _k in ("best", "current"):
    if isinstance(state.get(_k), list) and len(state[_k]) == 4:
        state[_k] = state[_k] + [180]
rng = random.Random()


def log(*x):
    line = " ".join(str(v) for v in (time.strftime("%Y-%m-%d %H:%M:%S"),) + x)
    print(line, flush=True)
    with open("climb.log", "a") as f:
        f.write(line + "\n")


def key(c):
    return ",".join(map(str, c))


def fix(n, k, a_, e, s=180):
    n = max(a.min_n, min(a.max_n, n))
    k = max(3, k)
    if s == 90:                          # 4 回対称・全マス通過は n も組数も偶数
        if n % 2:
            n = n + 1 if n + 1 <= a.max_n else n - 1
        n = max(n, a.min_n + a.min_n % 2)
        k = max(4, k - k % 2)
    elif (k - n) % 2:                    # 点対称・全マス通過では組数の偶奇は n と同じ
        k -= 1
    return (n, k, int(a_), max(0, min(2, e)), s)


def neighbours(c):
    if a.fixed:
        return []
    n, k, a_, e, s = c
    out = [fix(n, k - 2, a_, e, s), fix(n + 1, k + 1, a_, e, s), fix(n, k, 1 - a_, e, s), fix(n, k, a_, e + 1, s),
           fix(n, k, a_, e - 1, s), fix(n + 1, k - 1, a_, e, s), fix(n, k, a_, e, 90 if s == 180 else 180)]
    if s == 90:
        out += [fix(n + 2, k + 2, a_, e, s), fix(n, k - 4, a_, e, s)]
    return [x for x in out if x != c]


def conf_of(w, h, toks):
    from puzrs_import import url_of
    try:
        o = subprocess.run(["nice", "-n", "10", a.sat, "--full-cover", "--stats", "--max", "2", url_of(h, w, toks)],
                           capture_output=True, text=True, timeout=900).stdout
    except subprocess.TimeoutExpired:
        return -1
    m = re.search(r"conflicts: (\d+)", o)
    return int(m.group(1)) if m else -1


def run_round(c, secs):
    n, k, a_, e, s = c
    with tempfile.TemporaryDirectory() as d:
        out = Path(d) / "gen.txt"
        cmd = ["nice", "-n", "10", a.cli, "nl-gen", "-h", str(n), "-w", str(n),
               "-j", str(a.threads), "-s", str(s), "--min-clue", str(k), "--max-clue", str(k), "--fast-sym", "--turn-bias", "-p"]
        if a_:
            cmd.append("-a")
        if e:
            cmd += ["-e", str(e)]
        with open(out, "w") as f:
            # 生成器を自分の組（プロセスグループ）で動かし、時間が来たら組ごと止める。
            # NLGEN_EXACT=sat のとき生成器が起動する numlin_sat も一緒に止まる。
            p = subprocess.Popen(cmd, stdout=f, stderr=subprocess.DEVNULL, env=dict(os.environ, NLGEN_NO_CROSS="1"),
                                 start_new_session=True)
            try:
                p.wait(timeout=secs)
            except subprocess.TimeoutExpired:
                pass
            finally:
                try:
                    os.killpg(p.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                p.wait()
        text = out.read_text()
    kept = []
    for w, h, block, toks in boards(text):
        pos = positions(w, h, toks)
        if not any(same_type(pos, p, w, h) for p, _ in kept):
            kept.append((pos, (w, h, block, toks)))
    if not kept:
        return 0, 0
    with ThreadPoolExecutor(a.threads) as ex:
        confs = list(ex.map(lambda b: conf_of(b[1][0], b[1][1], b[1][3]), kept))
    order = sorted(zip(confs, [b for _, b in kept]), key=lambda x: -x[0])
    ranked = order[:a.verify]

    def unresolved(stage, w, h, toks, why=""):
        """確認できなかった盤も捨てない（生成器の判定は通っている）。あとで回し直せるよう条件と URL を残す。"""
        from puzrs_import import url_of
        with open("unresolved.jsonl", "a") as f:
            f.write(json.dumps({"t": time.strftime("%Y-%m-%dT%H:%M:%S"), "stage": stage, "config": list(c),
                                "url": url_of(h, w, toks), "why": why}) + "\n")
    for _, (w, h, block, toks) in order[a.verify:]:
        unresolved("not-verified", w, h, toks, f"more than --verify {a.verify} boards in the round")

    def verify(item):
        cf, (w, h, block, toks) = item
        try:
            r = sat_check(h, w, toks, a.sat, 3600)
        except Exception as e:                 # SAT の時間切れなどはこの盤を見送るだけ（探索は止めない）
            log("verify skipped", type(e).__name__)
            unresolved("verify", w, h, toks, type(e).__name__)
            return None
        if not r["unique"]:
            return None
        q, parts = score(w, h, toks, r["answer"], True, cf)
        from shape import shape
        t, l = shape(w, r["answer"])
        rows = ["".join("." if x == "." else "123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"[int(x) - 1] for x in rr) for rr in toks]
        rec = {"w": w, "h": h, "rows": rows, "status": "complete", "solver": "sat", "solutions": 1, "unique": True,
               "steps": None, "elapsed": r["elapsed"], "pairs": len(r["answer"]), "empty_cells": 0, "answer": r["answer"],
               "turn": t, "long": l, "conf": cf, "score": q, "parts": parts, "config": list(c),
               "t": time.strftime("%Y-%m-%dT%H:%M:%S"), "tag": a.tag}
        with open(live / f"{a.tag}_{w}.jsonl", "a") as f:
            f.write(json.dumps(rec) + "\n")
        return q
    with ThreadPoolExecutor(min(a.threads, 3)) as ex:
        qs = [q for q in ex.map(verify, ranked) if q is not None]
    return len(kept), max(qs, default=0)


# 点の式が変わっても追えるよう、起動時に載せた盤から条件ごとの最高点を計算し直す
for f in live.glob(f"{a.tag}_*.jsonl"):
    for l in open(f):
        r = json.loads(l)
        if "config" not in r:
            continue
        if len(r["config"]) == 4:
            r["config"] = r["config"] + [180]
        if key(r["config"]) not in state["configs"]:
            continue
        r["_q"] = score(r["w"], r["h"], r["rows"], r["answer"], True, r.get("conf"))[0]
        st = state["configs"][key(r["config"])]
        st["_best"] = max(st.get("_best", 0), r["_q"])
for st in state["configs"].values():
    if st.get("best", 0) > 0:
        st["best"] = st.pop("_best", st["best"])
    st.pop("_best", None)
best = tuple(map(int, a.start.split(",")))
if len(best) == 4:
    best = best + (180,)
best = fix(*best)
if state["configs"]:
    alive = [(v["best"], tuple(map(int, k_.split(",")))) for k_, v in state["configs"].items() if v["best"] > 0]
    if alive:
        best = max(alive)[1]
cur = best
def fails(c):
    return state["configs"].get(key(c), {}).get("fails", 0)


def next_list(b):
    """次に選ばれうる条件と確率（8 割は b の近くから失敗回数の重みで、2 割は b をもう一度）。"""
    cands = neighbours(b)
    weights = [0.5 ** fails(c) for c in cands]
    tw = sum(weights)
    nxt = {}
    for c, wt in zip(cands, weights):
        nxt[key(c)] = nxt.get(key(c), 0) + 0.8 * wt / tw
    nxt[key(b)] = nxt.get(key(b), 0) + (0.2 if cands else 1.0)
    return [{"config": list(map(int, k_.split(","))), "prob": round(v, 3),
             "secs": min(a.max_round, a.round * 2 ** fails(tuple(map(int, k_.split(",")))))}
            for k_, v in sorted(nxt.items(), key=lambda x: -x[1])]


while not os.path.exists(a.stop):
    t0 = time.time()
    secs = min(a.max_round, a.round * 2 ** fails(cur))
    state["current"] = list(cur); state["round_started"] = time.strftime("%Y-%m-%dT%H:%M:%S"); state["round_secs"] = secs; state["round_t0"] = time.time()
    state["next"] = next_list(best)
    state_f.write_text(json.dumps(state, indent=1))
    types, q = run_round(cur, secs)
    st = state["configs"].setdefault(key(cur), {"rounds": 0, "best": 0, "types": 0})
    st["rounds"] += 1; st["types"] += types; st["best"] = max(st["best"], q)
    st["fails"] = 0 if q > 0 else st.get("fails", 0) + 1
    bq = state["configs"].get(key(best), {}).get("best", 0)
    if q >= bq and q > 0:
        best = cur
    log(f"config n={cur[0]} k={cur[1]} a={cur[2]} e={cur[3]} s={cur[4]} types={types} best_score={q} ({round(time.time() - t0)}s, fails={st['fails']})",
        f"| best so far n={best[0]} k={best[1]} a={best[2]} e={best[3]} s={best[4]} score={state['configs'].get(key(best), {}).get('best', 0)}")
    state["current"] = list(cur); state["best"] = list(best)
    state_f.write_text(json.dumps(state, indent=1))
    cands = neighbours(best)
    weights = [0.5 ** fails(c) for c in cands]       # 作れなかった回数が多い条件ほど選ばれにくい（でも 0 にはしない）
    cur = rng.choices(cands, weights)[0] if cands and rng.random() < 0.8 else best
log("stopped")
