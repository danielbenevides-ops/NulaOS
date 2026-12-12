#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <time.h>
static int k = 0;
static long slept = 0;
time_t time(time_t *t){ time_t v = 1797045333 + slept; if(t) *t=v; return v; }
static void cp(const char *src, const char *dst){
  int a = open(src, O_RDONLY); if (a<0) return;
  int b = open(dst, O_WRONLY|O_TRUNC); if (b<0){close(a);return;}
  char buf[65536]; ssize_t n; while((n=read(a,buf,sizeof buf))>0) write(b,buf,n);
  close(a); close(b);
}
unsigned int sleep(unsigned int s){
  const char *d = getenv("VF_DIR"); if(!d) return 0;
  k++; slept += s;
  const char *f[] = {"stat","vmstat","meminfo","diskstats","uptime","slabinfo",0};
  char src[512], dst[512];
  for (int i=0; f[i]; i++){ snprintf(src,sizeof src,"%s/snap%d/%s",d,k,f[i]); snprintf(dst,sizeof dst,"%s/%s",d,f[i]); cp(src,dst); }
  char lg[512]; snprintf(lg,sizeof lg,"%s/sleeps",d); FILE*fp=fopen(lg,"a"); if(fp){fprintf(fp,"%u\n",s);fclose(fp);}
  return 0;
}
