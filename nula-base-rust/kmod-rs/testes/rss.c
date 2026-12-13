/* mede o pico de RSS (ru_maxrss, KB) de um programa: fork + exec + wait4, saída em /dev/null */
#include <fcntl.h>
#include <stdio.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>
int main(int argc, char **argv) {
	pid_t p = fork();
	if (p == 0) {
		int fd = open("/dev/null", O_WRONLY);
		dup2(fd, 1); dup2(fd, 2);
		execv(argv[1], argv + 1);
		_exit(127);
	}
	int st; struct rusage ru;
	wait4(p, &st, 0, &ru);
	printf("%ld\n", ru.ru_maxrss);
	return 0;
}
