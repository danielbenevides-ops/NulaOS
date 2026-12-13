#!/usr/bin/env python3
"""logger: compara o Rust com o logger do util-linux em C, SÓ com sockets Unix de teste.

- 2.41.4 (o do Void): misc-utils/logger.c do v2.41.4 compilado em /tmp/ul2-ref/src241 (sem systemd);
- 2.39.3: /usr/bin/logger do Ubuntu, contra o Rust com NULA_UL_COMPAT=2.39 (sem --journald).

Nunca escreve no syslog da máquina: todo caso leva -u com um socket desta pasta (/tmp/ul2-log).
Casos sem -u só rodam se /dev/log NÃO existir (aí os dois falham do mesmo jeito). Nada de -n (rede).

O script se reexecuta dentro de `unshare -p -f --mount-proc`: o --id com pid de outro processo
(que faz o logger mandar SCM_CREDENTIALS e chamar kill(pid, 0), sem sinal) só vê processos deste
teste.

Um servidor (thread) escuta num socket DGRAM e num STREAM, com SO_PASSCRED; cada execução grava
o que chegou (datagramas com o pid das credenciais, e o fluxo inteiro de cada conexão). Compara
stdout, stderr, código de saída e o que chegou nos sockets. Horas (rfc3164 e rfc5424, mantendo a
zona), syncAccuracy e o pid do processo são normalizados; a hora do Rust é conferida com a do
relógio. LC_ALL=C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&- e <&-.

Variáveis: NULA_LOG_C241, NULA_LOG_C239, NULA_RS, NULA_SEMENTE (4444), NULA_N (800), NULA_VERBOSO.
"""
import array
import os
import random
import re
import select
import socket
import subprocess
import sys
import threading
import time

if os.environ.get("NULA_LOG_NS") != "1":
    os.environ["NULA_LOG_NS"] = "1"
    os.execvp("unshare", ["unshare", "-p", "-f", "--mount-proc", sys.executable] + sys.argv)

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

W = "/tmp/ul2-log"
C241 = os.environ.get("NULA_LOG_C241", "/tmp/ul2-log/logger241")
C239 = os.environ.get("NULA_LOG_C239", "/usr/bin/logger")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
random.seed(int(os.environ.get("NULA_SEMENTE", "4444")))
N = int(os.environ.get("NULA_N", "800"))
SEM_DEVLOG = not os.path.lexists("/dev/log")

os.makedirs(W, exist_ok=True)
for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    os.makedirs(f"{W}/{d}", exist_ok=True)
    l = f"{W}/{d}/logger"
    if os.path.lexists(l):
        os.unlink(l)
    os.symlink(alvo, l)

SD = f"{W}/sd"   # DGRAM
SS = f"{W}/ss"   # STREAM
for p in (SD, SS):
    if os.path.lexists(p):
        os.unlink(p)
ARQ = f"{W}/arquivo"
with open(ARQ, "wb") as f:
    f.write(b"linha 1\n\nlinha 3\n<13>com pri\n")
LONGO = W + "/" + "x" * 120
NAO = f"{W}/nao-existe"

SO_PASSCRED = 16
SCM_CREDENTIALS = 2

ds = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
ds.setsockopt(socket.SOL_SOCKET, SO_PASSCRED, 1)
ds.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4 << 20)
ds.bind(SD)
ls = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
ls.bind(SS)
ls.listen(64)

trava = threading.Lock()
recebido = []      # [tipo, dados, pid_cred]
conexoes = {}      # sock -> índice em recebido
acorda_r, acorda_w = os.pipe()
pronto = threading.Event()


def le_dgram():
    dados, anc, _, _ = ds.recvmsg(1 << 22, socket.CMSG_SPACE(12), socket.MSG_DONTWAIT)
    pid = None
    for lvl, tp, d in anc:
        if lvl == socket.SOL_SOCKET and tp == SCM_CREDENTIALS:
            pid = array.array("i", d[:4])[0]
    recebido.append(["D", dados, pid])


def aceita():
    c, _ = ls.accept()
    recebido.append(["S", b"", None])
    conexoes[c] = len(recebido) - 1


