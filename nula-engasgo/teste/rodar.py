#!/usr/bin/env python3
"""Teste de ponta a ponta do nula-engasgo (precisa root: eBPF e SCHED_FIFO).

    python3 teste/rodar.py [--bin CAMINHO] [--segundos 60] [cenário ...]

Cenários: cpu-fifo cpu-nice disco limpo parado custo (padrão: todos)

Cada cenário roda o jogo falso (quadros de 16,7 ms numa CPU, log no formato
do MangoHud), um culpado com "verdade" anotada (instantes em CLOCK_MONOTONIC)
e o nula-engasgo com --teste. Depois cruza os engasgos com a verdade.
"""
import os
import subprocess
import sys
import time

AQUI = os.path.dirname(os.path.abspath(__file__))
DIR = "/tmp/engasgo-teste"
BIN = "/tmp/engasgo-target/release/nula-engasgo"
SEG = 60
CPU_JOGO = 1


def mono():
    return time.monotonic_ns()


def compilar():
    os.makedirs(DIR, exist_ok=True)
    for n in ("jogo_falso", "culpado_cpu"):
        subprocess.run(["gcc", "-O2", "-pthread", "-w", "-o", f"{DIR}/{n}", f"{AQUI}/{n}.c"], check=True)
    grande = f"{DIR}/grande"
    if not os.path.exists(grande) or os.path.getsize(grande) < 1 << 30:
        subprocess.run(["dd", "if=/dev/urandom", f"of={grande}", "bs=1M", "count=1024", "status=none"], check=True)


def limpar_run(nome):
    run = f"{DIR}/{nome}"
    subprocess.run(["rm", "-rf", run])
    os.makedirs(f"{run}/mangohud")
    return run


def daemon(run, extra, pid=None, quadros=None):
    args = [BIN, "--teste", "-o", f"pasta_run={run}", "-o", f"historico={run}/historico", "-o", "notificar=nao"]
    if pid:
        args += ["--pid", str(pid)]
    if quadros:
        args += ["--quadros", quadros]
    args += extra
    return subprocess.Popen(args, stdout=open(f"{run}/saida", "w"), stderr=open(f"{run}/log", "w"))


def jogo(run, csv, extra=()):
    return subprocess.Popen([f"{DIR}/jogo_falso", "--csv", csv, "--cpu", str(CPU_JOGO), "--segundos", str(SEG), "--stats", f"{run}/stats", *extra])


def engasgos(run):
    out = []
    for l in open(f"{run}/saida"):
        c = l.rstrip("\n").split("\t")
        if c[0] == "ENGASGO":
            out.append({"ini": int(c[1]), "fim": int(c[2]), "ms": float(c[3]), "tipo": c[4], "quem": c[5], "explica": float(c[6]), "resto": " ".join(c[7:])})
    return out


def verdade(arq):
    try:
        return [int(x) for x in open(arq).read().split()]
    except FileNotFoundError:
        return []


def sobrepoe(e, a, b, folga=20_000_000):
    return e["ini"] - folga < b and e["fim"] + folga > a


def stats(run):
    try:
        return dict(kv.split("=") for kv in open(f"{run}/stats").read().split())
    except FileNotFoundError:
        return {}


def custo_daemon(pid):
    """CPU (ticks) do daemon e tempo de kernel dos programas eBPF (fdinfo, com bpf_stats_enabled)."""
    with open(f"/proc/{pid}/stat") as f:
        c = f.read().rsplit(")", 1)[1].split()
    ticks = int(c[11]) + int(c[12])
    bpf_ns, memlock = 0, 0
    for fd in os.listdir(f"/proc/{pid}/fdinfo"):
        try:
            t = open(f"/proc/{pid}/fdinfo/{fd}").read()
        except OSError:
            continue
        for l in t.splitlines():
            if l.startswith("run_time_ns:"):
                bpf_ns += int(l.split()[1])
            if l.startswith("memlock:"):
                memlock += int(l.split()[1])
    st = open(f"/proc/{pid}/status").read()
    rss = int([l for l in st.splitlines() if l.startswith("VmRSS")][0].split()[1])
    try:
        pss = int([l for l in open(f"/proc/{pid}/smaps_rollup").read().splitlines() if l.startswith("Pss:")][0].split()[1])
    except Exception:
        pss = -1
    return ticks, bpf_ns, rss, pss, memlock


def fechar(*ps):
    for p in ps:
        if p and p.poll() is None:
            p.terminate()
    for p in ps:
        if p:
            try:
                p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                p.kill()


