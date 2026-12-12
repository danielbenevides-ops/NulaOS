// Definição de serviços, leitura dos arquivos de texto e o grafo pré-compilado.
//
// Formato de /etc/nulit/servicos/<nome> (uma chave por linha, '#' comenta):
//   exec       = /usr/bin/prog -a "arg com espaço"
//   tipo       = longo | unico          (padrão: longo)
//   depende    = outro1 outro2          (só sobe depois deles estarem prontos)
//   prioridade = 0..100                 (maior sobe primeiro entre os prontos; getty = 100)
//   pronto     = imediato | fd:N | sai | notify
//                (fd:N = escreve uma linha no fd N quando está pronto; notify = READY=1 do sd_notify)
//   socket     = unix:/run/x.sock | tcp:PORTA   (ativação sob demanda: só sobe na 1ª conexão)
//   usuario    = nome | uid:gid
//   dir        = /caminho
//   log        = console | nulo | /caminho/arquivo
//   reiniciar  = sim | nao              (padrão: sim pra longo)
//   ambiente   = CHAVE=valor            (pode repetir)
//
// /etc/nulit/nulit.conf: raiz = rw|ro, tmp = tmpfs|nao, cgroup2 = sim|nao, espera_desligar_ms = N
//
// O grafo (/etc/nulit/grafo) guarda tudo isso já resolvido: caminho absoluto do binário
// (sem busca no PATH no boot), usuário já virado uid:gid (sem ler /etc/passwd no boot),
// dependências como índices e uma ordem de partida pronta. O PID 1 lê um arquivo só.

use std::fs;
use std::io;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tipo {
    Longo,
    Unico,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pronto {
    Imediato,
    Fd(i32),
    Sai,
    Notify, // protocolo sd_notify (READY=1 em $NOTIFY_SOCKET), pra daemons que já falam isso
}

#[derive(Clone, PartialEq, Debug)]
pub enum Log {
    Console,
    Nulo,
    Arquivo(String),
}

#[derive(Clone, Debug)]
pub struct Servico {
    pub nome: String,
    pub exec: Vec<String>,
    pub tipo: Tipo,
    pub depende: Vec<String>,
    pub deps: Vec<u32>, // índices, resolvidos na compilação
    pub prioridade: i32,
    pub pronto: Pronto,
    pub socket: Option<String>,
    pub uid: Option<(u32, u32)>,
    pub dir: Option<String>,
    pub log: Log,
    pub reiniciar: bool,
    pub ambiente: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub raiz_rw: bool,
    pub tmp_tmpfs: bool,
    pub cgroup2: bool,
    pub espera_desligar_ms: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { raiz_rw: true, tmp_tmpfs: true, cgroup2: true, espera_desligar_ms: 3000 }
    }
}

#[derive(Debug)]
pub struct Grafo {
    pub config: Config,
    pub servicos: Vec<Servico>,
    pub ordem: Vec<u32>, // ordem topológica, prioridade maior primeiro entre iguais
}

fn erro(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Divide uma linha de comando em argumentos: espaços separam, "..." e '...' agrupam, \ escapa.
pub fn dividir_args(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut tem = false;
    let mut aspas: Option<char> = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match aspas {
            Some(q) if c == q => aspas = None,
            Some('"') if c == '\\' => {
                if let Some(n) = it.next() {
                    cur.push(n)
                }
            }
            Some(_) => cur.push(c),
            None => match c {
                '"' | '\'' => {
                    aspas = Some(c);
                    tem = true
                }
                '\\' => {
                    if let Some(n) = it.next() {
                        cur.push(n);
                        tem = true
                    }
                }
                c if c.is_whitespace() => {
                    if tem {
                        out.push(std::mem::take(&mut cur));
                        tem = false
                    }
                }
                c => {
                    cur.push(c);
                    tem = true
                }
            },
        }
    }
    if aspas.is_some() {
        return Err("aspas sem fechar".into());
    }
    if tem {
        out.push(cur)
    }
    Ok(out)
}

fn chave_valor(linha: &str) -> Option<(&str, &str)> {
    let l = linha.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let (k, v) = l.split_once('=')?;
    Some((k.trim(), v.trim()))
}

fn resolver_usuario(v: &str) -> Result<(u32, u32), String> {
    if let Some((u, g)) = v.split_once(':') {
        if let (Ok(u), Ok(g)) = (u.parse(), g.parse()) {
            return Ok((u, g));
        }
    }
    let passwd = fs::read_to_string("/etc/passwd").map_err(|e| format!("/etc/passwd: {e}"))?;
    for l in passwd.lines() {
        let c: Vec<&str> = l.split(':').collect();
        if c.len() >= 4 && c[0] == v {
            let u = c[2].parse().map_err(|_| "uid inválido".to_string())?;
            let g = c[3].parse().map_err(|_| "gid inválido".to_string())?;
            return Ok((u, g));
        }
    }
    Err(format!("usuário {v} não existe"))
}

