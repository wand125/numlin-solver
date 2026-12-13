"""Mark queue entries that screen_local.py proved non-unique as finished (verdict local-fail).

usage: python3 prune_timeouts.py timeouts.log timeouts.log.done SCREEN.tsv
retry_timeouts.py skips such entries without a restart.
"""
import sys, time
log, done_f, tsv = sys.argv[1:4]
q = {}
for l in open(log):
    p = l.split()
    if len(p) == 6:
        q[p[5]] = p[:5]
done = {l.split()[-1] for l in open(done_f)}
n = 0
with open(done_f, "a") as f:
    for l in open(tsv):
        row = l.rstrip("\n").split("\t")
        label, verdict, secs, url = row[:4]
        if "window=fail" in " ".join(row[4:]):       # the window screen found another answer
            verdict = "fail"
        if verdict == "fail" and url in q and url not in done:
            f.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} local-fail secs={float(secs):.1f} {' '.join(q[url])} {url}\n")
            done.add(url); n += 1
print("marked", n, "queue", len(q), "left", len(set(q) - done))
