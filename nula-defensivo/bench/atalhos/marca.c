// Comando do atalho no teste: grava o relógio monotônico (ns) num arquivo e sai.
// Uso: marca ARQUIVO
#include <stdio.h>
#include <time.h>
#include <fcntl.h>
#include <unistd.h>
int main(int c, char **v) {
  struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t);
  char b[32]; int n = snprintf(b, sizeof b, "%lld\n", t.tv_sec * 1000000000LL + t.tv_nsec);
  int fd = open(v[1], O_WRONLY | O_APPEND | O_CREAT, 0666); write(fd, b, n); return 0;
}
