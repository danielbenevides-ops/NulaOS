import os, sys, time, random, threading
d=sys.argv[1]; modo=sys.argv[2]
fs=sorted(os.listdir(d)); random.Random(7).shuffle(fs); fs=[os.path.join(d,f) for f in fs]
def evict():
    for f in fs:
        fd=os.open(f,os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED); os.close(fd)
def prefetch(lst):
    for f in lst:
        fd=os.open(f,os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_WILLNEED); os.close(fd)
if modo!="quente": evict(); time.sleep(1)
t0=time.perf_counter()
if modo=="prefetch":
    # 4 threads, intercaladas na ordem em que o jogo vai ler (lista aprendida da ultima vez)
    ths=[threading.Thread(target=prefetch,args=(fs[i::4],)) for i in range(4)]
    for t in ths: t.start()
n=0
for f in fs:
    with open(f,"rb",buffering=0) as h:
        while True:
            b=h.read(256<<10)
            if not b: break
            n+=len(b)
            e=time.perf_counter()+0.0001   # "descompactar" 0,1 ms por bloco de 256 KB
            while time.perf_counter()<e: pass
print(f"{modo:9s} carregou {n>>20} MB em {time.perf_counter()-t0:.2f} s")
