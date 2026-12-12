//! Eleição do culpado. Função pura: recebe as evidências da janela em volta
//! do engasgo e devolve o veredito. Toda a coleta fica no main.rs.

#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub tgid: u32,
    pub nome: String,
    pub kernel: bool,
    pub jogo: bool,
    /// serviço runit dono do processo (pra sugerir pausar)
    pub servico: Option<String>,
}

impl Proc {
    pub fn mostrar(&self) -> String {
        if self.jogo {
            return format!("o próprio jogo ({})", self.nome);
        }
        if self.kernel {
            return format!("kernel: {}", self.nome);
        }
        match &self.servico {
            Some(s) if s != &self.nome => format!("{} (serviço {s})", self.nome),
            _ => self.nome.clone(),
        }
    }

    /// chave pra contar repetições no histórico
    pub fn chave(&self) -> String {
        if self.kernel {
            format!("kernel:{}", self.nome)
        } else {
            self.servico.clone().unwrap_or_else(|| self.nome.clone())
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Evidencia {
    pub quadro_ms: f64,
    pub mediana_ms: f64,
    /// tempo de CPU roubado do jogo, por processo (ms); sem eBPF fica vazio
    pub cpu: Vec<(Proc, f64)>,
    pub bpf: bool,
    /// tempo que as threads do jogo ficaram na fila esperando CPU (ms)
    pub espera_cpu_ms: f64,
    /// tempo das threads do jogo em sono D (disco, memória, lock do kernel) e a linha de base
    pub bloqueio_ms: f64,
    pub bloqueio_base_ms: f64,
    /// PSI "some" na janela e a linha de base (mesma duração)
    pub psi_io_ms: f64,
    pub psi_io_base_ms: f64,
    pub psi_mem_ms: f64,
    pub psi_mem_base_ms: f64,
    /// falhas de página maiores do jogo na janela e a base
    pub majflt: f64,
    pub majflt_base: f64,
    /// bytes mandados pro disco na janela por processo (+ páginas que ele sujou
    /// nos últimos segundos, que o kernel escreve depois em nome dele)
    pub disco: Vec<(Proc, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Cpu,
    Disco,
    Memoria,
    Nenhum,
}

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Cpu => "cpu",
            Tipo::Disco => "disco",
            Tipo::Memoria => "memoria",
            Tipo::Nenhum => "nenhum",
        }
    }
    pub fn de(s: &str) -> Tipo {
        match s {
            "cpu" => Tipo::Cpu,
            "disco" => Tipo::Disco,
            "memoria" => Tipo::Memoria,
            _ => Tipo::Nenhum,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Veredito {
    pub tipo: Tipo,
    pub culpado: Option<Proc>,
    /// quanto do engasgo o culpado explica (ms)
    pub explica_ms: f64,
    /// frase curta: "indexador usando a CPU (41 ms)"
    pub frase: String,
}

pub struct Regras {
    pub minima_ms: f64,
    pub fracao: f64,
}

const DISCO_MIN_BYTES: u64 = 256 * 1024;

/// disco de um programa a partir do qual a culpa de um kworker ganha a dica de quem sujou
const KWORKER_DICA_BYTES: u64 = 64 << 20;

pub fn eleger(e: &Evidencia, r: &Regras) -> Veredito {
    let excesso = (e.quadro_ms - e.mediana_ms).max(0.0);
    let limite = r.minima_ms.max(r.fracao * excesso);

    // CPU: soma de tudo que rodou na CPU do jogo enquanto ele esperava
    let mut cpu: Vec<&(Proc, f64)> = e.cpu.iter().filter(|(p, _)| !p.jogo).collect();
    cpu.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let cpu_total: f64 = cpu.iter().map(|x| x.1).sum();

    // disco/memória: o jogo dormindo em D além do normal
    let d_excesso = (e.bloqueio_ms - e.bloqueio_base_ms).max(0.0);
    let psi_io = (e.psi_io_ms - e.psi_io_base_ms).max(0.0);
    let psi_mem = (e.psi_mem_ms - e.psi_mem_base_ms).max(0.0);
    let falhas = (e.majflt - e.majflt_base).max(0.0);
    let memoria = psi_mem >= 1.0 && (falhas >= 1.0 || psi_mem >= psi_io);
    let espera_io = if e.bpf {
        d_excesso
    } else {
        // sem eBPF só dá pra ver o sistema todo: mais fraco, exige o dobro
        psi_io.max(psi_mem) / 2.0
    };
    // sem sinal no sistema (PSI parado e nenhuma falha de página), D é lock do próprio jogo
    let espera_io = if psi_io < 0.5 && psi_mem < 0.5 && falhas < 1.0 { 0.0 } else { espera_io };

    let mut disco: Vec<&(Proc, u64)> = e.disco.iter().collect();
    disco.sort_by(|a, b| b.1.cmp(&a.1));

    if cpu_total >= limite && cpu_total >= espera_io {
        let (p, ms) = cpu[0];
        let outros = cpu_total - ms;
        let frase = if outros > ms * 0.5 {
            format!("{} usando a CPU do jogo ({:.0} ms; outros {:.0} ms)", p.mostrar(), ms, outros)
        } else {
            format!("{} usando a CPU do jogo ({:.0} ms)", p.mostrar(), ms)
        };
        // kworker comendo CPU com um programa despejando muito no disco: quase sempre é o
        // kernel gravando (ou comprimindo, no btrfs) o que esse programa escreveu
        let frase = match disco.iter().find(|(q, b)| !q.jogo && !q.kernel && *b >= KWORKER_DICA_BYTES) {
            Some((q, b)) if p.kernel && p.nome.starts_with("kworker") => {
                format!("{frase}; provavelmente gravando o que {} escreveu ({:.0} MB)", q.mostrar(), *b as f64 / 1048576.0)
            }
            _ => frase,
        };
        return Veredito { tipo: Tipo::Cpu, culpado: Some(p.clone()), explica_ms: cpu_total, frase };
    }

    if espera_io >= limite {
        let tipo = if memoria { Tipo::Memoria } else { Tipo::Disco };
        // quem mais mexeu no disco na janela, fora o jogo; programa antes de thread do kernel
        // (o kworker que escreve costuma estar só gravando o que outro sujou)
        let fora = disco
            .iter()
            .find(|(p, b)| !p.jogo && !p.kernel && *b >= DISCO_MIN_BYTES)
            .or_else(|| disco.iter().find(|(p, b)| !p.jogo && *b >= DISCO_MIN_BYTES));
        let jogo_top = disco.first().filter(|(p, b)| p.jogo && *b >= DISCO_MIN_BYTES);
        let mb = |b: u64| b as f64 / 1048576.0;
        let (culpado, frase) = match (tipo, fora, jogo_top) {
            (Tipo::Memoria, Some((p, b)), _) => (Some(p.clone()), format!("falta de RAM; {} mexendo no disco ({:.1} MB)", p.mostrar(), mb(*b))),
            (Tipo::Memoria, None, _) => (None, format!("falta de RAM ({:.0} falhas de página no jogo)", falhas)),
            (_, _, Some((p, b))) => (Some(p.clone()), format!("o próprio jogo lendo o disco ({:.1} MB)", mb(*b))),
            (_, Some((p, b)), None) => (Some(p.clone()), format!("{} usando o disco ({:.1} MB)", p.mostrar(), mb(*b))),
            (_, None, None) => (None, "disco lento (sem dono claro)".to_string()),
        };
        let frase = format!("{frase}; jogo esperou {:.0} ms", espera_io);
        return Veredito { tipo, culpado, explica_ms: espera_io, frase };
    }

    Veredito {
        tipo: Tipo::Nenhum,
        culpado: None,
        explica_ms: cpu_total.max(espera_io),
        frase: "sem culpado de fora (GPU, driver ou o próprio jogo)".to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(nome: &str) -> Proc {
        Proc { tgid: 100, nome: nome.into(), kernel: false, jogo: false, servico: None }
    }
    #[test]
    fn kworker_com_dica_de_quem_escreveu() {
        let mut k = p("kworker");
        k.kernel = true;
        let e = Evidencia { quadro_ms: 67.0, mediana_ms: 17.0, bpf: true, cpu: vec![(k, 40.0)], disco: vec![(p("cp"), 800 << 20)], ..Default::default() };
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Cpu);
        assert_eq!(v.culpado.unwrap().nome, "kworker");
        assert!(v.frase.contains("o que cp escreveu (800 MB)"), "{}", v.frase);
    }

    fn regras() -> Regras {
        Regras { minima_ms: 4.0, fracao: 0.25 }
    }
    fn base() -> Evidencia {
        Evidencia { quadro_ms: 64.0, mediana_ms: 16.0, bpf: true, ..Default::default() }
    }

    #[test]
    fn cpu_culpado_claro() {
        let mut e = base();
        e.cpu = vec![(p("kworker"), 0.3), (p("culpado-cpu"), 47.0), (p("Xorg"), 1.0)];
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Cpu);
        assert_eq!(v.culpado.unwrap().nome, "culpado-cpu");
        assert!(v.frase.contains("47 ms"), "{}", v.frase);
    }

    #[test]
    fn ruido_pequeno_nao_acusa() {
        // o jogo travou sozinho (ex.: compilando shader); só migalhas de CPU de outros
        let mut e = base();
        e.cpu = vec![(p("pipewire"), 0.8), (p("Xorg"), 1.2)];
        e.psi_io_ms = 0.2;
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Nenhum);
        assert!(v.culpado.is_none());
    }

    #[test]
    fn limite_cresce_com_o_engasgo() {
        // 10 ms de CPU roubada não explica um quadro de 200 ms (25% de 184 = 46)
        let mut e = base();
        e.quadro_ms = 200.0;
        e.cpu = vec![(p("algo"), 10.0)];
        assert_eq!(eleger(&e, &regras()).tipo, Tipo::Nenhum);
    }

    #[test]
    fn disco_com_dono() {
        let mut e = base();
        e.bloqueio_ms = 40.0;
        e.bloqueio_base_ms = 2.0;
        e.psi_io_ms = 60.0;
        e.psi_io_base_ms = 5.0;
        e.cpu = vec![(p("Xorg"), 1.0)];
        let mut j = p("jogo.exe");
        j.jogo = true;
        e.disco = vec![(p("baloo_file"), 80 << 20), (j, 1 << 20)];
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Disco);
        assert_eq!(v.culpado.unwrap().nome, "baloo_file");
    }

    #[test]
    fn disco_prefere_programa_ao_kworker() {
        let mut e = base();
        e.bloqueio_ms = 40.0;
        e.psi_io_ms = 60.0;
        let mut k = p("kworker");
        k.kernel = true;
        e.disco = vec![(k, 300 << 20), (p("dd"), 200 << 20)];
        assert_eq!(eleger(&e, &regras()).culpado.unwrap().nome, "dd");
    }

    #[test]
    fn jogo_lendo_disco_ele_mesmo() {
        let mut e = base();
        e.bloqueio_ms = 40.0;
        e.psi_io_ms = 40.0;
        let mut j = p("jogo.exe");
        j.jogo = true;
        e.disco = vec![(j, 30 << 20), (p("syncthing"), 1 << 20)];
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Disco);
        assert!(v.culpado.unwrap().jogo);
    }

