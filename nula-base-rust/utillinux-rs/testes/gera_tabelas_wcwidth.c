/* Gera a tabela de larguras (wcwidth da glibc, C.UTF-8) de src/largura.rs: gcc -O2 este.c && ./a.out */
#define _XOPEN_SOURCE 700
#include <stdio.h>
#include <wchar.h>
#include <wctype.h>
#include <locale.h>
int main(){ setlocale(LC_ALL,"C.UTF-8");
 int prev=-99; unsigned start=0; int n=0;
 for(unsigned c=0;c<=0x110000;c++){ int w = c==0x110000 ? -98 : wcwidth(c); if(w!=prev){ if(prev!=-99){ if(prev!=1) {printf("    (0x%x, 0x%x, %d),\n",start,c-1,prev); n++;} } prev=w; start=c; } }
 fprintf(stderr,"%d ranges\n",n);
 /* checks beyond */
 fprintf(stderr,"w(0x110000)=%d w(0x7fffffff)=%d\n", wcwidth(0x110000), wcwidth(0x7fffffff));
}