fn achar_no_path(prog: &str) -> String {
    if prog.contains('/') {
        return prog.to_string();
    }
    for d in ["/usr/local/sbin", "/usr/local/bin", "/usr/sbin", "/usr/bin", "/sbin", "/bin"] {
        let p = format!("{d}/{prog}");
        if fs::metadata(&p).map(|m| m.is_file()).unwrap_or(false) {
            return p;
        }
    }
    prog.to_string()
}

pub fn ler_servico(nome: &str, texto: &str) -> Result<Servico, String> {
    let mut s = Servico {
        nome: nome.to_string(),
        exec: Vec::new(),
        tipo: Tipo::Longo,
        depende: Vec::new(),
        deps: Vec::new(),
        prioridade: 0,
        pronto: Pronto::Imediato,
        socket: None,
        uid: None,
        dir: None,
        log: Log::Console,
        reiniciar: true,
        ambiente: Vec::new(),
    };
    let mut reiniciar_dito = false;
    let mut pronto_dito = false;
    for (n, linha) in texto.lines().enumerate() {
        let Some((k, v)) = chave_valor(linha) else { continue };
        let ctx = |m: String| format!("{nome}:{}: {m}", n + 1);
        match k {
            "exec" => s.exec = dividir_args(v).map_err(ctx)?,
            "tipo" => {
                s.tipo = match v {
                    "longo" => Tipo::Longo,
                    "unico" | "único" => Tipo::Unico,
                    _ => return Err(ctx(format!("tipo desconhecido: {v}"))),
                }
            }
            "depende" => s.depende.extend(v.split_whitespace().map(String::from)),
            "prioridade" => s.prioridade = v.parse().map_err(|_| ctx("prioridade inválida".into()))?,
            "pronto" => {
                pronto_dito = true;
                s.pronto = match v {
                    "imediato" => Pronto::Imediato,
                    "sai" => Pronto::Sai,
                    "notify" => Pronto::Notify,
                    _ => match v.strip_prefix("fd:").and_then(|x| x.parse().ok()) {
                        Some(fd) if fd >= 3 => Pronto::Fd(fd),
                        _ => return Err(ctx(format!("pronto inválido: {v}"))),
                    },
                }
            }
            "socket" => s.socket = Some(v.to_string()),
            "usuario" | "usuário" => s.uid = Some(resolver_usuario(v).map_err(ctx)?),
            "dir" => s.dir = Some(v.to_string()),
            "log" => {
                s.log = match v {
                    "console" => Log::Console,
                    "nulo" => Log::Nulo,
                    p => Log::Arquivo(p.to_string()),
                }
            }
            "reiniciar" => {
                reiniciar_dito = true;
                s.reiniciar = matches!(v, "sim" | "s" | "1" | "yes")
            }
            "ambiente" => s.ambiente.push(v.to_string()),
            _ => return Err(ctx(format!("chave desconhecida: {k}"))),
        }
    }
    if s.exec.is_empty() {
        return Err(format!("{nome}: falta exec"));
    }
    s.exec[0] = achar_no_path(&s.exec[0]);
    if s.tipo == Tipo::Unico {
        if !reiniciar_dito {
            s.reiniciar = false
        }
        if !pronto_dito {
            s.pronto = Pronto::Sai
        }
    }
    Ok(s)
}

pub fn ler_config(texto: &str) -> Result<Config, String> {
    let mut c = Config::default();
    for linha in texto.lines() {
        let Some((k, v)) = chave_valor(linha) else { continue };
        let sim = matches!(v, "sim" | "s" | "1" | "yes" | "rw" | "tmpfs");
        match k {
            "raiz" => c.raiz_rw = v == "rw",
            "tmp" => c.tmp_tmpfs = sim,
            "cgroup2" => c.cgroup2 = sim,
            "espera_desligar_ms" => c.espera_desligar_ms = v.parse().map_err(|_| "espera_desligar_ms inválido")?,
            _ => return Err(format!("nulit.conf: chave desconhecida: {k}")),
        }
    }
    Ok(c)
}

/// Lê o diretório de serviços e monta o grafo (resolve dependências, acha ciclos, ordena).
pub fn compilar(dir: &str, conf: &str) -> Result<Grafo, String> {
    let config = match fs::read_to_string(conf) {
        Ok(t) => ler_config(&t)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(format!("{conf}: {e}")),
    };
    let mut nomes: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("{dir}: {e}"))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !n.ends_with('~'))
        .collect();
    nomes.sort();
    let mut servicos = Vec::with_capacity(nomes.len());
    for n in &nomes {
        let t = fs::read_to_string(format!("{dir}/{n}")).map_err(|e| format!("{n}: {e}"))?;
        servicos.push(ler_servico(n, &t)?);
    }
    montar(config, servicos)
}

