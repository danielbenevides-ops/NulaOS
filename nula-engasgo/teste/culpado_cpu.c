// Culpado de CPU pro teste: de vez em quando ocupa a CPU do jogo por ~60 ms
// com SCHED_FIFO (passa na frente do jogo, que é SCHED_OTHER).
//
//   culpado_cpu --cpu N --segundos S --verdade ARQ [--nome NOME] [--ms 60] [--cada 3] [--nice]
//
// Anota em --verdade o instante (CLOCK_MONOTONIC, ns) de cada rajada.
// gcc -O2 -o culpado_cpu culpado_cpu.c
#define _GNU_SOURCE
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <time.h>
#include <unistd.h>

static long long mono(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1000000000LL + t.tv_nsec;
}

int main(int argc, char **argv)
{
	int cpu = 1;
	double segundos = 60, ms = 60, cada = 3;
	int nice_ = 0; // --nice: usa nice -20 (SCHED_OTHER) em vez de SCHED_FIFO
	const char *verdade = "/dev/null", *nome = "culpado-cpu";
	for (int i = 1; i < argc; i++) {
		if (!strcmp(argv[i], "--cpu")) cpu = atoi(argv[++i]);
		else if (!strcmp(argv[i], "--segundos")) segundos = atof(argv[++i]);
		else if (!strcmp(argv[i], "--ms")) ms = atof(argv[++i]);
		else if (!strcmp(argv[i], "--cada")) cada = atof(argv[++i]);
		else if (!strcmp(argv[i], "--verdade")) verdade = argv[++i];
		else if (!strcmp(argv[i], "--nome")) nome = argv[++i];
		else if (!strcmp(argv[i], "--nice")) nice_ = 1;
	}
	prctl(PR_SET_NAME, nome);
	cpu_set_t s;
	CPU_ZERO(&s);
	CPU_SET(cpu, &s);
	sched_setaffinity(0, sizeof s, &s);
	struct sched_param p = { .sched_priority = 10 };
	if (nice_) {
		if (nice(-20) == -1)
			perror("nice -20 (precisa root)");
	} else if (sched_setscheduler(0, SCHED_FIFO, &p) != 0)
		perror("SCHED_FIFO (precisa root)");
	FILE *f = fopen(verdade, "w");
	unsigned semente = 777;
	long long fim = mono() + (long long)(segundos * 1e9);
	usleep(2500000); // deixa o jogo aquecer a mediana
	while (mono() < fim) {
		long long t0 = mono();
		fprintf(f, "%lld\n", t0);
		fflush(f);
		volatile unsigned long long x = 1;
		while (mono() - t0 < (long long)(ms * 1e6))
			x = x * 3 + 1;
		double espera = cada * (0.7 + 0.6 * (rand_r(&semente) % 1000) / 1000.0);
		usleep((useconds_t)(espera * 1e6));
	}
	fclose(f);
	return 0;
}
