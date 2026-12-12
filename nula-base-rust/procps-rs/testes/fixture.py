# Conjunto controlado de processos para comparar pgrep C x Rust.
# Uso: python3 -I fixture.py DIR  -> cria DIR/info (pid sid) e fica rodando até SIGTERM.
import os, sys, time, signal, ctypes, threading
d = sys.argv[1]
os.setsid()
os.makedirs(os.path.join(d, "bin"), exist_ok=True)
libc = ctypes.CDLL(None)
kids = []

def spawn(argv0, args=None, comm=None, uid=None, gid=None, handler=False, threads=None, tty=False):
    pid = os.fork()
    if pid == 0:
        try:
            if gid is not None: os.setgid(gid)
            if uid is not None: os.setuid(uid)
            if comm is not None or handler or threads:
                # python fica vivo para manter comm/handler/threads
                if handler:
                    signal.signal(signal.SIGTERM, lambda *a: None)
                    signal.signal(signal.SIGUSR1, lambda *a: None)
                if threads:
                    def f(n):
                        libc.prctl(15, n, 0, 0, 0); time.sleep(10**6)
                    for n in threads:
                        threading.Thread(target=f, args=(n,), daemon=True).start()
                if comm is not None:
                    libc.prctl(15, comm, 0, 0, 0)
                while True: time.sleep(10**6)
            if args:
                os.execv(b"/bin/sh", [argv0, b"-c", b"sleep 100000; :", b"sh"] + args)
            bd = os.path.join(d.encode(), b"bin")
            nm = argv0.replace(b"/", b"_")[:200]
            lk = os.path.join(bd, nm)
            try: os.symlink(b"/bin/sleep", lk)
            except FileExistsError: pass
            os.execv(lk, [argv0, b"100000"])
        finally:
            os._exit(1)
    kids.append(pid)
    return pid

spawn(b"alpha")
spawn(b"alpha", [b"x y"])
spawn(b"beta-proc", [b"--flag=1"])
spawn(b"Gamma")
spawn(b"gamma")
spawn(b"\xc3\xa9t\xc3\xa9")                 # été
spawn(b"bad\xffname")                        # UTF-8 inválido
spawn(b"tab\there", [b"nl\nx", b"tr "])
spawn(b"longprocessname_1234567890")
spawn(b"sp ace", [b""])
spawn(b"trail", [b"a\x00", b"\x01ctl"] if False else [b"a", b"\x01ctl\x1b[31m"])
spawn(b"x"*300, [b"y"*5000])
spawn(b"zz", comm=b"c\tom\\m\nx")
spawn(b"zz", comm=b"\xe2\x82\xac\xe2\x82")     # € + resto cortado
spawn(b"zz", comm=b"ok\xc3\xa9\x7fz")
spawn(b"zz", comm=b"abcdefghijklmnopq")       # corta em 15
spawn(b"hand", handler=True)
spawn(b"thr", threads=[b"worker-a", b"worker-b"])
spawn(b"nob", uid=65534, gid=65534)
spawn(b"grp", gid=100)
# zumbi: filho que sai e não é colhido
z = os.fork()
if z == 0:
    libc.prctl(15, b"zomb", 0, 0, 0)
    os._exit(0)
kids.append(z)
# processo com terminal (pts) via pty
import pty
tp, fd = pty.fork()
if tp == 0:
    os.execv(b"/bin/sleep", [b"ttyproc", b"100000"])
kids.append(tp)
# grupo de processo próprio
pg = os.fork()
if pg == 0:
    os.setpgid(0, 0)
    os.execv(b"/bin/sleep", [b"pgleader", b"100000"])
kids.append(pg)

with open(os.path.join(d, "pidfile"), "w") as f: f.write("%d\n" % kids[0])
with open(os.path.join(d, "pidfile2"), "w") as f: f.write("  %d junk" % kids[1])
with open(os.path.join(d, "pidfile3"), "w") as f: f.write("%dx" % kids[1])
with open(os.path.join(d, "info"), "w") as f: f.write("%d %d %d %d\n" % (os.getpid(), os.getsid(0), tp, pg))

def bye(*a):
    for k in kids:
        try: os.kill(k, signal.SIGKILL)
        except Exception: pass
    os._exit(0)
signal.signal(signal.SIGTERM, bye)
time.sleep(2)  # tempo para os comm/threads se ajustarem
with open(os.path.join(d, "ready"), "w") as f: f.write("ok\n")
while True: time.sleep(10**6)
