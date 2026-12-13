#!/usr/bin/env python3
"""findmnt: gera tabelas falsas (mountinfo e fstab) em /tmp/ul-fm e compara com o findmnt em C:
árvore, -l -r -P -J -n -y -a, -o (com +), -t, -O, -i, -S, -T, -M, argumentos, -d, -v, -c, -C,
--real/--pseudo, --tree, -f, -s/--fstab, -k, vários -F, linhas com erro, comentários, \\r, sem
\\n no fim, escapes \\040, UTF-8. Também roda casos com o /proc/self/mountinfo de verdade (sem a
coluna TID, que mostra o PID de cada processo).
O Rust roda com NULA_UL_COMPAT=2.39 (faz como o 2.39 daqui; o padrão dele é o 2.41 do Void).
Uso: python3 testes/findmnt_casos.py [quantidade_aleatória]   (padrão 1500)
     NULA_CONTA_C=1 também conta quantos casos o Rust passou pro C."""
import os
import random
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS, C_DIR

P = Placar("findmnt")
R = "/tmp/ul-fm"
subprocess.run(["rm", "-rf", R])
os.makedirs(R + "/real/sub")
os.makedirs(R + "/pasta")
os.symlink(R + "/real", R + "/link")
ENV = {"NULA_UL_COMPAT": "2.39"}
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))

TARGETS = ["/", "/proc", "/sys", "/dev", "/dev/pts", "/home", "/mnt/a\\040b", R + "/real", R + "/real/sub",
           R + "/link", "/nao/existe", "/proc/sys/fs/binfmt_misc", "/mnt/ação", "/x\\011y", "/run",
           "/run/user/1000", "/boot/efi", "/var//lib", "/srv/", "/tmp"]
SOURCES = ["/dev/sda1", "/dev/vda", "none", "proc", "tmpfs", "sysfs", "server:/exp", "/dev/disk/by-id/x",
           "/dev/mapper/vg-root", R + "/link", "//srv//share", "overlay", "a\\040b", "ç"]
FSTYPES = ["ext4", "xfs", "proc", "sysfs", "tmpfs", "nfs4", "cifs", "swap", "fuse.portal", "pidfs",
           "overlay", "btrfs", "vfat", "EXT4", "devpts", "cgroup2", "9p", "fuse.sshfs"]
VFS = ["rw,relatime", "ro,nosuid", "rw", "rw,noexec,relatime", "ro", "rw,nosuid,nodev,noexec,relatime"]
FSO = ["rw", "ro", "rw,errors=remount-ro", "size=10k,mode=755", "ro,data=ordered", "rw,relatime",
       "=bad,rw", "rw,\"q,x\",ro", "a\\,b,rw", "mode=620,ptmxmode=000"]
OPTF = ["", "shared:1", "master:3", "shared:2 master:1", "unbindable", "propagate_from:1", "shared:7 unbindable"]
ROOTS = ["/", "/", "/", "/sub", "/a\\040b", "//x"]


def mountinfo(n, bad=True):
    ids = rnd.sample(range(15, 99), n)
    if rnd.random() < 0.5:
        ids.sort()
    linhas = []
    for k, i in enumerate(ids):
        if k == 0:
            par = rnd.choice([1, 0, 2])
        else:
            par = rnd.choice(ids[:k]) if rnd.random() < 0.85 else rnd.choice([5, 6, 200])
        maj, mn = rnd.choice([(0, 0), (8, 1), (0, 21), (253, 0), (259, 3), (0, 5)])
        tgt = "/" if k == 0 else rnd.choice(TARGETS)
        of = rnd.choice(OPTF)
        src = rnd.choice(SOURCES)
        sep = " "
        if rnd.random() < 0.05:
            src = ""
            sep = "  "
        ln = f"{i} {par} {maj}:{mn} {rnd.choice(ROOTS)} {tgt} {rnd.choice(VFS)}{(' ' + of) if of else ''} - {rnd.choice(FSTYPES)}{sep}{src} {rnd.choice(FSO)}"
        if bad and rnd.random() < 0.04:
            ln = rnd.choice(["x y z", f"{i} {par} 8:1 / /x rw", f"{i} q 8:1 / /x rw - ext4 /d rw", "", "# comentário", "   ",
                             f"{i} {par} 8:1 / /x rw - ext4 /d", f"{i}\t{par}\t8:1\t/\t/tab\trw - ext4 /d rw"])
        if rnd.random() < 0.03:
            ln += "\r"
        linhas.append(ln)
    txt = "\n".join(linhas)
    if rnd.random() < 0.8:
        txt += "\n"
    return txt


