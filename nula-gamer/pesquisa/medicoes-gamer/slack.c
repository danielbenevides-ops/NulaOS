#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <sys/prctl.h>
static long ns(struct timespec a){return a.tv_sec*1000000000L+a.tv_nsec;}
static int cmp(const void*a,const void*b){long x=*(long*)a,y=*(long*)b;return x<y?-1:x>y;}
int main(int c,char**v){
  long slack=atol(v[1]); if(slack>0) prctl(PR_SET_TIMERSLACK,slack,0,0,0);
  int N=1500; long *e=malloc(N*sizeof(long));
  /* limitador de FPS: acorda em prazo absoluto a cada 6,944 ms (144 Hz) */
  struct timespec t,now; clock_gettime(CLOCK_MONOTONIC,&t); long per=6944444;
  for(int i=0;i<N;i++){ long d=ns(t)+per; t.tv_sec=d/1000000000L; t.tv_nsec=d%1000000000L;
    clock_nanosleep(CLOCK_MONOTONIC,TIMER_ABSTIME,&t,NULL); clock_gettime(CLOCK_MONOTONIC,&now); e[i]=ns(now)-ns(t);}
  qsort(e,N,sizeof(long),cmp); double s=0; for(int i=0;i<N;i++)s+=e[i];
  printf("slack=%ld ns  atraso do acordar: media %.1f us  p50 %.1f  p99 %.1f  max %.1f\n",
    (long)prctl(PR_GET_TIMERSLACK,0,0,0,0),s/N/1000,e[N/2]/1000.0,e[N*99/100]/1000.0,e[N-1]/1000.0);
}