def cenario_cpu(nice):
    nome = "cpu-nice" if nice else "cpu-fifo"
    run = limpar_run(nome)
    # integração com o nula-gamer: arquivo "PID NOME" + CSV achado sozinho na pasta do MangoHud
    csv = f"{run}/mangohud/jogofalso_2026-12-12_21-03-00.csv"
    j = jogo(run, csv)
    with open(f"{run}/jogos.tmp", "w") as f:
        f.write(f"{j.pid} jogo-falso\n")
    os.rename(f"{run}/jogos.tmp", f"{run}/jogos")
    d = daemon(run, ["-o", f"arquivo_jogos={run}/jogos", "-o", f"pasta_mangohud={run}/mangohud", "-o", "encurtar_kb=64"])
    c = subprocess.Popen([f"{DIR}/culpado_cpu", "--cpu", str(CPU_JOGO), "--segundos", str(SEG - 2), "--verdade", f"{run}/verdade", "--cada", "3"] + (["--nice"] if nice else []))
    j.wait()
    time.sleep(0.6)
    fechar(c, d)
    es = engasgos(run)
    rajadas = verdade(f"{run}/verdade")
    acertos = erros = perdidos = 0
    usados = set()
    detalhes_erro = []
    for t in rajadas:
        m = [i for i, e in enumerate(es) if sobrepoe(e, t, t + 60_000_000)]
        if not m:
            perdidos += 1
            continue
        usados.update(m)
        e = es[m[0]]
        if e["tipo"] == "cpu" and e["quem"] == "culpado-cpu":
            acertos += 1
        else:
            erros += 1
            detalhes_erro.append(f'{e["ms"]:.0f}ms {e["tipo"]} {e["quem"]} ({e["resto"]})')
    outros = [es[i] for i in range(len(es)) if i not in usados]
    print(f"\n[{nome}] rajadas do culpado: {len(rajadas)}  engasgos vistos: {len(es)}")
    print(f"  culpado certo: {acertos}/{len(rajadas)}   culpado errado: {erros}   rajada sem engasgo: {perdidos}")
    for x in detalhes_erro:
        print("   errado:", x)
    print(f"  engasgos fora das rajadas: {len(outros)} -> " + ", ".join(f'{e["ms"]:.0f}ms:{e["tipo"]}:{e["quem"]}' for e in outros))
    log = open(f"{run}/log").read()
    print("  sugestão no log:", "sim" if "apareceu" in log else "não", "| CSV encurtado:", os.path.getsize(csv) < 64 * 1024 + 4096)
    return {"cenario": nome, "rajadas": len(rajadas), "acertos": acertos, "erros": erros, "perdidos": perdidos, "fora": len(outros)}


def cenario_disco():
    run = limpar_run("disco")
    csv = f"{run}/quadros.csv"
    j = jogo(run, csv, ["--ler", f"{DIR}/grande"])
    time.sleep(0.2)
    d = daemon(run, [], pid=j.pid, quadros=csv)
    inter = []
    t_fim = time.monotonic() + SEG - 8
    time.sleep(4)
    while time.monotonic() < t_fim:
        a = mono()
        subprocess.run(["dd", "if=/dev/zero", f"of={DIR}/dd.out", "bs=1M", "count=512", "conv=fsync", "status=none"])
        inter.append((a, mono()))
        os.unlink(f"{DIR}/dd.out")
        time.sleep(4)
    j.wait()
    time.sleep(0.6)
    fechar(d)
    es = engasgos(run)
    dentro = [e for e in es if any(sobrepoe(e, a, b + 300_000_000) for a, b in inter)]
    fora = [e for e in es if e not in dentro]
    certo = [e for e in dentro if e["tipo"] == "disco" and e["quem"] == "dd"]
    print(f"\n[disco] dd rodou {len(inter)} vezes ({sum(b - a for a, b in inter) / 1e9:.1f} s no total); engasgos: {len(es)}")
    print(f"  durante o dd: {len(dentro)} engasgos, culpado dd/disco em {len(certo)}")
    conta = {}
    for e in dentro:
        k = f'{e["tipo"]}:{e["quem"]}'
        conta[k] = conta.get(k, 0) + 1
    print("   vereditos durante o dd:", conta)
    conta = {}
    for e in fora:
        k = f'{e["tipo"]}:{e["quem"]}'
        conta[k] = conta.get(k, 0) + 1
    print(f"  fora do dd: {len(fora)} engasgos ->", conta)
    return {"cenario": "disco", "dd": len(inter), "durante": len(dentro), "certos": len(certo), "fora": len(fora)}


def cenario_limpo():
    """O jogo trava sozinho (60 ms de CPU dele) e tem carga em OUTRAS CPUs: ninguém pode ser acusado."""
    run = limpar_run("limpo")
    csv = f"{run}/quadros.csv"
    j = jogo(run, csv, ["--auto-engasgo", "3", "--verdade", f"{run}/verdade"])
    time.sleep(0.2)
    d = daemon(run, [], pid=j.pid, quadros=csv)
    outras = [c for c in range(os.cpu_count()) if c != CPU_JOGO][:2]
    cargas = [subprocess.Popen(["taskset", "-c", str(c), f"{DIR}/culpado_cpu", "--cpu", str(c), "--segundos", str(SEG), "--ms", "2000", "--cada", "0.1", "--nome", "ocupado-outra", "--nice"]) for c in outras]
    j.wait()
    time.sleep(0.6)
    fechar(d, *cargas)
    es = engasgos(run)
    picos = verdade(f"{run}/verdade")
    casados = [e for e in es if any(sobrepoe(e, t, t + 60_000_000) for t in picos)]
    acusou = [e for e in casados if e["tipo"] != "nenhum"]
    fp_nosso = [e for e in acusou if e["quem"] in ("ocupado-outra", "jogo-falso")]
    outros = [e for e in es if e not in casados]
    print(f"\n[limpo] o jogo travou sozinho {len(picos)} vezes; engasgos vistos nesses picos: {len(casados)}")
    print(f"  acusou alguém de fora: {len(acusou)} (destes, acusando a carga das outras CPUs ou o próprio jogo como de fora: {len(fp_nosso)})")
    for e in acusou:
        print(f'   acusou: {e["ms"]:.0f}ms {e["tipo"]} {e["quem"]} ({e["resto"]})')
    print(f"  engasgos fora dos picos: {len(outros)} -> " + ", ".join(f'{e["ms"]:.0f}ms:{e["tipo"]}:{e["quem"]}' for e in outros))
    return {"cenario": "limpo", "picos": len(picos), "vistos": len(casados), "acusou": len(acusou), "fp": len(fp_nosso)}


