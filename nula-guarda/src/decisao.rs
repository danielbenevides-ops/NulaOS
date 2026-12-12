//! A decisão do nula-guarda: piorou ou não? Volta ou não?
//!
//! Tudo aqui é lógica pura (sem arquivo, sem relógio), pra dar pra testar com
//! `cargo test` cada caso: piora de RAM, piora de boot, ruído pequeno, histórico
//! curto, "manter mesmo assim" e boot que não termina.

/// Uma medição de um boot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Medicao {
    pub data: u64,
    /// do kernel até o último serviço ficar de pé (ms)
    pub boot_ms: u64,
    /// RAM parada do sistema: MemTotal − MemAvailable, sem a sessão do usuário (KiB)
    pub ram_kb: u64,
    /// RAM da sessão do usuário (processos com uid ≥ 1000), só pra informação (KiB)
    pub sessao_kb: u64,
    /// microtestes (µs, mediana das repetições)
    pub cpu_us: u64,
    pub arq_us: u64,
    pub proc_us: u64,
    /// serviços que não ficaram de pé
    pub faltou: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    /// medição normal; entra na base
    Boa,
    /// primeira medição depois de um update que piorou pouco: espera confirmar
    Pos,
    /// medição que fez o nula-guarda voltar; nunca entra na base
    Ruim,
    /// o PC estava ocupado na hora de medir (jogo aberto etc.); não vale
    Ocupado,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Registro {
    pub tipo: Tipo,
    pub m: Medicao,
    /// ponto de volta da atualização que estava sendo julgada (se havia)
    pub ponto: Option<u32>,
    /// "a base começa aqui" (o usuário mandou manter, ou não dava pra voltar)
    pub base: bool,
}

/// Atualização esperando ser julgada no próximo boot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pendente {
    pub ponto: Option<u32>,
    pub data: u64,
    pub pacotes: String,
    /// boots que começaram depois do update sem chegar ao fim (serviços de pé)
    pub tentativas: u32,
    /// quantas medições de confirmação já foram feitas
    pub remedidas: u32,
    /// o usuário pediu "manter" antes: a próxima medição vira base sem julgamento
    pub aceitar: bool,
    /// por que não há ponto (raiz não é btrfs, NULA_VOLTA=0…)
    pub sem_ponto: String,
    /// depois de voltar: nome da raiz guardada (@.antes-…), pro `manter` desfazer
    pub voltou: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Limites {
    pub ram_pct: f64,
    pub ram_min_kb: u64,
    pub boot_pct: f64,
    pub boot_min_ms: u64,
    pub cpu_pct: f64,
    pub arq_pct: f64,
    pub proc_pct: f64,
    /// piora maior que fator × limite volta já, sem medir de novo
    pub fator_grande: f64,
    /// medir de novo no boot seguinte quando a piora é pequena
    pub remedir: bool,
    /// medições boas mínimas pra existir base (sem um "manter" antes)
    pub historico_minimo: usize,
    /// quantas medições boas entram na mediana
    pub janela: usize,
    /// boots seguidos sem terminar antes de voltar
    pub tentativas_boot: u32,
}

