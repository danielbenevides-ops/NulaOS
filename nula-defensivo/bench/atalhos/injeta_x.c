// Aperta Super+Return no X (XTest) N vezes, gravando o instante (ns) logo antes
// de cada XFlush do Return. Uso: injeta_x N INTERVALO_MS ARQUIVO
#include <X11/Xlib.h>
#include <X11/extensions/XTest.h>
#include <X11/keysym.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
static long long ns(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1000000000LL+t.tv_nsec;}
int main(int c,char**v){int n=atoi(v[1]),iv=atoi(v[2]);FILE*f=fopen(v[3],"w");Display*d=XOpenDisplay(0);
 KeyCode s=XKeysymToKeycode(d,XK_Super_L),r=XKeysymToKeycode(d,XK_Return);
 for(int i=0;i<n;i++){XTestFakeKeyEvent(d,s,True,0);XSync(d,0);XTestFakeKeyEvent(d,r,True,0);
  long long t=ns();XFlush(d);fprintf(f,"%lld\n",t);fflush(f);
  XTestFakeKeyEvent(d,r,False,0);XTestFakeKeyEvent(d,s,False,0);XSync(d,0);usleep(iv*1000);}
 return 0;}
