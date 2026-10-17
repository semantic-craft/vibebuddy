import re,sys,json
from pathlib import Path
text=Path(sys.argv[1]).read_text()
def value(pattern):
 m=re.search(pattern,text)
 if not m: raise SystemExit("missing current health metric: "+pattern)
 return float(m.group(1))
r={"pollP95Milliseconds":value(r"轮询每轮耗时 p95：([0-9.]+) ms"),"mainThreadStalls":value(r"主线程卡顿（[^）]+）：([0-9.]+) 次"),"memoryGrowthMiB":value(r"内存增长（[^）]+）：([0-9.]+) MB")}
print(json.dumps(r))
fail=[name for name,limit in [("pollP95Milliseconds",100),("mainThreadStalls",5),("memoryGrowthMiB",50)] if r[name]>limit]
print("FAIL: "+", ".join(fail) if fail else "PASS")
raise SystemExit(bool(fail))