def le_conexao(s):
    d = s.recv(1 << 20)
    if d:
        recebido[conexoes[s]][1] += d
    else:
        del conexoes[s]
        s.close()


def servidor():
    while True:
        r, _, _ = select.select([ds, ls, acorda_r] + list(conexoes), [], [])
        with trava:
            for s in r:
                if s is ds:
                    le_dgram()
                elif s is ls:
                    aceita()
                elif s == acorda_r:
                    os.read(acorda_r, 1)
                    # o processo já saiu: esvazia tudo o que ele deixou
                    while True:
                        try:
                            le_dgram()
                        except BlockingIOError:
                            break
                    ls.setblocking(False)
                    while True:
                        try:
                            aceita()
                        except BlockingIOError:
                            break
                    ls.setblocking(True)
                    for c in list(conexoes):
                        c.setblocking(True)
                        while c in conexoes:
                            le_conexao(c)
                    pronto.set()
                elif s in conexoes:
                    le_conexao(s)


threading.Thread(target=servidor, daemon=True).start()


def pega():
    pronto.clear()
    os.write(acorda_w, b"x")
    pronto.wait(20)
    with trava:
        r = [tuple(x) for x in recebido]
        recebido.clear()
    return r


MESES = "Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec"
R3164 = re.compile(rb"(?:%s) [ 0-9]\d \d\d:\d\d:\d\d" % MESES.encode())
R5424 = re.compile(rb"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}")
RACC = re.compile(rb'syncAccuracy="\d+"')
horas_rs = []


def normaliza(b, pid, quem):
    if quem == "rs":
        horas_rs.extend(R3164.findall(b) + R5424.findall(b))
    b = R3164.sub(b"HORA3164", b)
    b = R5424.sub(b"HORA5424", b)
    b = RACC.sub(b'syncAccuracy="N"', b)
    ps = str(pid).encode()
    b = b.replace(b"[" + ps + b"]", b"[PID]").replace(b" " + ps + b" ", b" PID ")
    return b


def roda(exe, argv, env, stdin, modo):
    sai_out = sai_err = subprocess.PIPE
    full = None
    pre = None
    if modo == "full1":
        full = open("/dev/full", "wb")
        sai_out = full
    elif modo == "full2":
        full = open("/dev/full", "wb")
        sai_err = full
    elif modo == "fecha1":
        pre = lambda: os.close(1)
    elif modo == "fecha2":
        pre = lambda: os.close(2)
    elif modo == "fecha0":
        pre = lambda: os.close(0)
    try:
        p = subprocess.Popen(argv, executable=exe, env=env, stdin=subprocess.PIPE if modo != "fecha0" else None,
                             stdout=sai_out, stderr=sai_err, preexec_fn=pre)
        try:
            out, err = p.communicate(stdin if modo != "fecha0" else None, timeout=20)
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            return (b"", b"TIMEOUT", -999, ())
        rec = pega()
        out = normaliza(out or b"", p.pid, "")
        err = normaliza(err or b"", p.pid, os.path.basename(os.path.dirname(exe)))
        rec2 = tuple((t, normaliza(d, p.pid, os.path.basename(os.path.dirname(exe))),
                      "SELF" if c == p.pid else c) for t, d, c in rec)
        return (out, err, p.returncode, rec2)
    finally:
        if full:
            full.close()


iguais = total = difs = 0


def caso(args, stdin=b"", modos=("normal",), versoes=("241", "239"), tz=None):
    global iguais, total, difs
    for ver in versoes:
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": f"{W}/c{ver}"}
                if tz:
                    env["TZ"] = tz
                if ver == "239":
                    env["NULA_UL_COMPAT"] = "2.39"
                argv = ["logger"] + list(args)
                rc = roda(f"{W}/c{ver}/logger", argv, env, stdin, modo)
                rr = roda(f"{W}/rs/logger", argv, env, stdin, modo)
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 20:
                        print(f"DIFERENTE [{ver} {loc} {modo} TZ={tz}] {argv!r} stdin={stdin[:80]!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída", "sockets")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:900])
                                print(f"  {n} RS: {rr[k]!r}"[:900])


