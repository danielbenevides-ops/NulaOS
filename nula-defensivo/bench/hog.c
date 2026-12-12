// Come memória em blocos e registra (tempo monotônico ns, MemAvailable KiB) a
// cada bloco, sem buffer. Para sozinho se a RAM livre cair abaixo de 2% (trava
// de segurança da máquina de teste). Uso: hog TAXA_MIB_S LOG
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <fcntl.h>
#include <unistd.h>
static long avail(int fd, long *tot){char b[4096];int n=pread(fd,b,sizeof b-1,0);b[n]=0;
 char*p=strstr(b,"MemTotal:");*tot=atol(p+9);p=strstr(b,"MemAvailable:");return atol(p+13);}
static long long ns(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1000000000LL+t.tv_nsec;}
int main(int c,char**v){long rate=atol(v[1]);FILE*lg=fopen(v[2],"w");setvbuf(lg,0,_IONBF,0);
 int fd=open("/proc/meminfo",O_RDONLY);long tot;const long BL=16<<20;long long t0=ns();long feito=0;
 for(;;){char*p=malloc(BL);memset(p,1,BL);feito+=BL>>20;long a=avail(fd,&tot);long long t=ns();
  fprintf(lg,"%lld %ld\n",t,a); if(a*100<tot*2){fprintf(lg,"ESCAPOU\n");return 3;}
  if(rate>0){long long alvo=t0+feito*1000000000LL/rate; while(ns()<alvo) usleep(200);} }}
