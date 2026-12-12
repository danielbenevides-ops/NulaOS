import os, sys, time, random, threading
d=sys.argv[1]; modo=sys.argv[2]
fs=sorted(os.listdir(d)); random.Random(7).shuffle(fs); fs=[os.path.join(d,f) for f in fs[:300]]
def evict():
    for f in fs:
        fd=os.open(f,os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED); os.close(fd)
def prefetch(lst):
    for f in lst:
        fd=os.open(f,os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_WILLNEED); os.close(fd)
if modo!="quente": evict(); time.sleep(1)
t0=time.perf_counter()
# lista "aprendida": os mesmos pedacos que o jogo leu da ultima vez (mesma semente)
plano=[]; r0=random.Random(3)
for f in fs:
    sz=os.path.getsize(f)
    for k in range(max(1,sz//(256<<10))):
        plano.append((f,r0.randrange(0,max(1,sz-(16<<10))) & ~4095))
def pf(lst):
    fds={}
    for f,o in lst:
        fd=fds.get(f) or fds.setdefault(f,os.open(f,os.O_RDONLY))
        os.posix_fadvise(fd,o,16<<10,os.POSIX_FADV_WILLNEED)
    for fd in fds.values(): os.close(fd)
if modo in("prefetch","exato"):
    if modo=="prefetch":
        ths=[threading.Thread(target=prefetch,args=(fs[i::4],)) for i in range(4)]
    else:
        ths=[threading.Thread(target=pf,args=(plano[i::8],)) for i in range(8)]
    for t in ths: t.start()
rnd=random.Random(3); n=0
for f in fs:
    fd=os.open(f,os.O_RDONLY); sz=os.fstat(fd).st_size
    os.posix_fadvise(fd,0,0,os.POSIX_FADV_RANDOM)   # padrao de pak: pedacos espalhados
    for k in range(max(1,sz//(256<<10))):
        off=rnd.randrange(0,max(1,sz-(16<<10))) & ~4095
        n+=len(os.pread(fd,16<<10,off))
    os.close(fd)
print(f"{modo:9s} {n>>20} MB em leituras de 16 KB espalhadas: {time.perf_counter()-t0:.2f} s")
