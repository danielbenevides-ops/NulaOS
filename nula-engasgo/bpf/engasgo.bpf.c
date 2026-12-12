// SPDX-License-Identifier: GPL-2.0 OR BSD-2-Clause
//
// nula-engasgo: programa eBPF que anota QUEM tirou a CPU do jogo.
//
// Ideia: para cada CPU, o kernel sabe quantas threads do jogo estão
// prontas pra rodar mas esperando naquela CPU (preemptadas ou recém
// acordadas). Enquanto esse número for > 0, todo o tempo de quem está
// rodando ali é "tempo roubado" do jogo e vai pra conta dele.
//
// Sem libbpf, sem CO-RE, sem BTF: só tracepoints com formato do tracefs.
// Os offsets dos campos NÃO ficam fixos aqui: o lado Rust lê
// /sys/kernel/tracing/events/.../format e preenche o mapa "campos".
// Assim o mesmo .o serve pra kernels em que o layout mudou
// (ex.: sched_migrate_task trocou comm[16] por __data_loc no 6.x).
//
// Compilar (bpf/gerar.sh faz isso; o .o pronto fica no repo e é embutido no binário):
//   clang -target bpf -mcpu=v3 -O2 -c engasgo.bpf.c -o engasgo.bpf.o

typedef unsigned char u8;
typedef unsigned int u32;
typedef int s32;
typedef unsigned long long u64;
typedef long long s64;

#define SEC(n) __attribute__((section(n), used))
#define SEMPRE static __attribute__((always_inline)) inline

// formato "antigo" (seção maps), que o carregador próprio entende
struct bpf_map_def {
	u32 type;
	u32 key_size;
	u32 value_size;
	u32 max_entries;
	u32 map_flags;
};

#define MAPA_HASH 1
#define MAPA_ARRAY 2
#define MAPA_LRU 9
#define BPF_ANY 0
#define BPF_NOEXIST 1

static void *(*bpf_map_lookup_elem)(void *map, const void *key) = (void *)1;
static long (*bpf_map_update_elem)(void *map, const void *key, const void *value, u64 flags) = (void *)2;
static long (*bpf_map_delete_elem)(void *map, const void *key) = (void *)3;
static u64 (*bpf_ktime_get_ns)(void) = (void *)5;
static u32 (*bpf_get_smp_processor_id)(void) = (void *)8;
static u64 (*bpf_get_current_pid_tgid)(void) = (void *)14;
static long (*bpf_get_current_comm)(void *buf, u32 size) = (void *)16;
static long (*bpf_probe_read_kernel)(void *dst, u32 size, const void *src) = (void *)113;

// ---- precisa bater com src/bpf.rs ----

// offsets dos campos, lidos do tracefs pelo userspace (índice 0)
struct campos {
	u32 sw_prev_pid;
	u32 sw_prev_state;
	u32 sw_prev_state_tam; // 4 ou 8
	u32 sw_next_pid;
	u32 wk_pid;
	u32 wk_cpu;
	u32 mg_pid;
	u32 mg_orig;
	u32 mg_dest;
	u32 bio_nr;
};

struct fila {
	u64 desde; // quando ficou pronta
	u32 cpu;   // em que CPU está esperando
	u32 pad;
};

struct cpu_est {
	u64 inicio;       // quando começou o trecho atual de quem roda aqui
	u64 espera_desde; // quando o "esperando" passou de 0 pra 1
	u32 esperando;    // threads do jogo prontas esperando nesta CPU
	u32 atual;        // tid de quem está rodando aqui
};

struct chave {
	u32 balde; // ktime >> 25 (~33,5 ms)
	u32 tgid;
};

struct valor {
	u64 ns;   // tempo roubado (roubo) ou bytes (disco)
	u64 n;    // quantas vezes
	char comm[16];
};

// tgids especiais no mapa roubo
#define ESPERA_CPU 0xfffffff0u // soma do tempo que threads do jogo ficaram na fila
// sono não interrompível (D: disco, memória, lock) de cada thread do jogo:
// chave tgid = BLOQUEIO | tid. Por thread porque uma thread que vive em D
// (ex.: a que carrega o mapa) é normal; o que interessa é quem saiu do normal.
#define BLOQUEIO 0x80000000u

#define BALDE_SHIFT 25