SOCKS = [["-u", SD], ["-u", SS], ["-u", SD, "-d"], ["-u", SS, "-T"], ["-u", SD, "-T"], ["-u", SS, "-d"],
         ["--socket", SD], ["--socket=" + SS], ["-u", NAO], ["-u", ARQ], ["-u", LONGO], ["-u", ""],
         ["-u", W], ["-u", SD, "--socket-errors=on"], ["-u", NAO, "--socket-errors=off"],
         ["-u", NAO, "--socket-errors", "on"], ["-u", SS, "--socket-errors=xyz"]]
SOCKS_BONS = [s for s in SOCKS[:8]]
FORMAS = [[], ["--rfc3164"], ["--rfc5424"], ["--rfc5424=notime"], ["--rfc5424=notq"], ["--rfc5424=nohost"],
          ["--rfc5424=notime,nohost"], ["--rfc5424=notq,nohost"], ["--rfc5424=xx,notq"], ["--rfc5424="],
          ["--rfc5424", "--rfc3164"], ["--rfc3164", "--rfc5424=nohost"]]
PRIS = ["user.notice", "local7.debug", "kern.err", "mark.info", "daemon.warning", "auth.crit", "security.alert",
        "authpriv.emerg", "cron.panic", "user.none", "8.3", "0.7", "128.6", "4294967304.1", "foo.info",
        "user.foo", ".info", "user.", "info", "7", "13", "LOCAL0.INFO", "Err", "syslog.error", "1.err", "-1",
        "user.99999999999999999999", "local1.warn", "ftp.debug", "news.notice", "x.y.z", "user.info.x"]
EXTRAS = [[], ["-i"], ["--id"], ["--id=4242"], ["--id=1"], ["--id=0"], ["-t", "tag"], ["-t", ""],
          ["--tag=" + "T" * 60], ["-t", "a b"], ["-s"], ["-s", "-i"], ["--no-act"], ["--no-act", "-s"],
          ["--octet-count"], ["--octet-count", "-s"], ["--msgid", "M1"], ["--msgid=a b"], ["--msgid", ""],
          ["--sd-id", "x@32473", "--sd-param", 'a="b"'], ["--sd-id", "timeQuality", "--sd-param", 'isSynced="0"'],
          ["--sd-id", "origin"], ["--sd-id", "x@1.2.3", "--sd-param", 'k="v"', "--sd-param", 'k2="v\\"2"'],
          ["--sd-id", "a@1", "--sd-id", "b@2", "--sd-param", 'p="q"'], ["-S", "10"], ["-S", "1"], ["-S", "1K"],
          ["-S", "3"], ["--size=0x20"], ["-e"], ["-p", "local3.info"], ["--priority=auth.debug"]]
MSGS = [["ola"], ["ola", "mundo"], [""], ["", "a"], ["a", ""], ["\nnova"], ["linha\n"], ["acentuação ç"],
        ["x" * 50, "y" * 30], ["tab\tfim"], ["%s %d %n"], ["<13>pri"], ["a", "b", "c", "d", "e", "f"]]
ENTRADAS = [b"", b"uma\n", b"uma\nduas\n", b"\n\n\n", b"sem fim", b"a\n\nb\n", b"<13>pri\n<999>x\n<>v\n<abc\n",
            b"<7>a\n<191>b\n<192>c\n<0>d\n<\n<1", b"x" * 3000 + b"\n", b"nul\x00meio\nok\n", b"\r\nct\x01\n",
            b"<<13>>dup\n", b"<00013>zeros\n", b"<13", b"<1912>a\n"]

# 1. sorteio: socket x forma x extras x prioridade x mensagem (linha de comando ou stdin)
for _ in range(N):
    a = list(random.choice(SOCKS_BONS)) + random.choice(FORMAS) + random.choice(EXTRAS)
    if random.random() < 0.4:
        a += ["-p", random.choice(PRIS)]
    if random.random() < 0.3:
        a += ["--prio-prefix"]
    if random.random() < 0.5:
        caso(a + random.choice(MSGS))
    else:
        caso(a, stdin=random.choice(ENTRADAS))

# 2. todas as prioridades, todos os sockets, todas as formas
for p in PRIS:
    caso(["-u", SD, "-p", p, "msg"])
    caso(["-u", SS, "--priority", p, "--rfc5424", "msg"])
