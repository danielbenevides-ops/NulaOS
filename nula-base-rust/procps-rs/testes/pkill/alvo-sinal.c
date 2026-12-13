/* Alvo de teste do pkill/pidwait: só roda dentro de um pid namespace descartável.
 * Uso: alvo-sinal MODO [ms]
 *   MODO c = pega todos os sinais que dá (anota sinal, código, pid/uid de quem mandou e o valor),
 *        d = deixa tudo no padrão, i = ignora todos que dá, t = como c, mais uma thread.
 *   ms   = sai sozinho depois desse tempo (pro pidwait).
 * Escreve "ok\n" no stdout quando está pronto. As anotações vão pro fd 3. */
#include <pthread.h>
#include <sys/prctl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static void pega(int sig, siginfo_t *si, void *u)
{
    char b[128];
    int n = snprintf(b, sizeof b, "%d sinal=%d codigo=%d de=%d uid=%d valor=%d\n", (int)getpid(), sig,
                     si->si_code, (int)si->si_pid, (int)si->si_uid, si->si_value.sival_int);
    (void)!write(3, b, n);
    _exit(64 + sig);
}

static void *fio(void *a)
{
    for (;;)
        pause();
    return a;
}

int main(int argc, char **argv)
{
    char modo = argc > 1 ? argv[1][0] : 'd';
    long ms = argc > 2 ? atol(argv[2]) : 0;
    prctl(PR_SET_NAME, argv[0]); /* o comm passa a ser o argv[0] (cortado em 15 bytes) */
    for (int s = 1; s < 65; s++) {
        if (s == SIGKILL || s == SIGSTOP)
            continue;
        if (modo == 'c' || modo == 't') {
            struct sigaction sa;
            memset(&sa, 0, sizeof sa);
            sa.sa_sigaction = pega;
            sa.sa_flags = SA_SIGINFO;
            sigaction(s, &sa, NULL);
        } else if (modo == 'i') {
            signal(s, SIG_IGN);
        }
    }
    if (modo == 't') {
        pthread_t t;
        pthread_create(&t, NULL, fio, NULL);
    }
    (void)!write(1, "ok\n", 3);
    if (ms > 0) {
        struct timespec ts = { ms / 1000, (ms % 1000) * 1000000L };
        while (nanosleep(&ts, &ts) != 0)
            ;
        return 7;
    }
    for (;;)
        pause();
}
