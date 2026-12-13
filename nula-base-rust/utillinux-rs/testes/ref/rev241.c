/* rev241: o laço principal do rev do util-linux 2.41.4 (text-utils/rev.c, licença BSD), só pra
 * servir de referência nos casos em que o rev 2.39 do Ubuntu trava (sequência multibyte
 * inválida, diretório). Mensagens de uso/ajuda e -V não estão aqui: essas vêm do 2.39.
 * Compilar: gcc -O2 -o /tmp/ul-rev241 testes/ref/rev241.c */
#define _GNU_SOURCE
#include <err.h>
#include <errno.h>
#include <getopt.h>
#include <locale.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wchar.h>

static int flush_std(FILE *s) {
	int fd; errno = 0;
	if (ferror(s) != 0 || fflush(s) != 0) goto error;
	if ((fd = fileno(s)) < 0 || (fd = dup(fd)) < 0 || close(fd) != 0) goto error;
	return 0;
error:
	return (errno == EBADF) ? 0 : EOF;
}
static void close_stdout(void) {
	if (flush_std(stdout) != 0 && !(errno == EPIPE)) {
		if (errno) warn("write error"); else warnx("write error");
		_exit(EXIT_FAILURE);
	}
	if (flush_std(stderr) != 0) _exit(EXIT_FAILURE);
}
static wint_t fgetwc_or_err(FILE *stream) {
	wint_t ret; errno = 0; ret = fgetwc(stream);
	if (ret == WEOF && errno != 0) err(EXIT_FAILURE, "fgetwc() failed");
	return ret;
}
static void sig_handler(int signo) { (void)signo; _exit(EXIT_SUCCESS); }
static void reverse_str(wchar_t *str, size_t n) {
	for (size_t i = 0; i < n / 2; ++i) { wchar_t t = str[i]; str[i] = str[n-1-i]; str[n-1-i] = t; }
}
static size_t read_line(wchar_t sep, wchar_t *str, size_t n, FILE *stream) {
	size_t r = 0;
	while (r < n) { wint_t c = fgetwc_or_err(stream); if (c == WEOF) break; str[r++] = c; if ((wchar_t)c == sep) break; }
	return r;
}
static void write_line(wchar_t *str, size_t n, FILE *stream) { for (size_t i = 0; i < n; i++) fputwc(str[i], stream); }
int main(int argc, char *argv[]) {
	char const *filename = "stdin"; wchar_t *buf; wchar_t sep = L'\n';
	size_t len, bufsiz = BUFSIZ; FILE *fp = stdin; int ch, rval = EXIT_SUCCESS; uintmax_t line;
	static const struct option longopts[] = { { "zero", no_argument, NULL, '0' }, { "version", no_argument, NULL, 'V' }, { "help", no_argument, NULL, 'h' }, { NULL, 0, NULL, 0 } };
	setlocale(LC_ALL, ""); atexit(close_stdout);
	signal(SIGINT, sig_handler); signal(SIGTERM, sig_handler);
	while ((ch = getopt_long(argc, argv, "Vh0", longopts, NULL)) != -1)
		switch (ch) { case '0': sep = L'\0'; break; default: fprintf(stderr, "Try '%s --help' for more information.\n", program_invocation_short_name); exit(EXIT_FAILURE); }
	argc -= optind; argv += optind;
	buf = malloc(bufsiz * sizeof(wchar_t));
	do {
		if (*argv) {
			if ((fp = fopen(*argv, "r")) == NULL) { warn("cannot open %s", *argv); rval = EXIT_FAILURE; ++argv; continue; }
			filename = *argv++;
		}
		line = 0;
		while (!feof(fp)) {
			len = read_line(sep, buf, bufsiz, fp);
			while (len == bufsiz && !feof(fp)) { bufsiz *= 2; buf = realloc(buf, bufsiz * sizeof(wchar_t)); len += read_line(sep, &buf[len], bufsiz/2, fp); }
			if (ferror(fp)) { warn("%s: %ju", filename, line); rval = EXIT_FAILURE; break; }
			if (len == 0) continue;
			reverse_str(buf, buf[len - 1] == sep ? len - 1 : len);
			write_line(buf, len, stdout);
			line++;
		}
		if (fp != stdin) fclose(fp);
	} while (*argv);
	free(buf);
	return rval;
}
