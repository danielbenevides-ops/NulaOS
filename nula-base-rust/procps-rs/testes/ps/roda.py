# Roda o ps do C e o de Rust com o mesmo pid (ns_last_pid) e compara. Uso (dentro de um pid namespace):
#   python3 -I roda.py DIR_C DIR_RUST CASOS_FILE   (cada linha de CASOS_FILE: argumentos separados por \x1f)
import os, sys, time, re, ctypes
ctypes.CDLL(None).prctl(15, b"roda-driver", 0, 0, 0)  # nome próprio: a linha deste script sai da comparação
dc, dr, casos = sys.argv[1], sys.argv[2], sys.argv[3]
PID = 300000 if sys.argv[4:5] == ["tty"] else 200000  # maior que todos os outros pids do teste
def run(dirp, args, env):
    with open("/proc/sys/kernel/ns_last_pid", "w") as f: f.write(str(PID - 1))
    rfd, wfd = os.pipe(); efd_r, efd_w = os.pipe()
    p = os.fork()
    if p == 0:
        os.chdir(dirp); os.dup2(wfd, 1); os.dup2(efd_w, 2)
        os.execve("./ps", ["ps"] + args, env)
    os.close(wfd); os.close(efd_w)
    out = b""; err = b""
    while True:
        c = os.read(rfd, 65536)
        if not c: break
        out += c
    while True:
        c = os.read(efd_r, 65536)
        if not c: break
        err += c
    os.close(rfd); os.close(efd_r)
    _, st = os.waitpid(p, 0)
    return p, out, err, os.waitstatus_to_exitcode(st)
tok = re.compile(rb"(^|\s)%d(\s|$)" % PID)
me = re.compile(rb"(^|\s)%d(\s|$)" % os.getpid())
def clean(o):
    # tira a linha do próprio ps (pid 900, sempre a última) e a deste script (CPU muda entre as rodadas)
    ls = o.split(b"\n")
    if ls and ls[-1] == b"": ls.pop()
    if any(tok.search(l) for l in ls):
        ls = [l for l in ls if not tok.search(l)]
    elif len(ls) > 1:
        ls = ls[:-1]
    return b"\n".join(l for l in ls if not me.search(l) and b"roda-driver" not in l and b"roda.py" not in l)
ok = bad = 0
if len(sys.argv) > 4 and sys.argv[4] == "tty":
    # rodando com terminal de controle (via script): um processo a mais no mesmo terminal
    if os.fork() == 0:
        os.execv("/bin/sleep", ["sleep-tty", "100000"])
    time.sleep(0.3)
    print("com terminal: %s" % os.ttyname(0))
for line in open(casos, "rb").read().split(b"\n"):
    if not line: continue
    loc, _, rest = line.partition(b"\x1e")
    args = [a.decode("utf-8", "surrogateescape") for a in rest.split(b"\x1f")] if rest else []
    env = {"PATH": "/usr/bin:/bin", "LANG": loc.decode(), "LC_ALL": loc.decode(), "TZ": "America/Sao_Paulo"}
    # o ps em Rust repassa ao C o que não faz: NULA_PS_C escolhe qual C (ex.: um 4.0.6 de teste)
    if "NULA_PS_C" in os.environ:
        env["NULA_PS_C"] = os.environ["NULA_PS_C"]
    for t in range(4):
        pc, oc, ec, rc_c = run(dc, args, env)
        pr, orr, er, rc_r = run(dr, args, env)
        same = pc == pr == PID and clean(oc) == clean(orr) and ec == er and rc_c == rc_r
        if same: break
        time.sleep(0.3)
    if same:
        ok += 1
    else:
        bad += 1
        print("DIFERENTE [%s] ps %s (pids %d/%d)" % (loc.decode(), " ".join(args), pc, pr))
        a = clean(oc).split(b"\n"); b = clean(orr).split(b"\n")
        n = 0
        for i in range(max(len(a), len(b))):
            x = a[i] if i < len(a) else b"<nada>"; y = b[i] if i < len(b) else b"<nada>"
            if x != y:
                print("  C: %r\n  R: %r" % (x[:220], y[:220])); n += 1
                if n >= 3: break
        if ec != er or rc_c != rc_r: print("  stderr/rc C=%r %d R=%r %d" % (ec[:200], rc_c, er[:200], rc_r))
print("ps: %d iguais, %d diferentes" % (ok, bad))
