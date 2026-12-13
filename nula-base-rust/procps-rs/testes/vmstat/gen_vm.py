# Gera /proc falso pro vmstat: estado inicial + snapK (K=1..n), semente argv[1]
import random, sys, os
seed, out, n = int(sys.argv[1]), sys.argv[2], int(sys.argv[3])
r = random.Random(seed)
def big():
    k = r.choice([0,1,2,3,4,5,6,7,8,9,10,12])
    return r.randrange(0, 10**k) if k else r.choice([0,1,9,99])
def inc():
    c = r.random()
    if c < 0.1: return 0
    if c < 0.18: return -r.randrange(1, 500)
    return r.randrange(0, 10**r.choice([1,2,3,4,5]))
NCPU = r.choice([1,2,4])
cpu = [big() for _ in range(10)]
intr, ctxt, procs = big(), big(), big()
pr, pb = r.randrange(0,20), r.randrange(0,10)
vm = {k: big() for k in ("pgpgin","pgpgout","pswpin","pswpout")}
tmpl_vm = open("/proc/vmstat").read().split("\n")
disk_names = [("vda",254,0),("vda1",254,1),("vda15",254,15),("vdb",254,16),("vdc",254,32),("loop0",7,0),("sda",8,0),("sda2",8,2),("zram0",252,0)]
disks = {d[0]: [big() for _ in range(17)] for d in disk_names}
up = [r.randrange(0, 10**r.choice([1,3,5,7,9])) + r.randrange(100)/100, r.randrange(0,10**6)+0.5]
rs = random.Random(seed*7+1)
slab_names = [l.split()[0] for l in open("/proc/slabinfo").read().split("\n")[2:] if l]
slab_names += ["um_nome_de_cache_bem_comprido_demais", "Zcache", "a", "kmalloc-rcl-8k"]
slabs = {nm: [rs.randrange(0, 10**rs.choice([1,3,5,7])), 0, rs.choice([8,16,64,176,312,4096,8192]), rs.choice([1,8,19,23,32]), rs.choice([1,2,4,8])] for nm in rs.sample(slab_names, rs.randrange(1, 60))}
for v in slabs.values(): v[1] = v[0] + rs.randrange(0, 100)
def write(d, seedm):
    os.makedirs(d, exist_ok=True)
    L = ["cpu  " + " ".join(str(x) for x in cpu)]
    for i in range(NCPU): L.append("cpu%d " % i + " ".join(str(x//NCPU) for x in cpu))
    L += ["intr %d 0 0 1" % intr, "ctxt %d" % ctxt, "btime 1797045333", "processes %d" % procs,
          "procs_running %d" % pr, "procs_blocked %d" % pb, "softirq 0 0 0 0 0 0 0 0 0 0 0"]
    open(d+"/stat","w").write("\n".join(L)+"\n")
    V = []
    for line in tmpl_vm:
        if not line: continue
        k = line.split()[0]
        V.append("%s %d" % (k, vm[k]) if k in vm else line)
    open(d+"/vmstat","w").write("\n".join(V)+"\n")
    D = []
    for name, ma, mi in disk_names:
        D.append("%4d %7d %s %s" % (ma, mi, name, " ".join(str(x) for x in disks[name])))
    open(d+"/diskstats","w").write("\n".join(D)+"\n")
    S = ["slabinfo - version: 2.1", "# name            <active_objs> <num_objs> <objsize> <objperslab> <pagesperslab> : tunables <limit> <batchcount> <sharedfactor> : slabdata <active_slabs> <num_slabs> <sharedavail>"]
    for nm, v in slabs.items():
        S.append("%-17s %6d %6d %6d %4d %4d : tunables    0    0    0 : slabdata %6d %6d      0" % (nm, v[0], v[1], v[2], v[3], v[4], v[1]//max(1,v[3]), v[1]//max(1,v[3])))
    open(d+"/slabinfo","w").write("\n".join(S)+"\n")
    open(d+"/uptime","w").write("%.2f %.2f\n" % (up[0], up[1]))
    os.system("python3 %s/../gen_meminfo.py %d > %s/meminfo" % (os.path.dirname(os.path.abspath(__file__)), seedm, d))
write(out + "/init", seed*100)
for k in range(1, n+1):
    for i in range(10):
        if r.random() < 0.9: cpu[i] = max(0, cpu[i] + inc())
    intr = max(0, intr + inc()); ctxt = max(0, ctxt + inc()); procs += max(0, inc())
    pr, pb = r.randrange(0,20), r.randrange(0,10)
    for key in vm: vm[key] = max(0, vm[key] + inc())
    for dn in disks:
        disks[dn] = [max(0, x + inc()) for x in disks[dn]]
    for v in slabs.values():
        v[0] = max(0, v[0] + rs.randrange(-50, 50)); v[1] = v[0] + rs.randrange(0, 100)
    up[0] += r.choice([0, 0.5, 1, 1.01, 3, 1000])
    write(out + "/snap%d" % k, seed*100 + k)