def fstab(n):
    linhas = []
    if rnd.random() < 0.5:
        linhas.append("# /etc/fstab: tabela falsa")
    for k in range(n):
        src = rnd.choice(SOURCES + ["LABEL=raiz", "UUID=\"1234-ABCD\"", "PARTUUID=x", "FOO=bar"])
        tgt = rnd.choice(TARGETS + ["none"])
        ty = rnd.choice(FSTYPES)
        opts = rnd.choice(["defaults", "rw,noatime", "ro", "noauto,user", "rw,x-systemd.automount", "sw", "defaults,nofail", "size=10%"])
        campos = [src, tgt, ty, opts, str(rnd.choice([0, 1, 2])), str(rnd.choice([0, 1, 2]))]
        corte = rnd.choice([6, 6, 6, 5, 4, 3, 2])
        sep = rnd.choice([" ", "\t", "  ", " \t "])
        ln = sep.join(campos[:corte])
        if rnd.random() < 0.05:
            ln = rnd.choice(["/dev/x /y ext4 rw abc 1", "/dev/x /y ext4 rw 1 q", "  ", "#x", "/dev/x /y ext4 rw 99999999999999999999 1"])
        if rnd.random() < 0.05:
            ln = "  " + ln
        linhas.append(ln)
    return "\n".join(linhas) + ("\n" if rnd.random() < 0.85 else "")


def grava(nome, txt):
    p = os.path.join(R, nome)
    with open(p, "w", encoding="utf-8") as f:
        f.write(txt)
    return p


MI = [grava(f"mi{k}", mountinfo(rnd.randint(1, 22))) for k in range(14)]
MI.append(grava("mi_limpo", mountinfo(12, bad=False)))
MI.append(grava("mi_vazio", ""))
FS = [grava(f"fstab{k}", fstab(rnd.randint(1, 12))) for k in range(8)]
FS.append(grava("fstab_coment", "# só comentário\n\n"))
grava("procmounts", open("/proc/mounts").read())

COLS = ["SOURCE", "TARGET", "FSTYPE", "OPTIONS", "VFS-OPTIONS", "FS-OPTIONS", "OPT-FIELDS", "FSROOT", "ID",
        "PARENT", "MAJ:MIN", "TID", "PROPAGATION", "FREQ", "PASSNO", "target", "Maj:Min"]
RAROS = ["LABEL", "SIZE", "UUID", "SOURCES", "ACTION", "nada", "USE%"]
TIPOS = ["proc", "noproc", "ext4,xfs", "nofoo,bar", "", "tmpfs,nosysfs", "EXT4", "fuse.portal", "no", "noext4,xfs"]
OPTS = ["ro", "noatime", "rw,nosuid", "nofoo", "+ro", "size=10k", "no", "mode", "relatime", "", "rw,", "errors=remount-ro",
        "nosuid,noexec", "+", "=x", "q", "ro,noro"]
ALVOS = ["/", "/proc", "/sys", R + "/real", R + "/real/sub/", R + "/link", "/nao/existe", "/mnt/a b", "/var/lib",
         "/srv", "proc", "relativo", R + "/pasta", "/dev/pts", "//proc"]
ORIGENS = ["/dev/sda1", "none", "proc", "tmpfs", "8:1", "0:21", "253:0", "server:/exp", R + "/link",
           "/dev/vda", "x", "//srv/share", ""]


def args_aleatorios(tabs, fstab_mode):
    a = []
    for t in tabs:
        a += ["-F", t] if rnd.random() < 0.7 else ["--tab-file=" + t]
    if fstab_mode:
        a.append(rnd.choice(["-s", "--fstab"]))
    fmt = rnd.choice([[], [], ["-l"], ["-r"], ["-P"], ["-J"], ["--list"], ["--raw"], ["--pairs"], ["--json"], ["-J", "-l"], ["-rn"]])
    a += fmt
    for op, p in [("-n", .2), ("-a", .15), ("-y", .1), ("-u", .1), ("-i", .1), ("-v", .15), ("-c", .1), ("-C", .1),
                  ("-A", .05), ("--tree", .15), ("-f", .05), ("-k", .03), ("-b", .03)]:
        if rnd.random() < p:
            a.append(op)
    if rnd.random() < 0.1:
        a += ["-d", rnd.choice(["backward", "forward", "x"])]
    if rnd.random() < 0.08:
        a.append(rnd.choice(["--real", "--pseudo"]))
    if rnd.random() < 0.45:
        cs = rnd.sample(COLS, rnd.randint(1, 5))
        if rnd.random() < 0.05:
            cs.append(rnd.choice(RAROS))
        s = ",".join(cs)
        if rnd.random() < 0.3:
            s = "+" + s
        a += [rnd.choice(["-o", "--output"]), s]
    if rnd.random() < 0.2:
        a += ["-t", rnd.choice(TIPOS)]
    if rnd.random() < 0.2:
        a += ["-O", rnd.choice(OPTS)]
    r = rnd.random()
    if r < 0.12:
        a += ["-T", rnd.choice(ALVOS)]
    elif r < 0.18:
        a += ["-M", rnd.choice(ALVOS)]
    elif r < 0.3:
        a += ["-S", rnd.choice(ORIGENS)]
    elif r < 0.45:
        a.append(rnd.choice(ORIGENS + ALVOS))
        if rnd.random() < 0.3:
            a.append(rnd.choice(ALVOS))
    if rnd.random() < 0.02:
        a.append(rnd.choice(["-x", "--bogus", "-h", "-e", "-D", "-U", "-m"]))
    rnd.shuffle_ok = True
    return a


