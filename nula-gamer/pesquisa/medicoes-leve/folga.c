// N processos "de fundo" que acordam em períodos aleatórios (10-200 ms) com poll(),
// como serviços ociosos. Mede quantas vezes acordam e quantas interrupções de timer o sistema leva.
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <signal.h>
#include <sys/wait.h>
#include <sys/mman.h>
#include <time.h>
int main(int argc,char**argv){
  int n=atoi(argv[1]); int secs=atoi(argv[2]);
  long *cnt=mmap(0,sizeof(long)*n,PROT_READ|PROT_WRITE,MAP_SHARED|MAP_ANONYMOUS,-1,0);
  pid_t *p=malloc(sizeof(pid_t)*n);
  for(int i=0;i<n;i++){ if((p[i]=fork())==0){ srand(i*7919+1); int per=10+rand()%191;
      struct timespec ts; clock_gettime(CLOCK_MONOTONIC,&ts); usleep((ts.tv_nsec/1000+i*1337)%per*1000);
      for(;;){ poll(0,0,per); cnt[i]++; volatile int x=0; for(int k=0;k<2000;k++) x+=k; } } }
  // imprime pids pra outro script mexer na folga
  FILE*f=fopen("/tmp/folga.pids","w"); for(int i=0;i<n;i++) fprintf(f,"%d\n",p[i]); fclose(f);
  sleep(secs);
  long tot=0; for(int i=0;i<n;i++){tot+=cnt[i]; kill(p[i],SIGKILL);} while(wait(0)>0);
  printf("acordadas_total=%ld\n",tot); return 0; }
