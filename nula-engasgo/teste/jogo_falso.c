// Jogo falso pro teste do nula-engasgo.
//
// Desenha "quadros" de ~16,7 ms numa thread presa a uma CPU: um trabalho fixo
// de CPU (calibrado pra ~--trabalho ms) e espera até o próximo vsync.
// Grava o log no MESMO formato do MangoHud (cabeçalhos + uma linha por quadro,
// frametime em ms, elapsed em ns, flush a cada linha, arquivo em O_APPEND).
//
//   jogo_falso --csv ARQ [--cpu N] [--segundos S] [--trabalho MS]
//              [--auto-engasgo S]  a cada ~S s o próprio jogo trava 60 ms (culpa dele)
//              [--ler ARQ]         lê 4 KB com O_DIRECT de um arquivo grande a cada quadro
//              [--verdade ARQ]     anota quando o jogo travou sozinho (pra conferir)
//              [--stats ARQ]       no fim: média/p50/p99 do trabalho e do quadro
//
// gcc -O2 -pthread -o jogo_falso jogo_falso.c
#define _GNU_SOURCE
#include <fcntl.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

static long long mono(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1000000000LL + t.tv_nsec;
}

static volatile unsigned long long lixo;
static void trabalho(long iter)
{
	unsigned long long x = lixo;
	for (long i = 0; i < iter; i++)
		x = x * 6364136223846793005ULL + 1442695040888963407ULL;
	lixo = x;
}

static int cmp(const void *a, const void *b)
{
	double x = *(const double *)a, y = *(const double *)b;
	return x < y ? -1 : x > y;
}

int main(int argc, char **argv)
{
	const char *csv = NULL, *ler = NULL, *verdade = NULL, *stats = NULL;
	int cpu = 1;
	double segundos = 60, trab_ms = 10, auto_eng = 0;
	for (int i = 1; i < argc; i++) {
		if (!strcmp(argv[i], "--csv")) csv = argv[++i];
		else if (!strcmp(argv[i], "--cpu")) cpu = atoi(argv[++i]);
		else if (!strcmp(argv[i], "--segundos")) segundos = atof(argv[++i]);
		else if (!strcmp(argv[i], "--trabalho")) trab_ms = atof(argv[++i]);
		else if (!strcmp(argv[i], "--auto-engasgo")) auto_eng = atof(argv[++i]);
		else if (!strcmp(argv[i], "--ler")) ler = argv[++i];
		else if (!strcmp(argv[i], "--verdade")) verdade = argv[++i];
		else if (!strcmp(argv[i], "--stats")) stats = argv[++i];
	}
	if (!csv) {
		fprintf(stderr, "falta --csv\n");
		return 2;
	}
	prctl(PR_SET_NAME, "jogo-falso");
	cpu_set_t s;
	CPU_ZERO(&s);
	CPU_SET(cpu, &s);
	sched_setaffinity(0, sizeof s, &s);

	// calibra: quantas iterações dão trab_ms
	long iter = 1000000;
	for (int k = 0; k < 5; k++) {
		long long t0 = mono();
		trabalho(iter);
		double ms = (mono() - t0) / 1e6;
		iter = (long)(iter * trab_ms / ms);
	}
	long it_1ms = (long)(iter / trab_ms);

	int fd_ler = -1;
	long long tam_ler = 0;
	void *buf = NULL;
	if (ler) {
		fd_ler = open(ler, O_RDONLY | O_DIRECT);
		struct stat st;
		fstat(fd_ler, &st);
		tam_ler = st.st_size;
		posix_memalign(&buf, 4096, 4096);
	}

	FILE *f = fopen(csv, "a");
	FILE *fv = verdade ? fopen(verdade, "w") : NULL;
	fprintf(f, "os,cpu,gpu,ram,kernel,driver,cpuscheduler\n");
	fprintf(f, "Teste,CPU falsa,GPU falsa,16 GB,6.x,nenhum,EEVDF\n");
	fprintf(f, "fps,frametime,cpu_load,cpu_power,gpu_load,cpu_temp,gpu_temp,gpu_core_clock,gpu_mem_clock,gpu_vram_used,gpu_power,ram_used,swap_used,process_rss,cpu_mhz,elapsed\n");
	fflush(f);

	const long long periodo = 16666667;
	long long inicio = mono(), ultimo = inicio, prox = inicio + periodo;
	long long prox_auto = auto_eng > 0 ? inicio + (long long)(auto_eng * 1e9) : 0;
	unsigned semente = 12345;
	int n = 0, cap = (int)(segundos * 70) + 100;
	double *qt = malloc(cap * sizeof(double)), *tt = malloc(cap * sizeof(double));

	while (mono() - inicio < (long long)(segundos * 1e9)) {
		long long t0 = mono();
		trabalho(iter);
		if (fd_ler >= 0) {
			long long off = ((long long)rand_r(&semente) * 4096) % (tam_ler - 4096);
			off &= ~4095LL;
			pread(fd_ler, buf, 4096, off);
		}
		if (prox_auto && t0 >= prox_auto) {
			// o próprio jogo trava (ex.: compilando shader na thread de render)
			if (fv) fprintf(fv, "%lld\n", mono());
			trabalho(it_1ms * 60);
			prox_auto = t0 + (long long)((auto_eng * (0.7 + 0.6 * (rand_r(&semente) % 1000) / 1000.0)) * 1e9);
		}
		long long t1 = mono();
		// "vsync": espera o próximo múltiplo do período
		while (prox <= t1)
			prox += periodo;
		struct timespec ts = { prox / 1000000000LL, prox % 1000000000LL };
		clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &ts, NULL);
		long long agora = mono();
		double ft = (agora - ultimo) / 1e6;
		ultimo = agora;
		prox += periodo;
		fprintf(f, "%.1f,%.3f,50,0,0,0,0,0,0,0,0,0,0,0,0,%lld\n", 1000.0 / ft, ft, agora - inicio);
		fflush(f);
		if (n < cap) {
			qt[n] = ft;
			tt[n] = (t1 - t0) / 1e6;
			n++;
		}
	}
	if (fv) fclose(fv);
	fclose(f);
	if (stats && n > 0) {
		double sq = 0, st = 0;
		for (int i = 0; i < n; i++) sq += qt[i], st += tt[i];
		qsort(qt, n, sizeof(double), cmp);
		qsort(tt, n, sizeof(double), cmp);
		FILE *fs = fopen(stats, "w");
		fprintf(fs, "quadros=%d quadro_media=%.3f quadro_p50=%.3f quadro_p99=%.3f trabalho_media=%.4f trabalho_p50=%.4f trabalho_p99=%.4f\n",
			n, sq / n, qt[n / 2], qt[(int)(n * 0.99)], st / n, tt[n / 2], tt[(int)(n * 0.99)]);
		fclose(fs);
	}
	return 0;
}