fixos = [
    [], ["-l"], ["-r"], ["-P"], ["-J"], ["-n"], ["-a"], ["-y", "-P"], ["-o", "TARGET,ID,PARENT,MAJ:MIN,PROPAGATION,FSROOT,OPT-FIELDS,VFS-OPTIONS,FS-OPTIONS"],
    ["-t", "proc"], ["-t", "noproc,sysfs"], ["-O", "ro"], ["-O", "nosuid,noexec"], ["/"], ["/proc"], ["-T", "/proc/self"],
    ["-M", "/proc"], ["-M", "/proc/self"], ["-S", "proc"], ["proc"], ["none", "/proc"], ["--real"], ["--pseudo"], ["--real", "-A"],
    ["-i", "-t", "proc"], ["-d", "backward"], ["-l", "-d", "backward"], ["-v", "-o", "SOURCE"], ["-c", "-o", "SOURCE"],
    ["-C", "-T", "/proc"], ["-k"], ["--kernel"], ["--tree", "-l"], ["-f", "-l"], ["-J", "-o", "ID,PARENT,TARGET"],
    ["-u", "-o", "+FSROOT"], ["-o", "FREQ,PASSNO,TARGET"], ["/nao/existe"], ["-T", "/nao/existe"], ["-T", "/usr/bin/ls"],
    ["-T", "."], ["-T", "relativo"], ["-n", "-r", "-o", "TARGET"], ["-J", "-t", "nada"], ["-t", "nada"], ["-o", "label"], ["-h"], ["-V"],
    ["-x"], ["--bogus"], ["-l", "-J"], ["-o", "TARGET,,SOURCE"], ["-o", ""], ["-o", "+"], ["--fi"], ["--ke"],
]
CONTA = os.environ.get("NULA_CONTA_C") == "1"
contaC = [0, 0]


def caso(a):
    P.caso("findmnt", a, env_extra=ENV)
    if CONTA:
        e = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "NULA_UTILLINUX_DEBUG": "1"}
        e.update(ENV)
        _, err, _ = roda(RS, ["findmnt"] + a, e)
        contaC[0] += 1
        contaC[1] += b"passando pro C" in err


# sistema de verdade (sem TID)
for a in fixos:
    if "TID" not in " ".join(a):
        caso(a)
# tabelas falsas: casos fixos em cada arquivo
for t in MI + FS + [R + "/procmounts"]:
    for a in fixos[:44]:
        caso(["-F", t] + a)
for t in FS[:4]:
    for a in [["-s"], ["-s", "-l"], ["-s", "-J"], ["-s", "-o", "+FREQ,PASSNO"], ["-s", "/proc"], ["-s", "-T", "none"],
              ["-s", "-S", "LABEL=raiz"], ["-s", "UUID=1234-ABCD"], ["-s", "-o", "VFS-OPTIONS"], ["-s", "-c"]]:
        caso(["-F", t] + a)
# erros de leitura e vários arquivos
for a in [["-F", "/nao/existe"], ["-F", R + "/pasta"], ["-s", "-F", "/nao/existe"], ["-s", "-F", R + "/pasta"],
          ["-F", MI[0], "-F", MI[1]], ["-F", MI[2], "-F", "/nao/existe"], ["-F", FS[0], "-F", MI[0]],
          ["-F", MI[3], "-F", FS[1], "-l"], ["-F", "/proc/self/mountinfo", "-o", "TARGET,ID"], ["-F", "/proc/mounts"],
          ["-F", "/proc/mounts", "-o", "+PROPAGATION,FREQ,TID"], ["-F", "/dev/null"], ["-s", "-F", "/dev/null"]]:
    caso(a)

N = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
for _ in range(N):
    r = rnd.random()
    if r < 0.55:
        tabs, fsm = [rnd.choice(MI)], False
    elif r < 0.75:
        tabs, fsm = [rnd.choice(FS)], rnd.random() < 0.7
    elif r < 0.82:
        tabs, fsm = rnd.sample(MI + FS, 2), False
    else:
        tabs, fsm = [], False
    a = args_aleatorios(tabs, fsm)
    if not tabs and "TID" in " ".join(a):
        continue
    caso(a)

if CONTA:
    print(f"(passaram pro C: {contaC[1]} de {contaC[0]} execuções)")
sys.exit(P.fim())
