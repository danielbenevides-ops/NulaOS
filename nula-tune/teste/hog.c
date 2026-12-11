#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <unistd.h>
int main(){size_t mb=0;for(;;){char*p=malloc(1<<20);if(!p)break;for(int i=0;i<(1<<20);i+=4096)p[i]=(char)(rand()&0x7f);mb++;if(mb%64==0){printf("hog: %zu MiB\n",mb);fflush(stdout);}usleep(2000);}return 0;}
