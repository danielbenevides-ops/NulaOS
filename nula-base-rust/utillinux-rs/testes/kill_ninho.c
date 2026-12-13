/* kill_ninho: "ninho" pros testes do kill. Roda como PID 1 de um namespace de PID novo
 * (unshare -p -f --mount-proc), cria processos-vítima próprios com PIDs previsíveis, roda o
 * kill (C ou Rust) e depois conta o que cada vítima recebeu. Nada sai do namespace.
 *
 * Uso: kill_ninho MODO PROGRAMA ARGV0 ARGS...
 *   MODO: normal, full1 (stdout em /dev/full), full2, fecha1 (stdout fechado), fecha2
 * Vítimas (PIDs 2 a 6):
 *   2 "vitima"  bloqueia tudo, trata HUP USR1 USR2 RTMIN+1, ignora INT; anota o que chega
 *   3 "vitima"  igual à 2
 *   4 "dorme"   sem nada (morre com TERM etc.)
 *   5 "a) b(c"  bloqueia tudo menos RTMAX, sem tratadores (nome com parênteses e espaço); o que
 *               chega fica pendente e o ninho lê no /proc/5/status
 *   6 "outro"   como a 2, mas com uid 54321
 * O kill é o PID 7. O relatório vai pro fd 3. Compilar: gcc -O2 -o /tmp/ul2-kill/ninho kill_ninho.c */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define NV 5
static pid_t vp[NV];
static int vfd[NV];

static void trata(int s) { (void)s; }
static void sai(int s) { (void)s; _exit(0); }

static void vitima(int tipo, int wfd, int pronto)
{
	sigset_t tudo;
	char nome[16];
	sigfillset(&tudo);
	if (tipo == 2) { /* dorme */
		prctl(PR_SET_NAME, "dorme");
		sigprocmask(SIG_UNBLOCK, &tudo, NULL);
		for (int s = 1; s < 65; s++) signal(s, SIG_DFL);
		write(pronto, "x", 1);
		close(pronto);
		for (;;) pause();
	}
	sigprocmask(SIG_BLOCK, &tudo, NULL);
	if (tipo == 3) {
		sigset_t rtmax;
		prctl(PR_SET_NAME, "a) b(c");
		signal(SIGRTMAX, sai);
		sigemptyset(&rtmax);
		sigaddset(&rtmax, SIGRTMAX);
		sigprocmask(SIG_UNBLOCK, &rtmax, NULL);
		write(pronto, "x", 1);
		close(pronto);
		for (;;) pause();
	}
	strcpy(nome, tipo == 3 ? "a) b(c" : tipo == 4 ? "outro" : "vitima");
	prctl(PR_SET_NAME, nome);
	if (tipo != 3) {
		struct sigaction sa = { 0 };
		sa.sa_handler = trata;
		sigaction(SIGHUP, &sa, NULL);
		sigaction(SIGUSR1, &sa, NULL);
		sigaction(SIGUSR2, &sa, NULL);
		sigaction(SIGRTMIN + 1, &sa, NULL);
		signal(SIGINT, SIG_IGN);
	}
	if (tipo == 4) {
		setgid(54321);
		setuid(54321);
	}
	write(pronto, "x", 1);
	close(pronto);
	for (;;) {
		siginfo_t si;
		int s = sigwaitinfo(&tudo, &si);
		if (s < 0)
			continue;
		if (s == SIGRTMAX && si.si_code == SI_QUEUE && si.si_value.sival_int == 424242)
			_exit(0);
		char b[160];
		int n = snprintf(b, sizeof(b), "sig=%d code=%d val=%d de=%s\n", s, si.si_code,
				 si.si_code == SI_QUEUE ? si.si_value.sival_int : 0,
				 si.si_pid == 1 ? "ninho" : si.si_pid == 7 ? "kill" : "outro");
		write(wfd, b, n);
	}
}

