// "Serviço de fundo": aloca MB megabytes com dados parecidos com memória real e fica parado.
// Ao receber SIGUSR1, toca tudo de novo e imprime quanto tempo levou (custo de voltar do zram).
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <unistd.h>
#include <time.h>
static volatile int acorda=0; static void h(int s){acorda=1;}
int main(int c,char**v){ size_t mb=atol(v[1]); size_t n=mb<<20; unsigned char*m=malloc(n); srand(1);
  const char*txt="config.ui.theme=escuro; path=/usr/share/nula/icons/; lang=pt_BR.UTF-8; ";
  for(size_t p=0;p<n;p+=4096){ int k=(p/4096)%10; unsigned char*q=m+p;
    if(k<2) memset(q,0,4096);                                  // 20% zerado
    else if(k<6){ for(int i=0;i<4096;i+=16){ unsigned int*w=(unsigned int*)(q+i); w[0]=p/4096; w[1]=i; w[2]=0; w[3]=0x7f000000|(rand()&0xff);} } // 40% structs/ponteiros
    else if(k<8){ for(int i=0;i<4096;i++) q[i]=txt[(i+p/4096)%strlen(txt)]; } // 20% texto
    else for(int i=0;i<4096;i++) q[i]=rand(); }               // 20% aleatório
  signal(SIGUSR1,h); printf("pronto\n"); fflush(stdout);
  while(!acorda) pause();
  struct timespec a,b; clock_gettime(CLOCK_MONOTONIC,&a); volatile unsigned long s=0;
  for(size_t p=0;p<n;p+=4096) s+=m[p]; clock_gettime(CLOCK_MONOTONIC,&b);
  printf("voltar_tudo_ms=%.1f\n",(b.tv_sec-a.tv_sec)*1e3+(b.tv_nsec-a.tv_nsec)/1e6); return 0; }