struct bpf_map_def SEC("maps") campos = { MAPA_ARRAY, 4, sizeof(struct campos), 1, 0 };
struct bpf_map_def SEC("maps") jogo = { MAPA_HASH, 4, 4, 64, 0 };
struct bpf_map_def SEC("maps") tids = { MAPA_LRU, 4, 4, 8192, 0 };
struct bpf_map_def SEC("maps") fila = { MAPA_LRU, 4, sizeof(struct fila), 8192, 0 };
struct bpf_map_def SEC("maps") bloq = { MAPA_LRU, 4, 8, 8192, 0 };
struct bpf_map_def SEC("maps") cpus = { MAPA_ARRAY, 4, sizeof(struct cpu_est), 1024, 0 };
struct bpf_map_def SEC("maps") roubo = { MAPA_LRU, sizeof(struct chave), sizeof(struct valor), 8192, 0 };
struct bpf_map_def SEC("maps") disco = { MAPA_LRU, sizeof(struct chave), sizeof(struct valor), 8192, 0 };
// páginas sujadas (escrita que o kernel manda pro disco depois, em nome de quem sujou)
struct bpf_map_def SEC("maps") sujo = { MAPA_LRU, sizeof(struct chave), sizeof(struct valor), 8192, 0 };

char licenca[] SEC("license") = "Dual BSD/GPL";

SEMPRE u32 le32(void *ctx, u32 off)
{
	u32 v = 0;
	bpf_probe_read_kernel(&v, 4, (char *)ctx + (off & 0xff));
	return v;
}

SEMPRE void soma(void *mapa, u32 balde, u32 tgid, u64 v)
{
	struct chave k = { balde, tgid };
	struct valor *p = bpf_map_lookup_elem(mapa, &k);
	if (p) {
		__sync_fetch_and_add(&p->ns, v);
		__sync_fetch_and_add(&p->n, 1);
		return;
	}
	struct valor nv = {};
	nv.ns = v;
	nv.n = 1;
	bpf_get_current_comm(nv.comm, sizeof(nv.comm));
	if (bpf_map_update_elem(mapa, &k, &nv, BPF_NOEXIST) != 0) {
		p = bpf_map_lookup_elem(mapa, &k);
		if (p) {
			__sync_fetch_and_add(&p->ns, v);
			__sync_fetch_and_add(&p->n, 1);
		}
	}
}

SEMPRE void cpu_mais(u32 cpu, u64 agora)
{
	struct cpu_est *e = bpf_map_lookup_elem(&cpus, &cpu);
	if (!e)
		return;
	u32 antes = __sync_fetch_and_add(&e->esperando, 1);
	if ((s32)antes <= 0) {
		e->esperando = 1;
		e->espera_desde = agora;
	}
}

SEMPRE void cpu_menos(u32 cpu)
{
	struct cpu_est *e = bpf_map_lookup_elem(&cpus, &cpu);
	if (!e)
		return;
	u32 antes = __sync_fetch_and_add(&e->esperando, (u32)-1);
	if ((s32)antes <= 0)
		e->esperando = 0; // conta torta (corrida rara): volta pro zero
}

SEMPRE void poe_na_fila(u32 tid, u32 cpu, u64 agora)
{
	struct fila f = { agora, cpu, 0 };
	if (bpf_map_update_elem(&fila, &tid, &f, BPF_NOEXIST) == 0)
		cpu_mais(cpu, agora);
}

// devolve há quanto tempo estava na fila (0 se não estava)
SEMPRE u64 tira_da_fila(u32 tid, u64 agora)
{
	struct fila *f = bpf_map_lookup_elem(&fila, &tid);
	if (!f)
		return 0;
	u64 desde = f->desde;
	u32 cpu = f->cpu;
	if (bpf_map_delete_elem(&fila, &tid) != 0)
		return 0;
	cpu_menos(cpu);
	return agora > desde ? agora - desde : 0;
}

