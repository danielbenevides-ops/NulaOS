# Gera a lista de casos pro roda.py (locale \x1e args separados por \x1f).
import sys
keys = ["%cpu","pcpu","%mem","pmem","args","command","cmd","comm","ucomm","ucmd","etime","etimes","f","flag","flags",
        "gid","egid","group","egroup","rgid","rgroup","lstart","ni","nice","nlwp","thcount","pgid","pgrp","pid","tgid",
        "ppid","sid","sess","session","tpgid","pri","priority","psr","rss","rssize","rsz","vsz","vsize","stat","s","state",
        "stime","start_time","start","time","cputime","bsdtime","times","cputimes","tt","tty","tname","uid","euid","user",
        "euser","uname","ruid","ruser","c","cls","class","policy","rtprio"]
base = [[], ["-e"], ["-A"], ["-ef"], ["-e", "-f"], ["-fe"], ["aux"], ["ax"], ["a"], ["x"], ["u"], ["au"], ["xu"], ["axu"],
        ["-p", "1"], ["-p", "1,2,3"], ["--pid", "1"], ["--pid=2"], ["-p1"], ["-p", "1", "-p", "2"], ["-p", "999999"],
        ["-p", "1 2"], ["-ef", "--no-headers"], ["-e", "--no-heading"], ["aux", "--no-headers"], ["-f"], ["-f", "-p", "1"],
        ["-e", "-p", "1"]]
sel = [["-e"], ["-p", "1,2"], []]
fmts = [",".join(keys[i:i+6]) for i in range(0, len(keys), 6)]
fmts += ["pid,comm", "pid comm", "pid=ID,comm=Nome do comando", "comm=", "pid=,comm=", "args,pid", "comm,pid,args",
         "user,ruser,group,rgroup", "args=", "pid,args=X", "%cpu,%mem,vsz,rss,comm", "stat,ni,pri,cls,rtprio,comm",
         "lstart,start,stime,etime,comm", "tty,tt,tname,comm", "uid,user,euid,ruid,comm", "pid,ppid,pgid,sid,tpgid,comm"]
extra = [["-o", "pid=", "-o", "comm"], ["-o", "pid", "-o", "comm="], ["-o", "pid=X", "-o", "comm=Y"], ["--format", "pid,comm"],
         ["--format=pid,user"], ["-opid,comm"], ["ax", "-o", "pid,comm"], ["x", "-o", "pid,stat,comm"], ["-e", "-o", "comm=a,b"],
         ["-e", "-o", "nada"], ["-e", "-o", ""], ["-e", "-o", "pid:10"], ["-e", "-o", "pid,,comm"], ["-L"], ["-eH"], ["-ejH"],
         ["--forest"], ["axjf"], ["-e", "--sort", "pid"], ["-ely"], ["-eF"], ["-o"], ["-p"], ["-p", "x"], ["-p", "0"],
         ["-p", "1,"], ["-e", "-o", "pid,wchan"], ["-C", "sleep"], ["-u", "root"], ["-e", "w"], ["axww"], ["-Z"], ["--help"],
         ["-V"], ["-e", "-x"], ["auxf"], ["aux", "-f"], ["u", "-o", "pid"], ["-f", "-o", "pid"], ["-ef", "-p", "1"], ["-T"],
         # 4.0.6: -p sozinho lê só os PIDs dados, na ordem dada
         ["-p", "3,1,2"], ["-p", "2,2"], ["-A", "-p", "3,1"], ["--pid", "3,2", "-f"], ["-p", "3", "-p", "1"],
         ["-p", "3,1", "-o", "pid,args"], ["-e", "--pid=2,1", "-o", "pid,pcpu,c,etimes,cls"]]
out = []
for loc in ("C", "C.UTF-8"):
    cases = list(base) + extra
    for s in sel:
        for f in fmts:
            cases.append(s + ["-o", f])
    for c in cases:
        out.append(loc.encode() + b"\x1e" + b"\x1f".join(a.encode() for a in c))
sys.stdout.buffer.write(b"\n".join(out) + b"\n")