def cenario_parado():
    """Só o jogo, nada mais: quantos engasgos aparecem do nada?"""
    run = limpar_run("parado")
    csv = f"{run}/quadros.csv"
    j = jogo(run, csv)
    time.sleep(0.2)
    d = daemon(run, [], pid=j.pid, quadros=csv)
    j.wait()
    time.sleep(0.6)
    fechar(d)
    es = engasgos(run)
    acus = [e for e in es if e["tipo"] != "nenhum"]
    print(f"\n[parado] engasgos sem culpado injetado: {len(es)}, com alguém acusado: {len(acus)} -> " + ", ".join(f'{e["ms"]:.0f}ms:{e["tipo"]}:{e["quem"]}' for e in es))
    return {"cenario": "parado", "engasgos": len(es), "acusados": len(acus)}


def cenario_custo():
    """Tempo de quadro do jogo falso sem e com o daemon; CPU e RAM do daemon."""
    try:
        open("/proc/sys/kernel/bpf_stats_enabled", "w").write("1")
    except OSError:
        pass
    res = {}
    for com in (False, True, False, True):
        run = limpar_run("custo-" + ("com" if com else "sem"))
        csv = f"{run}/quadros.csv"
        j = jogo(run, csv)
        d = None
        if com:
            time.sleep(0.2)
            d = daemon(run, [], pid=j.pid, quadros=csv)
            time.sleep(3)
            t0, c0 = time.monotonic(), custo_daemon(d.pid)
        j.wait()
        if com:
            t1, c1 = time.monotonic(), custo_daemon(d.pid)
            hz = os.sysconf("SC_CLK_TCK")
            cpu = (c1[0] - c0[0]) / hz / (t1 - t0) * 100
            bpf = (c1[1] - c0[1]) / 1e9 / (t1 - t0) * 100
            res.setdefault("daemon_cpu", []).append(cpu)
            res.setdefault("bpf_cpu", []).append(bpf)
            res["rss_kb"], res["pss_kb"], res["memlock_kb"] = c1[2], c1[3], c1[4] // 1024
        fechar(d)
        s = stats(run)
        res.setdefault("com" if com else "sem", []).append(s)
    try:
        open("/proc/sys/kernel/bpf_stats_enabled", "w").write("0")
    except OSError:
        pass
    print("\n[custo]")
    for k in ("sem", "com"):
        for s in res[k]:
            print(f"  {k} daemon: quadro média {s['quadro_media']} ms p99 {s['quadro_p99']} | trabalho média {s['trabalho_media']} ms p99 {s['trabalho_p99']}")
    print(f"  daemon (userspace): {', '.join(f'{x:.3f}%' for x in res['daemon_cpu'])} de um núcleo")
    print(f"  programas eBPF (kernel, somando todas as CPUs): {', '.join(f'{x:.3f}%' for x in res['bpf_cpu'])} de um núcleo")
    print(f"  RAM do daemon: RSS {res['rss_kb']} KB, PSS {res['pss_kb']} KB; mapas+programas eBPF (memlock, memória do kernel): {res['memlock_kb']} KB")
    return res


def main():
    global BIN, SEG
    a = sys.argv[1:]
    if "--bin" in a:
        i = a.index("--bin")
        BIN = a[i + 1]
        del a[i : i + 2]
    if "--segundos" in a:
        i = a.index("--segundos")
        SEG = int(a[i + 1])
        del a[i : i + 2]
    todos = ["cpu-fifo", "cpu-nice", "disco", "limpo", "parado", "custo"]
    quais = a or todos
    compilar()
    print(f"máquina: {os.cpu_count()} CPUs, kernel {os.uname().release}; jogo na CPU {CPU_JOGO}; {SEG} s por cenário")
    carga = open("/proc/loadavg").read().split()[:3]
    print("carga antes:", " ".join(carga))
    for q in quais:
        {"cpu-fifo": lambda: cenario_cpu(False), "cpu-nice": lambda: cenario_cpu(True), "disco": cenario_disco, "limpo": cenario_limpo, "parado": cenario_parado, "custo": cenario_custo}[q]()
    print("\ncarga depois:", " ".join(open("/proc/loadavg").read().split()[:3]))


if __name__ == "__main__":
    main()
