#!/usr/bin/env python3
"""Compara pkill/pidwait do C (procps-ng 4.0.6) com o nula-procps.

Cada caso roda num pid namespace NOVO e descartável (`unshare -p -f --mount-proc`): este mesmo
script vira o pid 1 lá dentro (o init do namespace não morre com sinal mandado de dentro), sobe
os alvos (testes/pkill/alvo-sinal), roda o pkill/pidwait e anota o que aconteceu com cada alvo
(saiu, morreu de qual sinal, parou, o que o tratador anotou). Nenhum sinal sai do namespace.
Os pids lá dentro são sempre os mesmos (1 = este script, 2.. = alvos), então dá pra comparar
byte a byte.

Uso: python3 -I compara-pkill.py DIR_C BIN_RUST ALVO [semente] [n_aleatorios]
  DIR_C: pasta com pkill e pidwait do C; BIN_RUST: nula-procps; ALVO: alvo-sinal compilado.
"""
import json
import os
import random
import signal
import subprocess
import sys
import time

PF = "/tmp/procps-pk-pidfile"
BINF = "/tmp/procps-pk-bin"

# (argv0, modo, ms, extras, env, setsid)
ALVOS = [
    ("alvo-pega", "c", 0, [], {"NULAX": "1", "PATH": "/bin"}, True),
    ("alvo-padrao", "d", 0, [], {"PATH": "/bin"}, True),
    ("alvo-ignora", "i", 0, [], {"NULAY": "a=b"}, False),
    ("alvo-thread", "t", 0, [], {}, False),
    ("sleep", "d", 0, ["x", "y"], {"NULAX": "2"}, False),
    ("tab\there", "c", 0, ["arg com espaço", "it's", ""], {}, False),
    ("Pega-Maiusc", "c", 0, [], {}, False),
    ("nome-bem-comprido-demais-x", "c", 0, [], {}, False),
    ("sai-logo", "d", 600, [], {}, False),
    ("sai-logo2", "c", 900, [], {}, False),
    ("acentuação", "c", 0, ["\udcff\x01ctl"], {}, False),
    ("zumbi", "d", 1, [], {}, False),
]


def dentro(binario, nome, args, alvo):
    """Roda como pid 1 dentro do namespace e imprime um JSON com o resultado."""
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    log = os.open("/tmp/procps-pk-log-%d" % os.getppid(), os.O_RDWR | os.O_CREAT | os.O_TRUNC, 0o600)
    procs = []
    for (a0, modo, ms, extras, env, novo_sid) in ALVOS:
        r, w = os.pipe()
        pid = os.fork()
        if pid == 0:
            os.close(r)
            if novo_sid:
                os.setsid()
            os.dup2(w, 1)
            if log == 3:
                os.set_inheritable(3, True)
            else:
                os.dup2(log, 3)
            argv = [os.fsencode(a0), modo.encode(), str(ms).encode()] + [os.fsencode(x) for x in extras]
            os.execve(alvo, argv, {k.encode(): v.encode() for k, v in env.items()})
        os.close(w)
        os.read(r, 3)
        os.close(r)
        procs.append(pid)
    # espera o zumbi virar Z
    z = procs[-1]
    for _ in range(200):
        try:
            with open("/proc/%d/stat" % z) as f:
                if ") Z " in f.read():
                    break
        except OSError:
            break
        time.sleep(0.005)
    e = dict(os.environ)
    p = subprocess.run([nome] + args, executable=binario, capture_output=True, env=e, timeout=None if nome != "pidwait" else 4)
    time.sleep(0.15)
    destinos = []
    for pid in procs:
        try:
            q, st = os.waitpid(pid, os.WNOHANG | os.WUNTRACED)
        except ChildProcessError:
            destinos.append("?")
            continue
        if q == 0:
            destinos.append("vivo")
        elif os.WIFSTOPPED(st):
            destinos.append("parado %d" % os.WSTOPSIG(st))
        elif os.WIFSIGNALED(st):
            destinos.append("sinal %d" % os.WTERMSIG(st))
        else:
            destinos.append("saiu %d" % os.WEXITSTATUS(st))
    os.lseek(log, 0, 0)
    anot = sorted(os.read(log, 1 << 20).decode(errors="replace").splitlines())
    os.close(log)
    for pid in procs:
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
    print(json.dumps({"rc": p.returncode, "out": p.stdout.decode("latin1"), "err": p.stderr.decode("latin1"),
                      "destinos": destinos, "anot": anot}))


def roda(binario, nome, args, alvo, loc):
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
    # o caminho do binário vai por arquivo: assim a linha de comando e o ambiente do pid 1 ficam
    # iguais nas duas rodadas (o pkill -f/-v e o --env enxergam o pid 1)
    with open(BINF, "w") as f:
        f.write(binario)
    cmd = ["unshare", "-p", "-f", "--mount-proc", sys.executable, "-I", os.path.abspath(__file__), "--dentro",
           nome, alvo] + args
    try:
        r = subprocess.run(cmd, capture_output=True, env=env, timeout=30)
    except subprocess.TimeoutExpired:
        return "TIMEOUT"
    return r.stdout.decode("latin1") + r.stderr.decode("latin1")


