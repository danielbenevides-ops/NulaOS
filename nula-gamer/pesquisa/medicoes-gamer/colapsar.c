#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <sys/uio.h>
#include <sys/syscall.h>
#include <unistd.h>
#include <signal.h>
#ifndef MADV_COLLAPSE
#define MADV_COLLAPSE 25
#endif
/* uso: colapsar PID endereco tamanho  -> process_madvise(MADV_COLLAPSE) vindo de fora, como o nula-gamer faria */
int main(int c,char**v){ int pid=atoi(v[1]); void*a=(void*)strtoul(v[2],0,16); size_t n=strtoul(v[3],0,10);
  int fd=syscall(SYS_pidfd_open,pid,0); struct iovec io={a,n}; struct timespec t0,t1; clock_gettime(CLOCK_MONOTONIC,&t0);
  long r=syscall(SYS_process_madvise,fd,&io,1,MADV_COLLAPSE,0); clock_gettime(CLOCK_MONOTONIC,&t1);
  printf("process_madvise(MADV_COLLAPSE) = %ld em %.1f ms\n",r,(t1.tv_sec-t0.tv_sec)*1e3+(t1.tv_nsec-t0.tv_nsec)/1e6); if(r<0) perror("x");
  kill(pid,SIGUSR1); }