SEC("tracepoint/sched/sched_switch")
int troca(void *ctx)
{
	u32 z = 0;
	struct campos *c = bpf_map_lookup_elem(&campos, &z);
	if (!c)
		return 0;
	u32 prev_pid = le32(ctx, c->sw_prev_pid);
	u32 next_pid = le32(ctx, c->sw_next_pid);
	u64 estado = 0;
	bpf_probe_read_kernel(&estado, 8, (char *)ctx + (c->sw_prev_state & 0xff));
	if (c->sw_prev_state_tam == 4)
		estado &= 0xffffffffull;

	u64 agora = bpf_ktime_get_ns();
	u32 cpu = bpf_get_smp_processor_id();
	struct cpu_est *e = bpf_map_lookup_elem(&cpus, &cpu);
	if (!e)
		return 0;

	// prev é a tarefa atual (o tracepoint roda antes da troca)
	u32 tgid = bpf_get_current_pid_tgid() >> 32;
	int prev_jogo = prev_pid != 0 && bpf_map_lookup_elem(&jogo, &tgid) != 0;

	// 1) quem estava rodando aqui enquanto o jogo esperava paga a conta
	if ((s32)e->esperando > 0 && prev_pid != 0 && !prev_jogo) {
		u64 desde = e->inicio > e->espera_desde ? e->inicio : e->espera_desde;
		if (desde && agora > desde)
			soma(&roubo, agora >> BALDE_SHIFT, tgid, agora - desde);
	}

	// 2) thread do jogo saindo da CPU
	if (prev_jogo) {
		u32 tg = tgid;
		bpf_map_update_elem(&tids, &prev_pid, &tg, BPF_ANY);
		tira_da_fila(prev_pid, agora); // entrada velha, se houver
		// bits 0..7 = S D T t X Z P I; nenhum = pronta (R, ou R+ = preemptada)
		if ((estado & 0xff) == 0)
			poe_na_fila(prev_pid, cpu, agora);
		else if (estado & 2) // D: esperando disco/memória/lock no kernel
			bpf_map_update_elem(&bloq, &prev_pid, &agora, BPF_ANY);
	}

	// 3) thread do jogo entrando na CPU: acabou a espera dela
	if (next_pid != 0 && bpf_map_lookup_elem(&tids, &next_pid)) {
		u64 d = tira_da_fila(next_pid, agora);
		if (d)
			soma(&roubo, agora >> BALDE_SHIFT, ESPERA_CPU, d);
	}

	e->inicio = agora;
	e->atual = next_pid;
	return 0;
}

SEC("tracepoint/sched/sched_wakeup")
int acorda(void *ctx)
{
	u32 z = 0;
	struct campos *c = bpf_map_lookup_elem(&campos, &z);
	if (!c)
		return 0;
	u32 pid = le32(ctx, c->wk_pid);
	if (!bpf_map_lookup_elem(&tids, &pid))
		return 0;
	u32 alvo = le32(ctx, c->wk_cpu);
	u64 agora = bpf_ktime_get_ns();

	u64 *b = bpf_map_lookup_elem(&bloq, &pid);
	if (b) {
		u64 desde = *b;
		if (bpf_map_delete_elem(&bloq, &pid) == 0 && agora > desde)
			soma(&roubo, agora >> BALDE_SHIFT, BLOQUEIO | pid, agora - desde);
	}

	struct cpu_est *e = bpf_map_lookup_elem(&cpus, &alvo);
	if (!e || e->atual == pid)
		return 0; // já está rodando
	poe_na_fila(pid, alvo, agora);
	return 0;
}

SEC("tracepoint/sched/sched_migrate_task")
int migra(void *ctx)
{
	u32 z = 0;
	struct campos *c = bpf_map_lookup_elem(&campos, &z);
	if (!c)
		return 0;
	u32 pid = le32(ctx, c->mg_pid);
	struct fila *f = bpf_map_lookup_elem(&fila, &pid);
	if (!f)
		return 0;
	u32 orig = le32(ctx, c->mg_orig);
	u32 dest = le32(ctx, c->mg_dest);
	if (f->cpu != orig || orig == dest)
		return 0;
	f->cpu = dest;
	cpu_menos(orig);
	cpu_mais(dest, bpf_ktime_get_ns());
	return 0;
}

SEC("tracepoint/block/block_bio_queue")
int disco_bio(void *ctx)
{
	u32 z = 0;
	struct campos *c = bpf_map_lookup_elem(&campos, &z);
	if (!c)
		return 0;
	u32 nr = le32(ctx, c->bio_nr);
	if (!nr)
		return 0;
	u32 tgid = bpf_get_current_pid_tgid() >> 32;
	soma(&disco, bpf_ktime_get_ns() >> BALDE_SHIFT, tgid, (u64)nr * 512);
	return 0;
}

// quem sujou páginas do cache (o kworker que escreve depois não é o culpado).
// Dois nomes: o tracepoint virou _folio no 5.17+.
SEMPRE int sujou(void)
{
	u32 tgid = bpf_get_current_pid_tgid() >> 32;
	soma(&sujo, bpf_ktime_get_ns() >> BALDE_SHIFT, tgid, 4096);
	return 0;
}

SEC("tracepoint/writeback/writeback_dirty_folio")
int sujou_folio(void *ctx)
{
	return sujou();
}

SEC("tracepoint/writeback/writeback_dirty_page")
int sujou_pagina(void *ctx)
{
	return sujou();
}
