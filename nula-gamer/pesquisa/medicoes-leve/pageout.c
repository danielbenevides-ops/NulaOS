// Manda pro zram a memória anônima de um processo parado, de fora, com process_madvise(MADV_PAGEOUT)
// (o que o Android faz com apps em segundo plano). Uso: pageout <pid> [cold]
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <time.h>
#ifndef MADV_COLD
#define MADV_COLD 20
#endif
#ifndef MADV_PAGEOUT
#define MADV_PAGEOUT 21
#endif
int main(int c,char**v){ int pid=atoi(v[1]); int adv=(c>2&&!strcmp(v[2],"cold"))?MADV_COLD:MADV_PAGEOUT;
  int pfd=syscall(434,pid,0); if(pfd<0){perror("pidfd_open");return 1;}
  char p[64]; sprintf(p,"/proc/%d/maps",pid); FILE*f=fopen(p,"r"); char l[512]; struct iovec iv[512]; int n=0; long tot=0, feito=0;
  struct timespec a,b; clock_gettime(CLOCK_MONOTONIC,&a);
  while(fgets(l,sizeof l,f)){ unsigned long s,e; char perm[8]; unsigned long off; char dev[16]; unsigned long ino; char path[300]="";
    sscanf(l,"%lx-%lx %7s %lx %15s %lu %299s",&s,&e,perm,&off,dev,&ino,path);
    if(ino!=0 || perm[3]!='p' || perm[1]!='w') continue;            // só anônima privada gravável
    if(path[0] && strcmp(path,"[heap]")) continue;                 // pula [stack], [vvar] etc.
    iv[n].iov_base=(void*)s; iv[n].iov_len=e-s; tot+=e-s; n++;
    if(n==512){ long r=syscall(440,pfd,iv,n,adv,0); if(r>0) feito+=r; n=0; } }
  if(n){ long r=syscall(440,pfd,iv,n,adv,0); if(r>0) feito+=r; else perror("process_madvise"); }
  clock_gettime(CLOCK_MONOTONIC,&b);
  printf("faixas_MB=%ld processadas_MB=%ld tempo_ms=%.1f\n",tot>>20,feito>>20,(b.tv_sec-a.tv_sec)*1e3+(b.tv_nsec-a.tv_nsec)/1e6); return 0; }