for s in SOCKS:
    caso(s + ["msg"])
    caso(s + ["-s", "msg"])
    caso(s + ["--no-act", "msg"])
    caso(s, stdin=b"a\nb\n")
for fm in FORMAS:
    for s in SOCKS_BONS[:4]:
        caso(s + fm + ["-i", "-t", "tg", "m"])
        caso(s + fm + ["--octet-count", "-s", "m"], stdin=b"")
        caso(s + fm + ["--msgid", "ID", "-e"], stdin=b"a\n\nb\n")

# 3. stdin com --prio-prefix, -e, -S e -f
for ent in ENTRADAS:
    for ex in ([], ["--prio-prefix"], ["--prio-prefix", "-p", "local4.err"], ["-e"], ["-e", "--prio-prefix"],
               ["-S", "4", "--prio-prefix"], ["-S", "2", "--prio-prefix"], ["-S", "1", "--prio-prefix"],
               ["-S", "5"], ["-s", "--octet-count"], ["-u", SS]):
        caso(["-u", SD] + ex, stdin=ent)
for ex in ([], ["--prio-prefix"], ["-e"], ["-f", NAO], ["-f", W], ["-f", ARQ, "msg"], ["-f", NAO, "-f", ARQ]):
    caso(["-u", SD, "-f", ARQ] + ex)
    caso(["-u", SD, "-f", ARQ] + ex, stdin=b"nao lido\n")
caso(["-u", SD, "-f", ARQ], modos=("fecha0",))
caso(["-u", SD], modos=("fecha0",))
caso(["-u", SD, "-f", "/dev/null"], modos=("fecha0",))

# 4. dados estruturados e erros de opção
SDIDS = ["x@1", "x@32473", "timeQuality", "origin", "meta", "foo", "@1", "x@", "x@a", "x@1.", "x@1.2", "x@.1",
         "a b@1", "a=b@1", 'a"b@1', "a[b@1", "a@b@1", "x@1..2", "\x01@1", "ção@1", "x@12345678901234567890"]
SDPARS = ['a="b"', 'a=""', 'a="b', 'a=b"', '="b"', 'a="b"c', 'a="b]"', 'a="b\\]"', 'a="b\\"c"', 'a="b\\\\"',
          'a="b\\x"', 'a="b\\"', 'a="]"', 'a = "b"', 'a="b" ', 'a="[b]"', 'a="b\\[c"', 'a"="b"', 'ab', 'a="b"="c"']
for i in SDIDS:
    caso(["-u", SD, "--rfc5424", "--sd-id", i, "--sd-param", 'k="v"', "m"])
for p in SDPARS:
    caso(["-u", SD, "--rfc5424", "--sd-id", "x@1", "--sd-param", p, "m"])
    caso(["-u", SD, "--rfc3164", "--sd-param", p, "m"])
caso(["-u", SD, "--sd-id", "x@1", "--sd-id", "x@1", "m"])
caso(["-u", SD, "--rfc5424", "--sd-id", "timeQuality", "m"])
caso(["-u", SD, "--rfc5424", "--sd-id", "timeQuality", "--sd-param", 'tzKnown="0"', "m"])
caso(["-u", SD, "--rfc5424=notq", "--sd-id", "a@1", "--sd-param", 'x="1"', "--sd-id", "b@2", "m"])
for args in (["-z", "m"], ["--nada", "m"], ["-p"], ["-p", "", "m"], ["--id=abc", "m"], ["--id=-1", "m"],
             ["--id=", "m"], ["--id=99999999999", "m"], ["--id=4294967297", "m"], ["-S", "abc", "m"],
             ["-S", "-1", "m"], ["-S", "", "m"], ["-S", "1.5K", "m"], ["-S", "99999999999999999999", "m"],
             ["-S", "1Q", "m"], ["-t"], ["-u"], ["--socket-errors"], ["--msgid"], ["--sd-id"], ["--rfc5"],
             ["--rfc", "m"], ["--no", "m"], ["--octet", "m"], ["--", "-p", "x"], ["-P", "514", "m"], ["-i", "-i", "m"],
             ["-isu" + SD, "m"], ["-st", "tg", "m"], ["-eu", SD]):
    caso(["-u", SD] + args)