impl Default for Limites {
    fn default() -> Self {
        Limites {
            ram_pct: 5.0,
            ram_min_kb: 20 * 1024,
            boot_pct: 10.0,
            boot_min_ms: 500,
            cpu_pct: 10.0,
            arq_pct: 20.0,
            proc_pct: 20.0,
            fator_grande: 2.0,
            remedir: true,
            historico_minimo: 3,
            janela: 5,
            tentativas_boot: 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piora {
    pub texto: String,
    pub grande: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decisao {
    /// não havia atualização pendente: só guarda a medição
    SemPendente,
    /// a atualização não piorou nada além dos limites
    Aceita,
    /// o usuário mandou manter: a medição nova vira base
    AceitaManter,
    /// poucas medições antes do update: não dá pra julgar com segurança
    HistoricoCurto,
    /// piorou pouco: mede de novo no próximo boot antes de voltar
    Remedir(Vec<Piora>),
    /// piorou: volta pro ponto
    Voltar(Vec<Piora>),
    /// piorou, mas não há ponto de volta: só avisa e aceita como nova base
    SemPonto(Vec<Piora>),
}

fn mediana(mut v: Vec<u64>) -> u64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2
    }
}

pub fn mediana_pub(v: Vec<u64>) -> u64 {
    mediana(v)
}

/// A base: mediana, métrica por métrica, das últimas `janela` medições boas
/// depois do último "manter". Sem "manter", precisa de `historico_minimo` boas.
pub fn base(lim: &Limites, hist: &[Registro]) -> Option<(Medicao, usize)> {
    let inicio = hist.iter().rposition(|r| r.base).unwrap_or(0);
    let tem_marco = hist.iter().any(|r| r.base);
    let boas: Vec<&Medicao> = hist[inicio..].iter().filter(|r| r.tipo == Tipo::Boa).map(|r| &r.m).collect();
    let minimo = if tem_marco { 1 } else { lim.historico_minimo.max(1) };
    if boas.len() < minimo {
        return None;
    }
    let ult: Vec<&Medicao> = boas[boas.len().saturating_sub(lim.janela.max(1))..].to_vec();
    let col = |f: fn(&Medicao) -> u64| mediana(ult.iter().map(|m| f(m)).collect());
    Some((
        Medicao {
            data: ult.last().map(|m| m.data).unwrap_or(0),
            boot_ms: col(|m| m.boot_ms),
            ram_kb: col(|m| m.ram_kb),
            sessao_kb: col(|m| m.sessao_kb),
            cpu_us: col(|m| m.cpu_us),
            arq_us: col(|m| m.arq_us),
            proc_us: col(|m| m.proc_us),
            // serviços que já não subiam antes do update não contam como piora
            faltou: ult.last().map(|m| m.faltou.clone()).unwrap_or_default(),
        },
        ult.len(),
    ))
}

/// número com vírgula, como se escreve aqui
pub fn num(v: f64, casas: usize) -> String {
    format!("{v:.casas$}").replace('.', ",")
}

fn compara(nome: &str, b: u64, n: u64, pct: f64, min_abs: u64, fator: f64, fmt: &dyn Fn(f64) -> String, verbo: &str) -> Option<Piora> {
    if b == 0 || n == 0 {
        return None;
    }
    let limite = (b as f64 * pct / 100.0).max(min_abs as f64);
    let delta = n as f64 - b as f64;
    if delta <= limite {
        return None;
    }
    let pct_real = delta / b as f64 * 100.0;
    Some(Piora {
        texto: format!(
            "{nome} {verbo} {} ({} → {}, +{}%; limite +{})",
            fmt(delta),
            fmt(b as f64),
            fmt(n as f64),
            num(pct_real, 0),
            fmt(limite)
        ),
        grande: delta > fator * limite,
    })
}

/// O que piorou da base pra medição nova. `micro = false` ignora os microtestes
/// (quando o próprio nula-guarda foi atualizado, o código dos testes mudou).
pub fn pioras(lim: &Limites, b: &Medicao, n: &Medicao, micro: bool) -> Vec<Piora> {
    let mb = |v: f64| format!("{} MB", num(v / 1024.0, 0));
    let s = |v: f64| format!("{} s", num(v / 1000.0, 2));
    let ms = |v: f64| format!("{} ms", num(v / 1000.0, 0));
    let f = lim.fator_grande;
    let mut v = Vec::new();
    v.extend(compara("a RAM parada", b.ram_kb, n.ram_kb, lim.ram_pct, lim.ram_min_kb, f, &mb, "subiu"));
    v.extend(compara("o boot", b.boot_ms, n.boot_ms, lim.boot_pct, lim.boot_min_ms, f, &s, "ficou mais lento em"));
    if micro {
        v.extend(compara("o teste de CPU", b.cpu_us, n.cpu_us, lim.cpu_pct, 0, f, &ms, "ficou mais lento em"));
        v.extend(compara("o teste de arquivos", b.arq_us, n.arq_us, lim.arq_pct, 0, f, &ms, "ficou mais lento em"));
        v.extend(compara("o teste de processos", b.proc_us, n.proc_us, lim.proc_pct, 0, f, &ms, "ficou mais lento em"));
    }
    let novos: Vec<&String> = n.faltou.iter().filter(|s| !b.faltou.contains(s)).collect();
    if !novos.is_empty() {
        let l: Vec<&str> = novos.iter().map(|s| s.as_str()).collect();
        v.push(Piora { texto: format!("não ficou de pé: {}", l.join(", ")), grande: false });
    }
    v
}

/// Começo do boot: se os últimos boots depois do update não chegaram ao fim, volta.
pub fn decidir_inicio(lim: &Limites, p: &Pendente) -> Option<String> {
    if p.voltou.is_none() && lim.tentativas_boot > 0 && p.tentativas >= lim.tentativas_boot {
        Some(format!("o sistema não terminou de subir em {} boots seguidos", p.tentativas))
    } else {
        None
    }
}

/// O "melhor dos dois": na confirmação, só conta o que piorou nas duas medições.
fn melhor(a: &Medicao, b: &Medicao) -> Medicao {
    let mn = |x: u64, y: u64| if x == 0 { y } else if y == 0 { x } else { x.min(y) };
    Medicao {
        data: b.data,
        boot_ms: mn(a.boot_ms, b.boot_ms),
        ram_kb: mn(a.ram_kb, b.ram_kb),
        sessao_kb: b.sessao_kb,
        cpu_us: mn(a.cpu_us, b.cpu_us),
        arq_us: mn(a.arq_us, b.arq_us),
        proc_us: mn(a.proc_us, b.proc_us),
        faltou: a.faltou.iter().filter(|s| b.faltou.contains(s)).cloned().collect(),
    }
}

/// Decide o que fazer com a medição nova.
/// `anterior` é a medição de confirmação anterior do mesmo update (tipo Pos), se houve.
pub fn decidir(lim: &Limites, hist: &[Registro], pend: Option<&Pendente>, nova: &Medicao, anterior: Option<&Medicao>) -> Decisao {
    let Some(p) = pend else { return Decisao::SemPendente };
    if p.aceitar {
        return Decisao::AceitaManter;
    }
    let Some((b, _)) = base(lim, hist) else { return Decisao::HistoricoCurto };
    let micro = !p.pacotes.split_whitespace().any(|x| x.trim_start_matches('-').starts_with("nula-guarda-"));
    let efetiva = match anterior {
        Some(a) => melhor(a, nova),
        None => nova.clone(),
    };
    let pi = pioras(lim, &b, &efetiva, micro);
    if pi.is_empty() {
        return Decisao::Aceita;
    }
    if p.ponto.is_none() {
        return Decisao::SemPonto(pi);
    }
    let grande = pi.iter().any(|x| x.grande);
    if anterior.is_none() && !grande && lim.remedir && p.remedidas == 0 {
        Decisao::Remedir(pi)
    } else {
        Decisao::Voltar(pi)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn m(boot_ms: u64, ram_mb: u64) -> Medicao {
        Medicao { data: 1, boot_ms, ram_kb: ram_mb * 1024, sessao_kb: 0, cpu_us: 150_000, arq_us: 80_000, proc_us: 120_000, faltou: vec![] }
    }
    fn boa(x: Medicao) -> Registro {
        Registro { tipo: Tipo::Boa, m: x, ponto: None, base: false }
    }
    /// 5 boots normais: boot ~8 s, RAM ~600 MB, com ruído de verdade
    fn hist() -> Vec<Registro> {
        vec![boa(m(8000, 600)), boa(m(8150, 604)), boa(m(7950, 598)), boa(m(8100, 610)), boa(m(8050, 601))]
    }
    fn pend() -> Pendente {
        Pendente { ponto: Some(12), data: 1, pacotes: "mesa-24.1_1 linux6.6-6.6.30_1".into(), ..Default::default() }
    }

    #[test]
    fn base_e_mediana() {
        let (b, n) = base(&Limites::default(), &hist()).unwrap();
        assert_eq!(n, 5);
        assert_eq!(b.boot_ms, 8050);
        assert_eq!(b.ram_kb, 601 * 1024);
    }

    #[test]
    fn piora_grande_de_ram_volta_na_hora() {
        // +40 MB em 601 MB: limite é 5% = 30 MB; 40 < 60 (2×), então é "pequena": mede de novo
        let d = decidir(&Limites::default(), &hist(), Some(&pend()), &m(8000, 641), None);
        assert!(matches!(d, Decisao::Remedir(_)), "{d:?}");
        // +80 MB passa de 2× o limite: volta direto
        let d = decidir(&Limites::default(), &hist(), Some(&pend()), &m(8000, 681), None);
        match d {
            Decisao::Voltar(p) => {
                assert_eq!(p.len(), 1);
                assert!(p[0].texto.starts_with("a RAM parada subiu 80 MB (601 MB → 681 MB"), "{}", p[0].texto);
            }
            x => panic!("{x:?}"),
        }
    }

    #[test]
    fn piora_de_ram_confirmada_no_segundo_boot_volta() {
        let lim = Limites::default();
        let a = m(8000, 641);
        let d = decidir(&lim, &hist(), Some(&Pendente { remedidas: 1, ..pend() }), &m(8000, 645), Some(&a));
        assert!(matches!(d, Decisao::Voltar(_)), "{d:?}");
    }

    #[test]
    fn ruido_que_nao_se_repete_nao_volta() {
        // 1º boot pós-update pegou +40 MB (algo carregando atrasado), 2º boot normal
        let lim = Limites::default();
        let a = m(8000, 641);
        let d = decidir(&lim, &hist(), Some(&Pendente { remedidas: 1, ..pend() }), &m(8000, 603), Some(&a));
        assert_eq!(d, Decisao::Aceita);
    }

    #[test]
    fn piora_de_boot() {
        // base 8,05 s; limite 10% = 0,805 s; +2,5 s é mais que 2× → volta
        let d = decidir(&Limites::default(), &hist(), Some(&pend()), &m(10_550, 600), None);
        match d {
            Decisao::Voltar(p) => assert!(p[0].texto.starts_with("o boot ficou mais lento em 2,50 s"), "{}", p[0].texto),
            x => panic!("{x:?}"),
        }
        // +1 s: passou do limite mas é pequena → confirma no próximo boot
        let d = decidir(&Limites::default(), &hist(), Some(&pend()), &m(9_050, 600), None);
        assert!(matches!(d, Decisao::Remedir(_)), "{d:?}");
    }

    #[test]
    fn ruido_pequeno_aceita() {
        // +3% de RAM, +5% de boot, microtestes 8% mais lentos: tudo dentro do limite
        let mut n = m(8450, 619);
        n.cpu_us = 162_000;
        n.arq_us = 90_000;
        assert_eq!(decidir(&Limites::default(), &hist(), Some(&pend()), &n, None), Decisao::Aceita);
    }

    #[test]
    fn piso_absoluto_de_ram() {
        // num sistema bem enxuto (200 MB), 5% seria 10 MB: o piso de 20 MB segura o ruído
        let h: Vec<Registro> = (0..5).map(|_| boa(m(3000, 200))).collect();
        assert_eq!(decidir(&Limites::default(), &h, Some(&pend()), &m(3000, 215), None), Decisao::Aceita);
    }

    #[test]
    fn microteste_piorou() {
        let mut n = m(8000, 600);
        n.proc_us = 200_000; // +67% em fork+exec
        match decidir(&Limites::default(), &hist(), Some(&pend()), &n, None) {
            Decisao::Voltar(p) => assert!(p[0].texto.starts_with("o teste de processos"), "{}", p[0].texto),
            x => panic!("{x:?}"),
        }
        // mas se o próprio nula-guarda foi atualizado, microteste não vale
        let p2 = Pendente { pacotes: "nula-guarda-0.2.0_1".into(), ..pend() };
        assert_eq!(decidir(&Limites::default(), &hist(), Some(&p2), &n, None), Decisao::Aceita);
    }

    #[test]
    fn historico_curto_nao_volta() {
        let h = vec![boa(m(8000, 600)), boa(m(8000, 600))];
        assert_eq!(decidir(&Limites::default(), &h, Some(&pend()), &m(20_000, 900), None), Decisao::HistoricoCurto);
        assert!(base(&Limites::default(), &[]).is_none());
    }

    #[test]
    fn manter_vira_base() {
        // o usuário mandou manter antes de reinstalar: aceita sem julgar
        let p = Pendente { aceitar: true, ..pend() };
        assert_eq!(decidir(&Limites::default(), &hist(), Some(&p), &m(8000, 700), None), Decisao::AceitaManter);
        // e depois disso a base é a medição nova (marco), mesmo com uma só
        let mut h = hist();
        h.push(Registro { tipo: Tipo::Boa, m: m(8000, 700), ponto: Some(12), base: true });
        let (b, n) = base(&Limites::default(), &h).unwrap();
        assert_eq!((b.ram_kb, n), (700 * 1024, 1));
        assert_eq!(decidir(&Limites::default(), &h, Some(&pend()), &m(8000, 705), None), Decisao::Aceita);
    }

    #[test]
    fn medicoes_ruins_e_ocupadas_nao_entram_na_base() {
        let mut h = hist();
        h.push(Registro { tipo: Tipo::Ruim, m: m(20_000, 900), ponto: Some(3), base: false });
        h.push(Registro { tipo: Tipo::Ocupado, m: m(9000, 2000), ponto: None, base: false });
        h.push(Registro { tipo: Tipo::Pos, m: m(9000, 640), ponto: Some(4), base: false });
        let (b, _) = base(&Limites::default(), &h).unwrap();
        assert_eq!(b.ram_kb, 601 * 1024);
    }

    #[test]
    fn boot_falhando() {
        let lim = Limites::default();
        assert_eq!(decidir_inicio(&lim, &Pendente { tentativas: 1, ..pend() }), None);
        assert!(decidir_inicio(&lim, &Pendente { tentativas: 2, ..pend() }).unwrap().contains("2 boots"));
        // depois de já ter voltado, não volta de novo (nada de laço)
        assert_eq!(decidir_inicio(&lim, &Pendente { tentativas: 5, voltou: Some("@.antes-1".into()), ..pend() }), None);
    }

    #[test]
    fn servico_que_parou_de_subir() {
        let mut n = m(8000, 600);
        n.faltou = vec!["sddm".into()];
        assert!(matches!(decidir(&Limites::default(), &hist(), Some(&pend()), &n, None), Decisao::Remedir(_)));
        // se já não subia antes do update, não é culpa dele
        let mut h = hist();
        h[4].m.faltou = vec!["sddm".into()];
        assert_eq!(decidir(&Limites::default(), &h, Some(&pend()), &n, None), Decisao::Aceita);
    }

    #[test]
    fn sem_ponto_so_avisa() {
        let p = Pendente { ponto: None, sem_ponto: "raiz não é btrfs".into(), ..pend() };
        assert!(matches!(decidir(&Limites::default(), &hist(), Some(&p), &m(8000, 700), None), Decisao::SemPonto(_)));
    }

    #[test]
    fn sem_pendente_so_registra() {
        assert_eq!(decidir(&Limites::default(), &hist(), None, &m(30_000, 999), None), Decisao::SemPendente);
    }

    #[test]
    fn sem_remedir_volta_direto() {
        let lim = Limites { remedir: false, ..Limites::default() };
        assert!(matches!(decidir(&lim, &hist(), Some(&pend()), &m(8000, 641), None), Decisao::Voltar(_)));
    }
}
