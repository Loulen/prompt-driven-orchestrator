import re, sys, glob, datetime as d, statistics as s
out = sys.argv[1]
at = lambda l: d.datetime.fromisoformat(re.search(r"\d{4}-\d\d-\d\dT[\d:.]+", l)[0])
for side in ("main", "waits", "fixed"):
    runs = failed = three = 0; used = []; ends = []
    for f in sorted(glob.glob(f"{out}/{side}-*.log")):
        t = re.sub(r"\x1b\[[0-9;]*m", "", open(f, errors="replace").read()).splitlines()
        runs += 1; bad = t[-1] != "exit 0"; failed += bad
        ups = [l for l in t if re.search(r"runner_mode: pdo runner .test-runner. up", l)]
        three += len(ups) >= 3
        lost = [l for l in t if "the link to the daemon closed" in l]
        asked = [l for l in t if "#1.2: completion asked" in l]
        if len(ups) >= 3 and asked and lost:
            before = [at(l) for l in lost if at(l) < at(asked[0])]
            if before: used.append((at(asked[0]) - before[-1]).total_seconds())
        if bad: ends.append((f.split("/")[-1], [l[:200] for l in t if "panicked" in l or "never" in l][:2]))
    q = lambda p: sorted(used)[int(p * (len(used) - 1))] if used else None
    print(f"{side}: {runs} runs, {failed} failed, {three} with a third Runner process; seconds from the second one's lost link to the completion: median {q(.5)}, 90% {q(.9)}, max {q(1)}")
    for e in ends: print("   ", e)
