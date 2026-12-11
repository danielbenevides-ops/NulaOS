import subprocess, time, sys, statistics, resource, os
# bench.py <runs> <cmd...>  -> mediana ms, min ms, pico RSS KB
runs=int(sys.argv[1]); cmd=sys.argv[2:]
subprocess.run(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
ts=[];rss=0
for _ in range(runs):
    t=time.perf_counter(); p=subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    _,st,ru=os.wait4(p.pid,0); ts.append((time.perf_counter()-t)*1000); rss=max(rss,ru.ru_maxrss)
print(f"mediana {statistics.median(ts):.1f} ms  min {min(ts):.1f} ms  RSS {rss/1024:.1f} MB  exit {os.waitstatus_to_exitcode(st)}")
