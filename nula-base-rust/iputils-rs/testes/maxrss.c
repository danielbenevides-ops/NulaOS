/* maxrss: roda um programa e imprime o pico de memória dele (ru_maxrss, KB) no stderr.
 * Programa C mínimo: o filho do fork começa pequeno, então o número é o do programa medido.
 * Uso: maxrss PROGRAMA ARGS...   (compilar: gcc -O2 -o /tmp/ip-maxrss testes/maxrss.c) */
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int argc, char **argv) {
	if (argc < 2) return 2;
	pid_t p = fork();
	if (p == 0) { execv(argv[1], argv + 1); _exit(127); }
	int st; struct rusage ru;
	wait4(p, &st, 0, &ru);
	fprintf(stderr, "%ld\n", ru.ru_maxrss);
	return 0;
}
