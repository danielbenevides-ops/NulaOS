#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <pthread.h>
#include <time.h>
static long ns(void){struct timespec a;clock_gettime(CLOCK_MONOTONIC,&a);return a.tv_sec*1000000000L+a.tv_nsec;}
static int cmp(const void*a,const void*b){long x=*(long*)a,y=*(long*)b;return x<y?-1:x>y;}
pthread_barrier_t b; int N=1500; long WORK=2000000;
void* w(void*x){ for(int i=0;i<N;i++){ pthread_barrier_wait(&b); long t=ns(); volatile double z=1; while(ns()-t<WORK) z*=1.0000001; pthread_barrier_wait(&b);} return 0;}
int main(int c,char**v){ int T=atoi(v[1]); pthread_barrier_init(&b,0,T+1); pthread_t th[16];
 for(int i=0;i<T;i++) pthread_create(&th[i],0,w,0);
 long *f=malloc(N*sizeof(long));
 for(int i=0;i<N;i++){ long t=ns(); pthread_barrier_wait(&b); pthread_barrier_wait(&b); f[i]=ns()-t; }
 qsort(f,N,sizeof(long),cmp); double s=0; for(int i=0;i<N;i++)s+=f[i];
 printf("quadro: media %.3f ms  p50 %.3f  p99 %.3f  p99.9 %.3f\n",s/N/1e6,f[N/2]/1e6,f[N*99/100]/1e6,f[N*999/1000]/1e6);}
