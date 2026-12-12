/* Marca o instante em que o kernel entrega o controle ao init (CLOCK_BOOTTIME em ms)
   e passa pro init de verdade: init=/usr/local/bin/t0 -- /caminho/do/init. O medidor lê
   T0_MS em /proc/1/environ. Custa um exec a mais, igual pra todos os inits. */
#include <stdio.h>
#include <time.h>
#include <unistd.h>
#include <string.h>
extern char **environ;
int main(int argc, char **argv) {
  struct timespec t; clock_gettime(CLOCK_BOOTTIME, &t);
  static char v[64]; snprintf(v, sizeof v, "T0_MS=%ld", t.tv_sec * 1000 + t.tv_nsec / 1000000);
  char *env[64]; int n = 0;
  for (char **e = environ; *e && n < 62; e++) env[n++] = *e;
  env[n++] = v; env[n] = 0;
  int i = 1; if (i < argc && !strcmp(argv[i], "--")) i++;
  if (i >= argc) return 1;
  execve(argv[i], argv + i, env);
  return 127;
}
