# Processos extras pro teste do ps: nice, tempo real, nomes de usuário longos, VSZ grande, memória travada.
# Uso: python3 -I extras.py DIR  (escreve DIR/extras-ok quando pronto; fica até SIGTERM)
import os, sys, time, signal, ctypes, pwd, mmap
d = sys.argv[1]
libc = ctypes.CDLL(None, use_errno=True)
kids = []
def kid(fn):
    p = os.fork()
    if p == 0:
        try:
            fn()
            while True: time.sleep(10**6)
        finally:
            os._exit(1)
    kids.append(p)
def nice(n):
    def f():
        os.nice(n); libc.prctl(15, b"nice%d" % n, 0, 0, 0)
    return f
def sched(pol, prio, nm):
    def f():
        os.sched_setscheduler(0, pol, os.sched_param(prio)); libc.prctl(15, nm, 0, 0, 0)
    return f
def user(nm):
    def f():
        u = pwd.getpwnam(nm); os.setgid(u.pw_gid); os.setuid(u.pw_uid); libc.prctl(15, b"u-" + nm.encode(), 0, 0, 0)
    return f
def bigvsz():
    global m
    m = mmap.mmap(-1, 3 << 30, flags=mmap.MAP_PRIVATE | mmap.MAP_ANONYMOUS | 0x4000)  # MAP_NORESERVE
    libc.prctl(15, b"bigvsz", 0, 0, 0)
def locked():
    global m2
    m2 = mmap.mmap(-1, 1 << 20); m2.write(b"x" * (1 << 20)); libc.mlockall(1)
    libc.prctl(15, b"locked", 0, 0, 0)
def euid_only():
    os.setresuid(0, 65534, 0); libc.prctl(15, b"euidonly", 0, 0, 0)
kid(nice(5)); kid(nice(19)); kid(nice(-5)); kid(nice(-20))
kid(sched(os.SCHED_FIFO, 10, b"fifo10")); kid(sched(os.SCHED_RR, 99, b"rr99"))
kid(sched(os.SCHED_BATCH, 0, b"batch")); kid(sched(os.SCHED_IDLE, 0, b"idle"))
for nm in ("systemd-network", "messagebus", "nobody", "daemon"):
    try: pwd.getpwnam(nm); kid(user(nm))
    except KeyError: pass
kid(bigvsz); kid(locked); kid(euid_only)
def bye(*a):
    for k in kids:
        try: os.kill(k, signal.SIGKILL)
        except Exception: pass
    os._exit(0)
signal.signal(signal.SIGTERM, bye)
time.sleep(1)
open(os.path.join(d, "extras-ok"), "w").write("ok\n")
while True: time.sleep(10**6)
