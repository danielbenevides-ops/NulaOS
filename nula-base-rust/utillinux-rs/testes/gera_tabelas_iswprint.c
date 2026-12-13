/* Gera a tabela iswprint (glibc, C.UTF-8) de src/largura.rs: gcc -O2 este.c && ./a.out */
#define _GNU_SOURCE
#include <stdio.h>
#include <wchar.h>
#include <wctype.h>
#include <locale.h>
int main(){ setlocale(LC_ALL,"C.UTF-8");
 int prev=-99; unsigned start=0;
 for(unsigned c=0;c<=0x110000;c++){ int w = c==0x110000 ? -98 : (iswprint(c)?1:0); if(w!=prev){ if(prev==1) printf("    (0x%x, 0x%x),\n",start,c-1); prev=w; start=c; } }
}
