/* Alvo de teste do w: gasta QUEIMA_MS milissegundos de CPU (pra JCPU/PCPU não ficarem zero) e
 * depois fica parado pra sempre. Os argumentos não importam: servem só pra dar a linha de
 * comando que o w mostra. Roda só dentro do pid namespace do compara-w.py. */
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

int main(void)
{
    const char *q = getenv("QUEIMA_MS");
    if (q) {
        struct timespec a, b;
        long ms = atol(q);
        clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &a);
        for (;;) {
            clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &b);
            if ((b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000 >= ms)
                break;
        }
    }
    (void)!write(1, "k", 1);
    for (;;)
        pause();
}