pub fn montar(config: Config, mut servicos: Vec<Servico>) -> Result<Grafo, String> {
    let idx = |n: &str, sv: &[Servico]| sv.iter().position(|s| s.nome == n);
    for i in 0..servicos.len() {
        let mut deps = Vec::new();
        for d in &servicos[i].depende {
            match idx(d, &servicos) {
                Some(j) => deps.push(j as u32),
                None => return Err(format!("{}: depende de {d}, que não existe", servicos[i].nome)),
            }
        }
        servicos[i].deps = deps;
    }
    // Kahn com fila de prioridade (maior prioridade primeiro, depois nome).
    let n = servicos.len();
    let mut falta: Vec<usize> = servicos.iter().map(|s| s.deps.len()).collect();
    let mut ordem = Vec::with_capacity(n);
    let mut prontos: Vec<usize> = (0..n).filter(|&i| falta[i] == 0).collect();
    while !prontos.is_empty() {
        prontos.sort_by(|&a, &b| servicos[a].prioridade.cmp(&servicos[b].prioridade).then(b.cmp(&a)));
        let i = prontos.pop().unwrap();
        // pop tira o último; ordenamos ao contrário pra tirar o de maior prioridade
        ordem.push(i as u32);
        for j in 0..n {
            if servicos[j].deps.contains(&(i as u32)) {
                falta[j] -= 1;
                if falta[j] == 0 {
                    prontos.push(j)
                }
            }
        }
    }
    if ordem.len() != n {
        let presos: Vec<&str> = (0..n).filter(|&i| falta[i] > 0).map(|i| servicos[i].nome.as_str()).collect();
        return Err(format!("ciclo de dependências entre: {}", presos.join(", ")));
    }
    Ok(Grafo { config, servicos, ordem })
}

// ---------- formato binário do grafo ----------
const MAGICO: &[u8; 8] = b"NULITGF1";

struct Escritor(Vec<u8>);
impl Escritor {
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes())
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes())
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes())
    }
    fn strs(&mut self, v: &[String]) {
        self.u32(v.len() as u32);
        for s in v {
            self.str(s)
        }
    }
    fn opt(&mut self, s: &Option<String>) {
        match s {
            Some(s) => {
                self.0.push(1);
                self.str(s)
            }
            None => self.0.push(0),
        }
    }
}

