#!/usr/bin/env python3
# Sobe a VM uma vez e cronometra pelo relógio do host: até "login:" e até a linha do medidor.
# uso: boot.py <kernel> <imagem> <init> [extra do cmdline] [--initrd X] [--smp N] [--log arq]
import subprocess, sys, time, re, os, argparse
ap = argparse.ArgumentParser()
ap.add_argument('kernel'); ap.add_argument('img'); ap.add_argument('init'); ap.add_argument('extra', nargs='?', default='')
ap.add_argument('--initrd'); ap.add_argument('--smp', default='2'); ap.add_argument('--log'); ap.add_argument('--timeout', type=float, default=240)
ap.add_argument('--root', default='/dev/vda')
a = ap.parse_args()
cmd = f"console=ttyS0 root={a.root} ro {"" if "noquiet" in a.extra else "quiet"} panic=-1 {a.extra} init=/usr/local/bin/t0 -- {a.init}"
q = ['qemu-system-x86_64', '-accel', 'tcg,thread=multi', '-m', '1024', '-smp', a.smp, '-nographic', '-no-reboot',
     '-kernel', a.kernel, '-append', cmd, '-drive', f'file={a.img},if=virtio,format=raw,snapshot=on',
     '-nic', 'none', '-serial', 'stdio', '-monitor', 'none']
if a.initrd: q += ['-initrd', a.initrd]
t0 = time.monotonic()
p = subprocess.Popen(q, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
os.set_blocking(p.stdout.fileno(), False)
buf = b''; t_login = None; med = None
import select
while True:
    r, _, _ = select.select([p.stdout], [], [], 0.05)
    if r:
        d = p.stdout.read() or b''
        buf += d
        if t_login is None and b'login:' in buf: t_login = time.monotonic() - t0
        m = re.search(rb'NULIT-MED ([^\r\n]*)\r?\n', buf)
        if m and med is None:
            med = dict(kv.split('=', 1) for kv in m.group(1).decode().split() if '=' in kv)
            med['t_med'] = time.monotonic() - t0
    if p.poll() is not None: break
    if time.monotonic() - t0 > a.timeout: p.kill(); break
t_fim = time.monotonic() - t0
if a.log: open(a.log, 'wb').write(buf)
out = {'t_login_host': round(t_login, 3) if t_login else None, 't_fim': round(t_fim, 3)}
if med: out.update(med)
print(out, flush=True)