    #[test]
    fn d_sem_pressao_no_sistema_e_lock_do_jogo() {
        // jogo dormiu em D, mas o PSI não mexeu e não teve falha de página
        let mut e = base();
        e.bloqueio_ms = 40.0;
        assert_eq!(eleger(&e, &regras()).tipo, Tipo::Nenhum);
    }

    #[test]
    fn memoria() {
        let mut e = base();
        e.bloqueio_ms = 30.0;
        e.psi_mem_ms = 25.0;
        e.psi_io_ms = 10.0;
        e.majflt = 120.0;
        let v = eleger(&e, &regras());
        assert_eq!(v.tipo, Tipo::Memoria);
        assert!(v.frase.contains("falta de RAM"));
    }

    #[test]
    fn disco_constante_de_fundo_nao_conta() {
        // um dd que roda o tempo todo: PSI alto, mas igual à linha de base
        let mut e = base();
        e.bloqueio_ms = 3.0;
        e.bloqueio_base_ms = 3.0;
        e.psi_io_ms = 200.0;
        e.psi_io_base_ms = 200.0;
        e.disco = vec![(p("dd"), 100 << 20)];
        assert_eq!(eleger(&e, &regras()).tipo, Tipo::Nenhum);
    }

    #[test]
    fn kernel_e_servico_no_nome() {
        let mut k = p("kworker");
        k.kernel = true;
        assert_eq!(k.mostrar(), "kernel: kworker");
        assert_eq!(k.chave(), "kernel:kworker");
        let mut s = p("tracker-miner-f");
        s.servico = Some("tracker".into());
        assert_eq!(s.mostrar(), "tracker-miner-f (serviço tracker)");
        assert_eq!(s.chave(), "tracker");
    }
}