struct Leitor<'a>(&'a [u8], usize);
impl<'a> Leitor<'a> {
    fn bytes(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.1 + n > self.0.len() {
            return Err(erro("grafo cortado".into()));
        }
        let b = &self.0[self.1..self.1 + n];
        self.1 += n;
        Ok(b)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn str(&mut self) -> io::Result<String> {
        let n = self.u32()? as usize;
        String::from_utf8(self.bytes(n)?.to_vec()).map_err(|_| erro("utf8".into()))
    }
    fn strs(&mut self) -> io::Result<Vec<String>> {
        let n = self.u32()? as usize;
        (0..n).map(|_| self.str()).collect()
    }
    fn opt(&mut self) -> io::Result<Option<String>> {
        Ok(if self.u8()? == 1 { Some(self.str()?) } else { None })
    }
}

pub fn serializar(g: &Grafo, mtime_dir: i64) -> Vec<u8> {
    let mut w = Escritor(Vec::with_capacity(4096));
    w.0.extend_from_slice(MAGICO);
    w.0.extend_from_slice(&mtime_dir.to_le_bytes());
    let c = &g.config;
    w.0.push(c.raiz_rw as u8);
    w.0.push(c.tmp_tmpfs as u8);
    w.0.push(c.cgroup2 as u8);
    w.u32(c.espera_desligar_ms);
    w.u32(g.servicos.len() as u32);
    for s in &g.servicos {
        w.str(&s.nome);
        w.strs(&s.exec);
        w.0.push(match s.tipo {
            Tipo::Longo => 0,
            Tipo::Unico => 1,
        });
        w.u32(s.deps.len() as u32);
        for &d in &s.deps {
            w.u32(d)
        }
        w.i32(s.prioridade);
        match s.pronto {
            Pronto::Imediato => w.i32(0),
            Pronto::Sai => w.i32(-1),
            Pronto::Notify => w.i32(-2),
            Pronto::Fd(f) => w.i32(f),
        }
        w.opt(&s.socket);
        match s.uid {
            Some((u, gg)) => {
                w.0.push(1);
                w.u32(u);
                w.u32(gg)
            }
            None => w.0.push(0),
        }
        w.opt(&s.dir);
        match &s.log {
            Log::Console => w.0.push(0),
            Log::Nulo => w.0.push(1),
            Log::Arquivo(p) => {
                w.0.push(2);
                w.str(p)
            }
        }
        w.0.push(s.reiniciar as u8);
        w.strs(&s.ambiente);
    }
    for &o in &g.ordem {
        w.u32(o)
    }
    w.0
}

pub fn desserializar(b: &[u8]) -> io::Result<(Grafo, i64)> {
    let mut r = Leitor(b, 0);
    if r.bytes(8)? != MAGICO {
        return Err(erro("não é um grafo do Nulit".into()));
    }
    let mtime = i64::from_le_bytes(r.bytes(8)?.try_into().unwrap());
    let config = Config {
        raiz_rw: r.u8()? != 0,
        tmp_tmpfs: r.u8()? != 0,
        cgroup2: r.u8()? != 0,
        espera_desligar_ms: r.u32()?,
    };
    let n = r.u32()? as usize;
    let mut servicos = Vec::with_capacity(n);
    for _ in 0..n {
        let nome = r.str()?;
        let exec = r.strs()?;
        let tipo = if r.u8()? == 1 { Tipo::Unico } else { Tipo::Longo };
        let nd = r.u32()? as usize;
        let mut deps = Vec::with_capacity(nd);
        for _ in 0..nd {
            let d = r.u32()?;
            if d as usize >= n {
                return Err(erro("dependência fora do grafo".into()));
            }
            deps.push(d)
        }
        let prioridade = r.i32()?;
        let pronto = match r.i32()? {
            0 => Pronto::Imediato,
            -1 => Pronto::Sai,
            -2 => Pronto::Notify,
            f => Pronto::Fd(f),
        };
        let socket = r.opt()?;
        let uid = if r.u8()? == 1 { Some((r.u32()?, r.u32()?)) } else { None };
        let dir = r.opt()?;
        let log = match r.u8()? {
            0 => Log::Console,
            1 => Log::Nulo,
            _ => Log::Arquivo(r.str()?),
        };
        let reiniciar = r.u8()? != 0;
        let ambiente = r.strs()?;
        servicos.push(Servico {
            nome,
            exec,
            tipo,
            depende: Vec::new(),
            deps,
            prioridade,
            pronto,
            socket,
            uid,
            dir,
            log,
            reiniciar,
            ambiente,
        });
    }
    let mut ordem = Vec::with_capacity(n);
    for _ in 0..n {
        ordem.push(r.u32()?)
    }
    Ok((Grafo { config, servicos, ordem }, mtime))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn args() {
        assert_eq!(dividir_args(r#"a "b c" 'd e' f\ g"#).unwrap(), vec!["a", "b c", "d e", "f g"]);
        assert_eq!(dividir_args(r#"x "" y"#).unwrap(), vec!["x", "", "y"]);
        assert!(dividir_args("a \"b").is_err());
    }

    fn sv(nome: &str, t: &str) -> Servico {
        ler_servico(nome, t).unwrap()
    }

    #[test]
    fn ordem_e_ciclo() {
        let a = sv("a", "exec=/bin/true\ndepende=b\n");
        let b = sv("b", "exec=/bin/true\ntipo=unico\n");
        let g = sv("getty", "exec=/bin/true\nprioridade=100\n");
        let gr = montar(Config::default(), vec![a.clone(), b.clone(), g]).unwrap();
        let nomes: Vec<&str> = gr.ordem.iter().map(|&i| gr.servicos[i as usize].nome.as_str()).collect();
        assert_eq!(nomes, vec!["getty", "b", "a"]);
        assert_eq!(gr.servicos[1].pronto, Pronto::Sai);
        let a2 = sv("a", "exec=/bin/true\ndepende=b\n");
        let b2 = sv("b", "exec=/bin/true\ndepende=a\n");
        assert!(montar(Config::default(), vec![a2, b2]).unwrap_err().contains("ciclo"));
    }

    #[test]
    fn ida_e_volta() {
        let a = sv("a", "exec=/bin/x \"1 2\"\ndepende=b\npronto=fd:3\nlog=/var/log/a\nambiente=K=V\nusuario=1:2\nsocket=unix:/run/a\n");
        let b = sv("b", "exec=/bin/true\ntipo=unico\n");
        let gr = montar(Config::default(), vec![a, b]).unwrap();
        let bin = serializar(&gr, 42);
        let (g2, m) = desserializar(&bin).unwrap();
        assert_eq!(m, 42);
        assert_eq!(g2.servicos[0].exec, vec!["/bin/x", "1 2"]);
        assert_eq!(g2.servicos[0].pronto, Pronto::Fd(3));
        assert_eq!(g2.servicos[0].uid, Some((1, 2)));
        assert_eq!(g2.servicos[0].log, Log::Arquivo("/var/log/a".into()));
        assert_eq!(g2.servicos[0].deps, vec![1]);
        assert_eq!(g2.ordem, gr.ordem);
        assert!(desserializar(&bin[..bin.len() - 3]).is_err());
    }
}
