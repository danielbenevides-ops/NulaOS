#!/usr/bin/env python3
"""Roda um teste no QEMU (TCG, sem KVM) com OVMF e grava cada linha do console com o tempo do host.

  rodar.py <disco-base> <saida.log> <plano> [--suspender N] [--limite S] [--direto <kernel>]

<plano> são linhas KEY=valor gravadas em /boot/efi/plano no convidado.
--suspender N: aperta o botão de ligar (ACPI) N vezes, esperando suspender e acordando pelo QMP.
"""
import json, os, shutil, socket, subprocess, sys, tempfile, time

base, saida, plano = sys.argv[1], sys.argv[2], sys.argv[3]
susp = int(sys.argv[sys.argv.index('--suspender') + 1]) if '--suspender' in sys.argv else 0
limite = float(sys.argv[sys.argv.index('--limite') + 1]) if '--limite' in sys.argv else 900

d = tempfile.mkdtemp()
disco, vars_ = f'{d}/disco.img', f'{d}/vars.fd'
shutil.copy(base, disco)
shutil.copy('/usr/share/OVMF/OVMF_VARS_4M.fd', vars_)
open(f'{d}/plano', 'w').write(plano.replace(';', '\n') + '\n')
subprocess.run(['mcopy', '-o', '-i', f'{disco}@@1M', f'{d}/plano', '::/plano'], check=True)
qmp_path = f'{d}/qmp'
cmd = ['qemu-system-x86_64', '-machine', 'q35', '-m', '1024', '-smp', '2', '-nic', 'none',
       '-global', 'ICH9-LPC.disable_s3=0',
       '-drive', 'if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd',
       '-drive', f'if=pflash,format=raw,file={vars_}',
       '-drive', f'if=virtio,format=raw,file={disco}',
       '-vga', 'std', '-display', 'none', '-serial', 'stdio', '-monitor', 'none',
       '-qmp', f'unix:{qmp_path},server=on,wait=off']
if '--direto' in sys.argv:
    # SeaBIOS + -kernel: o S3 do OVMF não volta nesta máquina (TCG), então o teste de suspender usa isto
    i = cmd.index('-drive'); del cmd[i:i + 4]
    cmd += ['-kernel', sys.argv[sys.argv.index('--direto') + 1], '-append',
            'console=ttyS0 root=/dev/vda2 rw rootfstype=ext4 init=/usr/bin/nulit loglevel=7 no_console_suspend']
t0 = time.monotonic()
p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stdin=subprocess.DEVNULL, stderr=subprocess.STDOUT)
os.set_blocking(p.stdout.fileno(), False)
out = open(saida, 'w')
def grava(txt):
    out.write(f'{time.monotonic() - t0:10.3f} {txt}\n'); out.flush()

qmp = None
def qmp_cmd(c):
    global qmp
    if qmp is None:
        qmp = socket.socket(socket.AF_UNIX); qmp.connect(qmp_path); qmp.settimeout(5)
        qmp.recv(4096); qmp.sendall(b'{"execute":"qmp_capabilities"}\n'); qmp.recv(4096)
    qmp.sendall(json.dumps({'execute': c}).encode() + b'\n')
    r = b''
    while b'"return"' not in r and b'"error"' not in r:
        r += qmp.recv(65536)
    return r.decode()

def status():
    r = qmp_cmd('query-status')
    for l in r.splitlines():
        if '"return"' in l:
            return json.loads(l)['return']['status']

buf, fim, susp_feitos, estado = b'', False, 0, None
ultimo = time.monotonic()
while time.monotonic() - t0 < limite:
    try:
        ch = os.read(p.stdout.fileno(), 65536)
    except BlockingIOError:
        ch = None
    if ch == b'':
        break
    if ch:
        buf += ch
        while b'\n' in buf:
            l, buf = buf.split(b'\n', 1)
            l = l.decode('utf-8', 'replace').rstrip('\r')
            grava(l)
            if 'TESTE FIM' in l:
                fim = True
            if susp and 'pronto pra suspender' in l:
                estado = 'apertar'
    else:
        time.sleep(0.005)
    if p.poll() is not None:
        break
    if estado == 'apertar':
        time.sleep(6)  # o nula-botao ignora o que chega até 3 s depois de acordar
        grava('HOST botao de ligar'); qmp_cmd('system_powerdown'); estado = 'esperando'
    elif estado == 'esperando':
        if status() == 'suspended':
            grava('HOST suspenso'); time.sleep(2)
            grava('HOST acordar'); qmp_cmd('system_wakeup'); estado = 'acordando'
    elif estado == 'acordando':
        if 'TESTE acordou' in open(saida).read().split('HOST acordar')[-1]:
            susp_feitos += 1
            estado = 'apertar' if susp_feitos < susp else None
            if estado is None:
                grava('HOST fim dos ciclos de suspender'); fim = True; break
    if fim and p.poll() is None and susp:
        break
if p.poll() is None:
    time.sleep(3 if fim and not susp else 0)
    p.kill()
grava(f'HOST saiu fim={fim}')
shutil.rmtree(d)
