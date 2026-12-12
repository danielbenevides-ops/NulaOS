# Finge um processo usando a GPU: cria <proc>/<pid>/fd/5 -> /dev/dri/renderD128 e o fdinfo
# com drm-engine-gfx (ns) subindo na taxa pedida (% lida do arquivo de taxa a cada 0,1 s).
import os, sys, time
proc, pid, comm, taxa = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
b = os.path.join(proc, pid)
os.makedirs(b + "/fd", exist_ok=True); os.makedirs(b + "/fdinfo", exist_ok=True)
open(b + "/comm", "w").write(comm + "\n")
for fd, alvo in (("5", "/dev/dri/renderD128"), ("0", "/dev/null")):
    p = b + "/fd/" + fd
    if not os.path.islink(p): os.symlink(alvo, p)
ns, t0 = 0, time.monotonic()
while os.path.exists("/proc/" + pid) or pid.startswith("9999"):
    time.sleep(0.1)
    t = time.monotonic()
    try: pct = float(open(taxa).read().strip() or 0)
    except Exception: pct = 0
    ns += int((t - t0) * 1e9 * pct / 100); t0 = t
    tmp = b + "/fdinfo/.5"
    open(tmp, "w").write("pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\ndrm-client-id:\t%s\ndrm-pdev:\t0000:01:00.0\ndrm-engine-gfx:\t%d ns\ndrm-engine-dec:\t0 ns\n" % (pid, ns))
    os.replace(tmp, b + "/fdinfo/5")
    open(b + "/fdinfo/0", "w").write("pos:\t0\n")
import shutil; shutil.rmtree(b, ignore_errors=True)
