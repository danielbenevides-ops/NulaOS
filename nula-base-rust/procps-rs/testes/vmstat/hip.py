import subprocess, itertools, sys
def pcts(d):
    u,n,s,i,w,q,sq,st,g,gn = d
    use=u+n; sys_=s+q+sq; idl=i; gue=g+gn
    div=use+sys_+idl+w+st
    if div==0: div=1; idl=1
    h=div>>1
    us = 0 if use<gue else use-gue
    f=lambda x: int((100*x+h)/div) if (100*x+h)>=0 else -int((-(100*x+h))/div)
    return [f(us),f(sys_),f(idl),f(w),f(st),f(gue)]
obs=[]
for seed in range(1, int(sys.argv[1])):
    D=f'/tmp/h{seed}'; subprocess.run(['rm','-rf',D]); subprocess.run(['python3','gen_vm.py',str(seed),D,'4'])
    for f in ['stat','vmstat','meminfo','uptime','diskstats']: open(f'{D}/{f}','a').close()
    out=subprocess.run(['./runvm.sh',D,'/usr/bin/vmstat','1','5'],capture_output=True,text=True).stdout.splitlines()
    rows=[list(map(int,open(f'{D}/{d}/stat').readline().split()[1:])) for d in ['init','snap1','snap2','snap3','snap4']]
    data=[l for l in out[2:] if l.strip() and not l.startswith('rc=')]
    for k in range(1,5):
        c=list(map(int,data[k].split()[-6:]))
        obs.append(([b-a for a,b in zip(rows[k-1],rows[k])], c))
print(len(obs),'obs')
good=[]
for S in range(1<<10):
    ok=True
    for d,c in obs:
        if any(d[j]<0 for j in range(10) if S>>j&1): dd=[0]*10
        else: dd=[max(0,x) for x in d]
        if pcts(dd)!=c: ok=False; break
    if ok: good.append([j for j in range(10) if S>>j&1])
print(good[:20], len(good))
bad=[(d,c,pcts([max(0,x) for x in d])) for d,c in obs if pcts([max(0,x) for x in d])!=c]
for b in bad[:8]: print(b)
