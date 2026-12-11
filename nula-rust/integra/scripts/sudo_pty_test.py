# Testa o fluxo de senha do sudo-rs via PAM num pseudo-terminal.
import os, pty, sys, time
sudo, pw = sys.argv[1], sys.argv[2]
def run(password):
    pid, fd = pty.fork()
    if pid == 0:
        os.execv("/usr/bin/setpriv", ["setpriv", "--reuid=nulatest", "--regid=nulatest", "--init-groups", "--", sudo, "-k", "id", "-u"])
    out = b""; sent = False; t0 = time.time()
    while time.time() - t0 < 20:
        try:
            chunk = os.read(fd, 1024)
        except OSError:
            break
        if not chunk: break
        out += chunk
        if not sent and b"assword" in out:
            os.write(fd, password.encode() + b"\n"); sent = True
            if password != pw:  # erra 3 vezes
                for _ in range(2):
                    time.sleep(2.5); os.write(fd, password.encode() + b"\n")
    _, st = os.waitpid(pid, 0)
    return os.waitstatus_to_exitcode(st), out.decode(errors="replace")
rc, out = run(pw); print("senha certa: rc=%d saida=%r" % (rc, out.strip()[-60:]))
rc2, out2 = run("errada"); print("senha errada: rc=%d saida=%r" % (rc2, out2.strip()[-120:]))
sys.exit(0 if rc == 0 and out.strip().endswith("0") and rc2 != 0 else 1)
