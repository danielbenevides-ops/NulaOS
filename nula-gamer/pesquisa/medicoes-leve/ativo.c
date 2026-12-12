// Programa "em uso": varre MB megabytes sem parar e imprime GB/s a cada segundo.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
int main(int c,char**v){ size_t n=atol(v[1])<<20; int secs=atoi(v[2]); unsigned char*m=malloc(n); memset(m,1,n);
  struct timespec a,b; volatile unsigned long s=0;
  for(int t=0;t<secs;t++){ double bytes=0; clock_gettime(CLOCK_MONOTONIC,&a);
    do{ for(size_t i=0;i<n;i+=64) s+=m[i]; bytes+=n; clock_gettime(CLOCK_MONOTONIC,&b);} while((b.tv_sec-a.tv_sec)+(b.tv_nsec-a.tv_nsec)/1e9<1.0);
    printf("%.2f\n",bytes/1e9/((b.tv_sec-a.tv_sec)+(b.tv_nsec-a.tv_nsec)/1e9)); fflush(stdout);} return 0; }
