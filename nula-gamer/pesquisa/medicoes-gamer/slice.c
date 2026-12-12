#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <time.h>
#include <sched.h>
#include <unistd.h>
#include <sys/syscall.h>
#include <sys/resource.h>
#include <signal.h>
struct sched_attr { uint32_t size, sched_policy; uint64_t sched_flags; int32_t sched_nice; uint32_t sched_priority; uint64_t sched_runtime, sched_deadline, sched_period; uint32_t util_min, util_max; };
static long ns(struct timespec a){return a.tv_sec*1000000000L+a.tv_nsec;}
static int cmp(const void*a,const void*b){long x=*(long*)a,y=*(long*)b;return x<y?-1:x>y;}
int main(int c,char**v){
  long slice=atol(v[1]); int nice=atoi(v[2]);
  cpu_set_t s; CPU_ZERO(&s); CPU_SET(1,&s); sched_setaffinity(0,sizeof s,&s);
  pid_t hog=fork(); if(!hog){ for(;;) __asm__ volatile(""); }
  struct sched_attr a; memset(&a,0,sizeof a); a.size=sizeof a; a.sched_policy=SCHED_OTHER; a.sched_nice=nice; a.sched_runtime=slice;
  if(syscall(SYS_sched_setattr,0,&a,0)) perror("sched_setattr");
  usleep(200000);
  int N=1500; long *e=malloc(N*sizeof(long)); struct timespec t,now; clock_gettime(CLOCK_MONOTONIC,&t);
  for(int i=0;i<N;i++){ long d=ns(t)+2000000; t.tv_sec=d/1000000000L; t.tv_nsec=d%1000000000L;
    clock_nanosleep(CLOCK_MONOTONIC,TIMER_ABSTIME,&t,NULL); clock_gettime(CLOCK_MONOTONIC,&now); e[i]=ns(now)-ns(t);
    /* trabalho de 0,3 ms como uma thread de jogo */ struct timespec w; do clock_gettime(CLOCK_MONOTONIC,&w); while(ns(w)-ns(now)<300000);}
  kill(hog,9);
  qsort(e,N,sizeof(long),cmp); double sm=0; for(int i=0;i<N;i++)sm+=e[i];
  printf("fatia=%-8ld nice=%-3d acordar com outro processo no mesmo nucleo: media %7.1f us p50 %7.1f p99 %7.1f max %7.1f\n",slice,nice,sm/N/1000,e[N/2]/1000.0,e[N*99/100]/1000.0,e[N-1]/1000.0);
}
