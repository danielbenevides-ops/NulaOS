#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <signal.h>
#include <unistd.h>
#include <sys/mman.h>
static long ns(void){struct timespec a;clock_gettime(CLOCK_MONOTONIC,&a);return a.tv_sec*1000000000L+a.tv_nsec;}
static volatile int go=0; static void h(int s){go=1;}
static size_t SZ=1UL<<30;
static double bench(uint64_t*p){ size_t n=SZ/8; uint64_t x=88172645463325252ULL, s=0; long t=ns();
  for(long i=0;i<20000000;i++){ x^=x<<13;x^=x>>7;x^=x<<17; s+=p[(x%n)]; } long d=ns()-t; if(s==42)puts(""); return d/20000000.0; }
static long ahp(void){ FILE*f=fopen("/proc/self/smaps_rollup","r"); char l[256]; long v=0; while(fgets(l,256,f)) if(!strncmp(l,"AnonHugePages:",14)) v=atol(l+14); fclose(f); return v; }
int main(){ signal(SIGUSR1,h);
  uint64_t*p=mmap(0,SZ,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANONYMOUS,-1,0);
  for(size_t i=0;i<SZ/8;i+=512) p[i]=i; memset(p,1,SZ);
  for(int r=0;r<3;r++) printf("antes:  %.2f ns por leitura aleatoria  AnonHugePages=%ld kB\n",bench(p),ahp());
  printf("PID %d %p\n",getpid(),(void*)p); fflush(stdout);
  while(!go) pause();
  for(int r=0;r<3;r++) printf("depois: %.2f ns por leitura aleatoria  AnonHugePages=%ld kB\n",bench(p),ahp());
}
