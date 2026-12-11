/*
 * zrt.c — teste de ida-e-volta (round-trip) da API zlib, NulaOS integra.
 *
 * Uso: zrt <entrada> <prefixo_saida>
 *   Para nível 6 e 9: deflate em streaming (blocos de 128 KiB) -> <prefixo>.l<N>.z
 *   depois inflate em streaming -> <prefixo>.l<N>.out
 *   Imprime versão da libz carregada, tamanhos, razão e tempos (ms).
 *   Também compara em memória (memcmp) a saída do inflate com a entrada.
 *
 * Compila igual contra a libz do sistema ou contra a zlib-rs (libz.so.1 dela);
 * qual biblioteca foi usada aparece em zlibVersion() e no ldd.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <zlib.h>

#define CHUNK (128 * 1024)

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec * 1e3 + ts.tv_nsec / 1e6;
}

static unsigned char *slurp(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(2); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    unsigned char *buf = malloc((size_t)n);
    if (!buf || fread(buf, 1, (size_t)n, f) != (size_t)n) { fprintf(stderr, "read fail\n"); exit(2); }
    fclose(f);
    *len = (size_t)n;
    return buf;
}

static void dump(const char *path, const unsigned char *b, size_t n) {
    FILE *f = fopen(path, "wb");
    if (!f || fwrite(b, 1, n, f) != n) { perror(path); exit(2); }
    fclose(f);
}

/* deflate em streaming: entrada em blocos de CHUNK, saída em blocos de CHUNK */
static size_t do_deflate(const unsigned char *in, size_t inlen, unsigned char *out, size_t outcap, int level) {
    z_stream s;
    memset(&s, 0, sizeof s);
    if (deflateInit(&s, level) != Z_OK) { fprintf(stderr, "deflateInit falhou\n"); exit(3); }
    size_t ipos = 0, opos = 0;
    int flush;
    do {
        size_t take = inlen - ipos < CHUNK ? inlen - ipos : CHUNK;
        s.next_in = (Bytef *)(in + ipos);
        s.avail_in = (uInt)take;
        ipos += take;
        flush = ipos == inlen ? Z_FINISH : Z_NO_FLUSH;
        do {
            size_t room = outcap - opos < CHUNK ? outcap - opos : CHUNK;
            s.next_out = out + opos;
            s.avail_out = (uInt)room;
            int r = deflate(&s, flush);
            if (r == Z_STREAM_ERROR) { fprintf(stderr, "deflate erro\n"); exit(3); }
            opos += room - s.avail_out;
        } while (s.avail_out == 0);
    } while (flush != Z_FINISH);
    deflateEnd(&s);
    return opos;
}

static size_t do_inflate(const unsigned char *in, size_t inlen, unsigned char *out, size_t outcap) {
    z_stream s;
    memset(&s, 0, sizeof s);
    if (inflateInit(&s) != Z_OK) { fprintf(stderr, "inflateInit falhou\n"); exit(3); }
    size_t ipos = 0, opos = 0;
    int r = Z_OK;
    while (r != Z_STREAM_END) {
        if (s.avail_in == 0) {
            size_t take = inlen - ipos < CHUNK ? inlen - ipos : CHUNK;
            if (take == 0) { fprintf(stderr, "inflate: fim inesperado\n"); exit(3); }
            s.next_in = (Bytef *)(in + ipos);
            s.avail_in = (uInt)take;
            ipos += take;
        }
        size_t room = outcap - opos < CHUNK ? outcap - opos : CHUNK;
        s.next_out = out + opos;
        s.avail_out = (uInt)room;
        r = inflate(&s, Z_NO_FLUSH);
        if (r != Z_OK && r != Z_STREAM_END) { fprintf(stderr, "inflate erro %d\n", r); exit(3); }
        opos += room - s.avail_out;
    }
    inflateEnd(&s);
    return opos;
}

int main(int argc, char **argv) {
    if (argc != 3) { fprintf(stderr, "uso: %s <entrada> <prefixo_saida>\n", argv[0]); return 1; }
    size_t n;
    unsigned char *in = slurp(argv[1], &n);
    size_t cap = compressBound((uLong)n) + 1024;
    unsigned char *z = malloc(cap), *back = malloc(n + CHUNK);
    printf("zlibVersion=%s entrada=%zu bytes\n", zlibVersion(), n);
    int levels[] = {6, 9};
    int fails = 0;
    for (int i = 0; i < 2; i++) {
        int lv = levels[i];
        double t0 = now_ms();
        size_t zn = do_deflate(in, n, z, cap, lv);
        double t1 = now_ms();
        size_t bn = do_inflate(z, zn, back, n + CHUNK);
        double t2 = now_ms();
        int ok = bn == n && memcmp(in, back, n) == 0;
        if (!ok) fails++;
        printf("nivel=%d comprimido=%zu razao=%.4f deflate_ms=%.1f inflate_ms=%.1f deflate_MBps=%.1f inflate_MBps=%.1f roundtrip=%s\n",
               lv, zn, (double)zn / n, t1 - t0, t2 - t1,
               n / 1048576.0 / ((t1 - t0) / 1e3), n / 1048576.0 / ((t2 - t1) / 1e3), ok ? "OK" : "FALHOU");
        char path[4096];
        snprintf(path, sizeof path, "%s.l%d.z", argv[2], lv);
        dump(path, z, zn);
        snprintf(path, sizeof path, "%s.l%d.out", argv[2], lv);
        dump(path, back, bn);
    }
    free(in); free(z); free(back);
    return fails ? 4 : 0;
}
