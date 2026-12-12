"""Roda o nula-ascii num pty de 40x120, mexe nele e mede RAM/CPU parado."""
import os, pty, sys, time, select, fcntl, termios, struct
import pyte

BIN = sys.argv[1]
IDLE = int(sys.argv[2]) if len(sys.argv) > 2 else 30
L, C = 40, 120
tela = pyte.Screen(C, L); fluxo = pyte.ByteStream(tela)

pid, fd = pty.fork()
if pid == 0:
    os.environ["SHELL"] = "/bin/sh"; os.environ["PS1"] = "$ "
    os.execv(BIN, [BIN])
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", L, C, 0, 0))
os.kill(pid, 28)

def bombeia(seg):
    fim = time.time() + seg
    while time.time() < fim:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            try: fluxo.feed(os.read(fd, 65536))
            except OSError: return
def manda(b, seg=0.4): os.write(fd, b); bombeia(seg)
def mostra(t):
    print(f"--- {t} ---"); [print(l.rstrip()) for l in tela.display if l.strip()]

def st(p):
    s = open(f"/proc/{p}/stat").read().split(")")[1].split()
    return int(s[11]) + int(s[12])
def rss(p):
    for l in open(f"/proc/{p}/status"):
        if l.startswith(("VmRSS", "RssAnon", "RssFile")): print("   ", l.strip())
    return
def ctx(p):
    d = {}
    for l in open(f"/proc/{p}/status"):
        if "ctxt" in l: k, v = l.split(":"); d[k] = int(v)
    return d

bombeia(1.0)
manda(b"echo ola nula; seq 1 5\r", 0.8)
manda(b"\x01c", 0.8); manda(b"printf '\\033[31mvermelho\\033[0m ok\\n'\r", 0.8)
manda(b"\x01c", 0.8); manda(b"uname -s\r", 0.8)
mostra("3 janelas")
manda(b"\x01x", 0.8); manda(b"\x01p", 0.5)
mostra("depois de fechar uma e voltar o foco")
# carga: muita saída
t0 = st(pid); a = time.time()
manda(b"seq 1 200000\r", 0.1); bombeia(6)
print(f"seq 1..200000: CPU do nula-ascii {(st(pid)-t0)/os.sysconf('SC_CLK_TCK'):.2f} s")
manda(b"clear\r", 0.5)
bombeia(1)
print("RAM com 2 janelas (shell):"); rss(pid)
c0 = ctx(pid); t0 = st(pid)
bombeia(IDLE)
c1 = ctx(pid)
print(f"Parado {IDLE}s: {st(pid)-t0} ticks de CPU, acordou {c1['voluntary_ctxt_switches']-c0['voluntary_ctxt_switches']} vezes")
rss(pid)
manda(b"\x01q", 0.5)
try: os.waitpid(pid, 0); print("saiu ok")
except Exception as e: print(e)
