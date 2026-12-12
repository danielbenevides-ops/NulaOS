/* bzrt.c — ida-e-volta da API libbz2 em streaming (blocos de 128 KiB).
 * Uso: bzrt <entrada> <saida.bz2> <saida.descomprimida> [blockSize100k]
 * Mede tempo de compressao e descompressao (CLOCK_MONOTONIC) e confere se a volta e identica.
 * Tambem testa a API de arquivo (BZ2_bzWriteOpen/BZ2_bzReadOpen) e BZ2_bzBuffToBuff*. */
#include <bzlib.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#define CH (128*1024)
static double agora(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e3+t.tv_nsec/1e6;}
static unsigned char *ler(const char*p,size_t*n){FILE*f=fopen(p,"rb");if(!f){perror(p);exit(2);}fseek(f,0,SEEK_END);*n=ftell(f);rewind(f);unsigned char*b=malloc(*n?*n:1);if(fread(b,1,*n,f)!=*n)exit(2);fclose(f);return b;}
int main(int c,char**v){
  if(c<4){fprintf(stderr,"uso: %s in out.bz2 out.raw [bs]\n",v[0]);return 2;}
  int bs=c>4?atoi(v[4]):9; size_t n; unsigned char*in=ler(v[1],&n);
  size_t cap=n+n/100+600+CH; unsigned char*z=malloc(cap); size_t zn=0;
  bz_stream s; memset(&s,0,sizeof s);
  double t0=agora();
  if(BZ2_bzCompressInit(&s,bs,0,0)!=BZ_OK)return 3;
  size_t pos=0; int r;
  for(;;){ size_t k=n-pos<CH?n-pos:CH; s.next_in=(char*)in+pos; s.avail_in=k; pos+=k;
    int act=pos>=n?BZ_FINISH:BZ_RUN;
    do{ s.next_out=(char*)z+zn; s.avail_out=CH; r=BZ2_bzCompress(&s,act);
        if(r<0){fprintf(stderr,"compress err %d\n",r);return 4;} zn+=CH-s.avail_out;
    }while(s.avail_in>0||(act==BZ_FINISH&&r!=BZ_STREAM_END));
    if(act==BZ_FINISH)break; }
  BZ2_bzCompressEnd(&s); double tc=agora()-t0;
  FILE*f=fopen(v[2],"wb");fwrite(z,1,zn,f);fclose(f);
  unsigned char*o=malloc(n+CH); size_t on=0; memset(&s,0,sizeof s);
  t0=agora(); if(BZ2_bzDecompressInit(&s,0,0)!=BZ_OK)return 5;
  s.next_in=(char*)z; s.avail_in=zn;
  do{ s.next_out=(char*)o+on; s.avail_out=CH; r=BZ2_bzDecompress(&s);
      if(r<0){fprintf(stderr,"decompress err %d\n",r);return 6;} on+=CH-s.avail_out; }while(r!=BZ_STREAM_END);
  BZ2_bzDecompressEnd(&s); double td=agora()-t0;
  f=fopen(v[3],"wb");fwrite(o,1,on,f);fclose(f);
  int ok=(on==n&&!memcmp(in,o,n));
  /* API de arquivo + BuffToBuff num pedaco de 1 MiB */
  size_t m=n<1048576?n:1048576; unsigned int dl=m+m/100+600; char*d=malloc(dl); unsigned int rl=m; char*rb=malloc(m);
  int ok2=BZ2_bzBuffToBuffCompress(d,&dl,(char*)in,m,bs,0,0)==BZ_OK && BZ2_bzBuffToBuffDecompress(rb,&rl,d,dl,0,0)==BZ_OK && rl==m && !memcmp(rb,in,m);
  int e; FILE*ff=fopen("/tmp/bzrt_api.bz2","wb"); BZFILE*b=BZ2_bzWriteOpen(&e,ff,bs,0,0); BZ2_bzWrite(&e,b,in,m); unsigned int a,bb; BZ2_bzWriteClose(&e,b,0,&a,&bb); fclose(ff);
  ff=fopen("/tmp/bzrt_api.bz2","rb"); b=BZ2_bzReadOpen(&e,ff,0,0,NULL,0); int got=BZ2_bzRead(&e,b,rb,m); BZ2_bzReadClose(&e,b); fclose(ff);
  int ok3=(got==(int)m&&!memcmp(rb,in,m));
  printf("lib=%s entrada=%zu comprimido=%zu razao=%.4f compress_ms=%.0f decompress_ms=%.0f volta=%s buff2buff=%s api_arquivo=%s\n",
    BZ2_bzlibVersion(),n,zn,(double)zn/n,tc,td,ok?"OK":"FALHOU",ok2?"OK":"FALHOU",ok3?"OK":"FALHOU");
  return !(ok&&ok2&&ok3);
}