# 5. mensagens grandes (DGRAM grande demais, várias linhas, corte)
GRANDE = "g" * 120000
for ex in ([], ["-S", "400000"], ["-S", "400000", "-d"], ["-S", "400000", "-T"], ["-S", "100"], ["-S", "100000"]):
    caso(["-u", SD] + ex + [GRANDE])
    caso(["-u", SS] + ex + [GRANDE, "fim"])
    caso(["-u", SD] + ex, stdin=(GRANDE * 3 + "\nx\n").encode())
caso(["-u", SD, "-S", "20"] + ["palavra%d" % k for k in range(200)])
caso(["-u", SS, "-S", "64"] + ["p%d" % k for k in range(500)])

# 6. fusos horários
for tz in ("UTC", "America/Sao_Paulo", "Asia/Kolkata", "Pacific/Chatham", "XYZ-3:15", "ABC+11", "Nada/Existe", ""):
    for fm in ([], ["--rfc3164"], ["--rfc5424"], ["--rfc5424=notq"]):
        caso(["-u", SD] + fm + ["m"], tz=tz)

# 7. sem -u (só quando /dev/log não existe)
if SEM_DEVLOG:
    for args in (["m"], ["-s", "m"], ["--no-act", "m"], ["--socket-errors=on", "m"], ["-d", "m"]):
        caso(args)

# 8. saída cheia ou fechada
TODOS = ("normal", "full1", "full2", "fecha1", "fecha2")
for args, entrada in ((["-u", SD, "m"], b""), (["-u", SD, "-s", "m"], b""), (["-u", SS, "-s", "--no-act", "m"], b""),
                      (["-u", NAO, "-s", "m"], b""), (["-u", NAO, "m"], b""), (["-u", SD, "-z"], b""),
                      (["-u", SD, "-s"], b"a\nb\n"), (["-u", SS, "-s", "--rfc5424"], b"a\n"),
                      (["-u", SD, "-p", "x.y", "m"], b""), (["-u", SD, "-f", NAO], b""),
                      (["-u", SD, "-f", ARQ, "-s", "m"], b""), (["-u", SS, "-T", "-s", "-i", "m"], b"")):
    caso(args, stdin=entrada, modos=TODOS)

# a hora do Rust tem de ser a do relógio (o teste normaliza as horas)
import calendar
horas_ok = 0
for tz, fm in (("UTC", "--rfc5424"), ("UTC", "--rfc3164"), ("Asia/Kolkata", "--rfc5424"), ("ABC+11", "--rfc5424")):
    for _ in range(5):
        t0 = time.time()
        p = subprocess.run([f"{W}/rs/logger", "-u", NAO, "--socket-errors=off", "-s", fm, "m"],
                           env={"TZ": tz, "LC_ALL": "C"}, capture_output=True)
        t1 = time.time()
        txt = p.stderr.decode()
        if fm == "--rfc5424":
            m = re.search(r"(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)\.(\d{6})([+-])(\d\d):(\d\d)", txt)
            g = m.groups()
            off = (int(g[8]) * 3600 + int(g[9]) * 60) * (1 if g[7] == "+" else -1)
            t = calendar.timegm(tuple(int(x) for x in g[:6])) + int(g[6]) / 1e6 - off
            esperado = {"UTC": 0, "Asia/Kolkata": 19800, "ABC+11": -39600}[tz]
            ok = t0 - 0.01 <= t <= t1 + 0.01 and off == esperado
        else:
            m = re.search(r"([A-Z][a-z]{2}) +(\d+) (\d\d):(\d\d):(\d\d)", txt)
            esp = time.gmtime(t0)
            ok = m and int(m.group(2)) == esp.tm_mday and abs(int(m.group(3)) * 3600 + int(m.group(4)) * 60 +
                                                          int(m.group(5)) - (t0 % 86400)) <= 2
        if ok:
            horas_ok += 1
        else:
            print("HORA ERRADA", tz, fm, txt)
total += 1
if horas_ok == 20:
    iguais += 1
print(f"logger: {iguais}/{total} casos iguais ao C ({len(horas_rs)} horas do Rust vistas)")
sys.exit(0 if iguais == total else 1)
