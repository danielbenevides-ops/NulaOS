/* Processo de teste do pmap: cria mapeamentos de vários tipos e dorme.
 * Compilado estático (gcc -static) pra não dividir páginas da libc com o pmap que o lê
 * (senão o Pss muda conforme o próprio pmap, e C e Rust dariam números diferentes).
 * Uso: alvo PASTA [thread]   -- PASTA tem os arquivos a mapear (criados pelo script). */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <dirent.h>
#include <pthread.h>
#include <sys/mman.h>
#include <sys/ipc.h>
#include <sys/shm.h>

static void *dorme(void *a) { (void)a; for (;;) pause(); return NULL; }

int main(int argc, char **argv) {
    if (argc < 2) return 1;
    DIR *d = opendir(argv[1]);
    struct dirent *e;
    char p[8192];
    while (d && (e = readdir(d))) {
        if (e->d_name[0] == '.') continue;
        snprintf(p, sizeof p, "%s/%s", argv[1], e->d_name);
        int fd = open(p, O_RDWR);
        if (fd < 0) continue;
        void *m = mmap(NULL, 8192, PROT_READ, MAP_PRIVATE, fd, 0);
        if (m != MAP_FAILED) { volatile char c = *(char *)m; (void)c; }
        mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 4096);
        close(fd);
    }
    /* caminho bem longo (linha do maps passa de 1024 bytes) */
    char *longo = getenv("ALVO_LONGO");
    if (longo) {
        int fd = open(longo, O_RDONLY);
        if (fd >= 0) { mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, fd, 0); close(fd); }
    }
    /* arquivo apagado depois de mapeado */
    snprintf(p, sizeof p, "%s.apagado", argv[1]);
    int fd = open(p, O_RDWR | O_CREAT | O_TRUNC, 0644);
    if (fd >= 0) { ftruncate(fd, 8192); mmap(NULL, 8192, PROT_READ, MAP_SHARED, fd, 0); close(fd); unlink(p); }
    /* anônimos: escrito, só lido, PROT_NONE, compartilhado, grande sem tocar */
    char *a = mmap(NULL, 64 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(a, 1, 10 * 4096);
    mmap(NULL, 3 * 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    char *s = mmap(NULL, 5 * 4096, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    memset(s, 2, 2 * 4096);
    mmap(NULL, 1 << 24, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    char *l = mmap(NULL, 4 * 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    memset(l, 3, 4 * 4096);
    mlock(l, 4 * 4096);
    /* SysV shm (vira "[ shmid=0x... ]") */
    int id = shmget(IPC_PRIVATE, 3 * 4096, IPC_CREAT | 0600);
    if (id >= 0) { char *x = shmat(id, NULL, 0); if (x != (void *)-1) x[0] = 1; shmctl(id, IPC_RMID, NULL); }
    if (argc > 2) {
        pthread_t t;
        pthread_create(&t, NULL, dorme, NULL);
    }
    /* avisa que está pronto */
    write(1, "ok\n", 3);
    for (;;) pause();
}
