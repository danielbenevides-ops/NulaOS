# Simula um toque num /dev/input/eventN de mentira (FIFO). Não bloqueia: se o daemon
# não abriu o dispositivo, imprime "sem-leitor".
import os, sys
try:
    fd = os.open(sys.argv[1], os.O_WRONLY | os.O_NONBLOCK)
    os.write(fd, b"\0" * 24); os.close(fd); print("ok")
except OSError:
    print("sem-leitor")