def casos(semente, n):
    k = []
    pk = lambda *a: k.append(("pkill", list(a)))
    pw = lambda *a: k.append(("pidwait", list(a)))
    # erros e ajuda (nada é morto)
    for a in (["-h"], ["--help"], ["-V"], [], ["-l", "x"], ["-9", "-z"], ["--signal", "FOO", "x"], ["-FOO", "x"],
              ["-a", "x"], ["-d,", "x"], ["-v", "x"], ["-w", "x"], ["x", "y"], ["-L", "x"], ["-n", "-o", "x"],
              ["-q"], ["--queue"], ["-e"], ["--quiet", "-l", "x"], ["--quiet", "-a", "x"], ["-F", "/nao/existe"],
              ["-p", "abc"], ["-p", ""], ["-u", "naoexiste"], ["--nslist", "foo", "x"], ["-i", "-i", "x"],
              ["--signal", "4294967296", "x"], ["--signal=", "x"], ["-SIGFOO", "x"], ["-RTMAX-99", "x"]):
        pk(*a)
    for a in (["-h"], ["-V"], [], ["-l"], ["-a", "x"], ["-q", "1", "x"], ["-m", "x"], ["-Q", "x"], ["-9", "x"],
              ["-i", "-i", "x"], ["--signal", "FOO", "x"], ["x", "y"]):
        pw(*a)
    # sinais e seleções
    sinais = [[], ["-9"], ["-HUP"], ["-SIGUSR1"], ["-usr2"], ["-STOP"], ["-0"], ["-15"], ["-RTMIN+3"],
              ["-RTMAX-1"], ["-64"], ["-31"], ["-CLD"], ["-IO"], ["--signal", "2"], ["--signal", "INT"],
              ["--signal", "65"], ["-q", "7", "-USR2"], ["--queue=-3"], ["-1", "-q", "2147483647"], ["-CONT"]]
    sel = [["alvo"], ["^alvo-p"], ["-x", "sleep"], ["-i", "pega"], ["-f", "it's"], ["-f", "x y"], ["-n", "alvo"],
           ["-o", "alvo"], ["-s", "2"], ["-g", "3"], ["-P", "1"], ["-p", "2,3,9"], ["-u", "0", "-x", "Pega-Maiusc"],
           ["-U", "root", "sai"], ["-r", "Z"], ["--env", "NULAX"], ["--env", "NULAX=2"], ["-H", "alvo"],
           ["-H"], ["-x", "nome-bem-compri"], ["nome-bem-comprido-demais"], ["-f", "nome-bem-comprido-demais"],
           ["--ns", "1", "alvo"], ["--cgroup", "/", "alvo"], ["-O", "0", "alvo"], ["-O", "100", "alvo"],
           ["-t", "?", "sleep"], ["-A", "alvo"], ["--lightweight", "alvo-thread"], ["-v", "alvo"], ["-c", "alvo"],
           ["-e", "alvo"], ["-e", "-c", "alvo"], ["-e", "-Q", "tab"], ["-e", "-Q", "-a", "tab"], ["-e", "-l", "Pega"],
           ["-e", "-a", "-f", "it"], ["-e", "-v", "alvo"], ["-e", "-s", "3"], ["-c", "zzzz"], ["-e", "zzzz"],
           ["-F", PF], ["-F", PF, "-e", "-c"], ["-F", PF, "-p", "3"], ["-m", "-9", "alvo-padrao"], ["-m", "alvo-ignora"],
           ["-e", "acentu"], ["-e", "-a", "acentu"], ["-e", "-Q", "-a", "acentu"], ["-e", "-r", "Z"], ["-x", "zumbi"],
           ["--echo", "--list-full", "-f", "sai"], ["-i", "-x", "PEGA-MAIUSC"], ["-e", "-i", "-v", "-x", "a"]]
    for s in sinais:
        for t in sel[:12]:
            pk(*(s + t))
    for t in sel:
        pk(*t)
        pk("-e", "-USR1", *t)
    # pidwait: só espera alvos que saem sozinhos
    for a in (["sai-logo"], ["-e", "sai-logo"], ["-c", "sai"], ["-e", "-c", "-f", "sai"], ["zzz"], ["-c", "zzz"],
              ["-e", "-x", "sai-logo2"], ["-x", "zumbi"], ["-e", "-r", "Z"], ["-e", "-Q", "sai"], ["-e", "-a", "sai"],
              ["-e", "-l", "sai"], ["--echo", "-n", "sai"], ["-o", "-e", "sai"], ["-p", "10,11", "-e"],
              ["-F", PF, "-e"], ["-e", "-P", "1", "-x", "sai.*"], ["--quiet", "sai"], ["-e", "-i", "SAI-LOGO2"],
              ["-e", "nome-bem-comprido-demais"]):
        pw(*a)
    rnd = random.Random(semente)
    for _ in range(n):
        s = rnd.choice(sinais)
        t = rnd.choice(sel)
        extra = rnd.choice([[], ["-e"], ["-c"], ["-e", "-c"], ["-i"], ["-f"], ["-n"], ["-o"], ["-A"]])
        pk(*(extra + s + t))
    return k


def main():
    if sys.argv[1] == "--dentro":
        with open(BINF) as f:
            binario = f.read()
        dentro(binario, sys.argv[2], sys.argv[4:], sys.argv[3])
        return
    dir_c, rust, alvo = sys.argv[1], sys.argv[2], sys.argv[3]
    semente = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    n = int(sys.argv[5]) if len(sys.argv) > 5 else 100
    with open(PF, "w") as f:
        f.write("3\n")
    ok = ruim = 0
    for loc in ("C", "C.UTF-8"):
        for nome, args in casos(semente, n):
            c = roda(os.path.join(dir_c, nome), nome, args, alvo, loc)
            r = roda(rust, nome, args, alvo, loc)
            if c == r:
                ok += 1
            else:
                ruim += 1
                print("DIFERENTE (%s): %s %s" % (loc, nome, " ".join(args)))
                print("  C:   " + c[:600].rstrip())
                print("  RS:  " + r[:600].rstrip())
    print("iguais: %d  diferentes: %d" % (ok, ruim))


main()
