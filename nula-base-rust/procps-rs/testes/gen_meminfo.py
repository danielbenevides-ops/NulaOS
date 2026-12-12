# Gera um /proc/meminfo falso (semente = argv[1]) com valores de várias ordens de grandeza.
import random, sys
r = random.Random(int(sys.argv[1]))
def v():
    k = r.choice([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12])
    if k == 0: return r.choice([0, 1, 9, 10, 99, 100, 999, 1000, 1023, 1024, 1025])
    return r.randrange(0, 10 ** k) if r.random() < 0.7 else r.choice([10**k, 2**(k*3), 1024**(k//3+1)-1, 977*10**(k-2) if k>2 else 5])
keys = ["MemTotal","MemFree","MemAvailable","Buffers","Cached","SwapCached","Active","Inactive",
        "HighTotal","HighFree","LowTotal","LowFree","SwapTotal","SwapFree","Dirty","Shmem",
        "KReclaimable","Slab","SReclaimable","SUnreclaim","CommitLimit","Committed_AS"]
out = []
for k in keys:
    if k.startswith(("High","Low")) and r.random() < 0.5: continue
    if r.random() < 0.05: continue
    out.append("%-15s %8d kB" % (k + ":", v()))
print("\n".join(out))
