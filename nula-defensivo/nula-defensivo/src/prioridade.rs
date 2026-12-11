//! Prioridade reservada: o componente continua tendo CPU, E/S e memória mesmo
//! com o resto do sistema brigando por elas. Tudo é melhor esforço: o que não
//! pegar (falta de permissão, kernel sem o recurso) fica registrado em
//! [`Aplicado`] e o programa segue.

use std::fmt;
use std::fs;
use std::io::Write;

#[derive(Debug, Clone)]
pub struct Perfil {
    /// nice desejado (-20 a 19). Negativo precisa de CAP_SYS_NICE.
    pub nice: i32,
    /// Prioridade SCHED_RR (1-99). 0 = não usar tempo real.
    /// Só use em laço guiado por evento; nunca em código que gira sem parar.
    pub tempo_real: i32,
    /// E/S em tempo real (classe RT, nível 0) em vez de best-effort.
    pub io_tempo_real: bool,
    /// Valor pra /proc/self/oom_score_adj (-1000 = nunca matar).
    pub oom_adj: i32,
    /// Nome do cgroup v2 reservado (peso alto de CPU, memory.min). None = não usar.
    pub cgroup: Option<&'static str>,
    /// memory.min do cgroup reservado, em bytes.
    pub memoria_minima: u64,
}

impl Perfil {
    /// Pra ferramentas que você abre com o sistema travado (monitor, console SOS).
    pub const RESGATE: Perfil = Perfil {
        nice: -15,
        tempo_real: 0,
        io_tempo_real: true,
        oom_adj: -900,
        cgroup: Some("nula.reservado"),
        memoria_minima: 64 << 20,
    };
    /// Pra quem decide quem morre (matador de OOM): não pode perder a vez.
    pub const VIGIA: Perfil = Perfil {
        nice: -20,
        tempo_real: 1,
        io_tempo_real: true,
        oom_adj: -1000,
        cgroup: Some("nula.reservado"),
        memoria_minima: 64 << 20,
    };
    /// Nada mudado (pra comparar com e sem defesa).
    pub const NENHUM: Perfil = Perfil {
        nice: 0,
        tempo_real: 0,
        io_tempo_real: false,
        oom_adj: 0,
        cgroup: None,
        memoria_minima: 0,
    };
}

#[derive(Debug, Default, Clone)]
pub struct Aplicado {
    pub nice: Option<i32>,
    pub tempo_real: bool,
    pub io: bool,
    pub oom: bool,
    pub cgroup: Option<String>,
}

impl fmt::Display for Aplicado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "nice={} rt={} io_rt={} oom={} cgroup={}",
            self.nice.map(|n| n.to_string()).unwrap_or("-".into()),
            self.tempo_real,
            self.io,
            self.oom,
            self.cgroup.as_deref().unwrap_or("-")
        )
    }
}

/// Aplica tudo menos o cgroup. É o que dá pra fazer antes da primeira tela:
/// mudar de cgroup custa ~20 ms (o kernel sincroniza RCU na migração), então
/// isso fica pra [`aplicar_cgroup`], depois de desenhar.
pub fn aplicar(p: &Perfil) -> Aplicado {
    let mut a = Aplicado::default();
    if p.nice != 0 {
        let ok = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, p.nice) } == 0;
        a.nice = ok.then_some(p.nice);
    }
    if p.tempo_real > 0 {
        let mut param: libc::sched_param = unsafe { std::mem::zeroed() };
        param.sched_priority = p.tempo_real;
        // RESET_ON_FORK: um filho (ex.: um `sh` aberto do console) não herda o RT.
        let pol = libc::SCHED_RR | libc::SCHED_RESET_ON_FORK;
        // syscall direta: no musl, sched_setscheduler() é um stub que devolve ENOSYS.
        a.tempo_real = unsafe { libc::syscall(libc::SYS_sched_setscheduler, 0, pol, &param) } == 0;
    }
    if p.io_tempo_real {
        const CLASSE_RT: i64 = 1;
        let valor = CLASSE_RT << 13; // nível 0, o mais alto
        let quem = 1; // IOPRIO_WHO_PROCESS
        a.io = unsafe { libc::syscall(libc::SYS_ioprio_set, quem, 0, valor) } == 0;
    }
    if p.oom_adj != 0 {
        a.oom = fs::write("/proc/self/oom_score_adj", p.oom_adj.to_string()).is_ok();
    }
    a
}

/// Acha onde o cgroup v2 está montado (unificado ou híbrido).
fn raiz_cgroup2() -> Option<String> {
    let m = fs::read_to_string("/proc/self/mounts").ok()?;
    m.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .find(|c| c.len() > 2 && c[2] == "cgroup2")
        .map(|c| c[1].to_string())
}

/// Entra no cgroup reservado (v2; se os controladores estiverem no v1, como no
/// modo híbrido, usa o cpu do v1). Chame depois da primeira tela.
pub fn aplicar_cgroup(p: &Perfil, a: &mut Aplicado) {
    if let Some(nome) = p.cgroup {
        a.cgroup = entrar_cgroup(nome, p.memoria_minima);
    }
}

fn entrar_cgroup(nome: &str, mem_min: u64) -> Option<String> {
    // Híbrido (padrão de muitas instalações com runit): CPU fica no v1.
    let v1 = format!("/sys/fs/cgroup/cpu/{nome}");
    if std::path::Path::new("/sys/fs/cgroup/cpu/cpu.shares").exists() {
        let _ = fs::create_dir(&v1);
        let _ = fs::write(format!("{v1}/cpu.shares"), "10240");
        // Com RT_GROUP_SCHED, um processo SCHED_RR só entra no grupo se o grupo
        // tiver orçamento de tempo real (0 por padrão).
        let _ = fs::write(format!("{v1}/cpu.rt_runtime_us"), "100000");
        if fs::write(format!("{v1}/cgroup.procs"), "0").is_ok() {
            return Some(v1);
        }
    }
    let raiz = raiz_cgroup2()?;
    let dir = format!("{raiz}/{nome}");
    let _ = fs::create_dir(&dir);
    // Liga os controladores no pai (pode falhar se já houver processos lá).
    let _ = fs::write(format!("{raiz}/cgroup.subtree_control"), "+cpu +memory +io");
    let _ = fs::write(format!("{dir}/cpu.weight"), "10000");
    if mem_min > 0 {
        let _ = fs::write(format!("{dir}/memory.min"), mem_min.to_string());
    }
    let mut f = fs::OpenOptions::new().write(true).open(format!("{dir}/cgroup.procs")).ok()?;
    f.write_all(b"0").ok()?;
    Some(dir)
}