int main(int argc, char **argv)
{
	if (argc < 4 || getpid() != 1) {
		fprintf(stderr, "uso: kill_ninho MODO PROGRAMA ARGV0 ARGS (como PID 1)\n");
		return 2;
	}
	/* sessão e grupo próprios: "kill 0" e "kill -- -GRUPO" não podem sair do namespace */
	setsid();
	FILE *rel = fdopen(3, "w");
	if (!rel)
		return 2;
	for (int i = 0; i < NV; i++) {
		int p[2], q[2];
		pipe2(p, O_CLOEXEC);
		pipe2(q, O_CLOEXEC);
		vp[i] = fork();
		if (vp[i] == 0) {
			close(p[0]);
			close(q[0]);
			close(3);
			vitima(i < 2 ? 1 : i, p[1], q[1]);
		}
		close(p[1]);
		close(q[1]);
		char c;
		read(q[0], &c, 1);
		close(q[0]);
		vfd[i] = p[0];
	}
	pid_t k = fork();
	if (k == 0) {
		const char *m = argv[1];
		if (!strcmp(m, "full1") || !strcmp(m, "full2")) {
			int fd = open("/dev/full", O_WRONLY);
			dup2(fd, m[4] == '1' ? 1 : 2);
			close(fd);
		} else if (!strcmp(m, "fecha1"))
			close(1);
		else if (!strcmp(m, "fecha2"))
			close(2);
		close(3);
		execv(argv[2], argv + 3);
		_exit(127);
	}
	int st;
	waitpid(k, &st, 0);
	fflush(stdout);
	if (WIFEXITED(st))
		fprintf(rel, "kill: saiu %d\n", WEXITSTATUS(st));
	else
		fprintf(rel, "kill: sinal %d\n", WTERMSIG(st));
	/* acorda quem parou e manda o "fim" pras vítimas que anotam */
	struct timespec t = { 0, 3000000 };
	nanosleep(&t, NULL);
	for (int i = 0; i < NV; i++) {
		kill(vp[i], SIGCONT);
		if (i == 2 || i == 3)
			continue;
		union sigval v = { .sival_int = 424242 };
		sigqueue(vp[i], SIGRTMAX, v);
	}
	for (int i = 0; i < NV; i++) {
		char b[4096];
		ssize_t n;
		int w = 0;
		if (i == 2) {
			nanosleep(&t, NULL);
			w = waitpid(vp[i], &st, WNOHANG);
			if (w == 0) {
				fprintf(rel, "v%d: viva\n", i + 2);
				kill(vp[i], SIGKILL);
				waitpid(vp[i], &st, 0);
			} else
				fprintf(rel, "v%d: morreu %s %d\n", i + 2, WIFSIGNALED(st) ? "sinal" : "saida",
					WIFSIGNALED(st) ? WTERMSIG(st) : WEXITSTATUS(st));
			continue;
		}
		fprintf(rel, "v%d:", i + 2);
		if (i == 3) {
			char nm[64], l[256];
			snprintf(nm, sizeof(nm), "/proc/%d/status", vp[i]);
			FILE *f = fopen(nm, "r");
			while (f && fgets(l, sizeof(l), f))
				if (!strncmp(l, "SigPnd", 6) || !strncmp(l, "ShdPnd", 6) || !strncmp(l, "State", 5))
					fputs(l, rel);
			if (f)
				fclose(f);
		}
		fflush(rel);
		if (i == 3) {
			union sigval v = { .sival_int = 424242 };
			sigqueue(vp[i], SIGRTMAX, v);
		}
		while ((n = read(vfd[i], b, sizeof(b))) > 0)
			fwrite(b, 1, n, rel);
		waitpid(vp[i], &st, 0);
		fprintf(rel, " fim %s %d\n", WIFSIGNALED(st) ? "sinal" : "saida",
			WIFSIGNALED(st) ? WTERMSIG(st) : WEXITSTATUS(st));
	}
	fclose(rel);
	return 0;
}
