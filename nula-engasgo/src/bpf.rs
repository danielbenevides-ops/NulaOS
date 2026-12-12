//! Carregador eBPF próprio, só com libc (sem aya, sem libbpf).
//!
//! Entende o mínimo que o `bpf/engasgo.bpf.c` usa: mapas no formato antigo
//! (seção `maps`), relocações de mapa (ld_imm64) e programas `tracepoint/<grupo>/<nome>`.
//! O .o vem embutido no binário (`include_bytes!`); pra regenerar veja `bpf/gerar.sh`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub const OBJETO: &[u8] = include_bytes!("../bpf/engasgo.bpf.o");

pub const ESPERA_CPU: u32 = 0xffff_fff0;
/// chave = BLOQUEIO | tid (sono D de cada thread do jogo)
pub const BLOQUEIO: u32 = 0x8000_0000;
pub const BALDE_SHIFT: u32 = 25;

/// ns de monotonic -> número do balde (igual ao lado BPF)
pub fn balde(ns: u64) -> u32 {
    (ns >> BALDE_SHIFT) as u32
}
pub fn balde_ns(b: u32) -> u64 {
    (b as u64) << BALDE_SHIFT
}

const TRACEFS: &[&str] = &["/sys/kernel/tracing", "/sys/kernel/debug/tracing"];

// comandos do syscall bpf()
const BPF_MAP_CREATE: i32 = 0;
const BPF_MAP_LOOKUP_ELEM: i32 = 1;
const BPF_MAP_UPDATE_ELEM: i32 = 2;
const BPF_MAP_DELETE_ELEM: i32 = 3;
const BPF_MAP_GET_NEXT_KEY: i32 = 4;
const BPF_PROG_LOAD: i32 = 5;
const BPF_MAP_LOOKUP_BATCH: i32 = 24;
const PROG_TRACEPOINT: u32 = 5;

fn sys_bpf(cmd: i32, attr: &mut [u8]) -> io::Result<i64> {
    let r = unsafe { libc::syscall(libc::SYS_bpf, cmd, attr.as_mut_ptr(), attr.len()) };
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

fn p32(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_ne_bytes());
}
fn p64(b: &mut [u8], off: usize, v: u64) {
    b[off..off + 8].copy_from_slice(&v.to_ne_bytes());
}

pub struct Mapa {
    pub fd: OwnedFd,
    pub chave: usize,
    pub valor: usize,
    pub max: u32,
}

impl Mapa {
    fn criar(nome: &str, tipo: u32, chave: u32, valor: u32, max: u32, flags: u32) -> io::Result<Mapa> {
        let mut a = [0u8; 72];
        p32(&mut a, 0, tipo);
        p32(&mut a, 4, chave);
        p32(&mut a, 8, valor);
        p32(&mut a, 12, max);
        p32(&mut a, 16, flags);
        let n = nome.as_bytes();
        let n = &n[..n.len().min(15)];
        a[28..28 + n.len()].copy_from_slice(n); // map_name
        let fd = sys_bpf(BPF_MAP_CREATE, &mut a)?;
        Ok(Mapa { fd: unsafe { OwnedFd::from_raw_fd(fd as i32) }, chave: chave as usize, valor: valor as usize, max })
    }

    fn elem(&self, cmd: i32, k: &[u8], v: u64, flags: u64) -> io::Result<i64> {
        let mut a = [0u8; 32];
        p32(&mut a, 0, self.fd.as_raw_fd() as u32);
        p64(&mut a, 8, k.as_ptr() as u64);
        p64(&mut a, 16, v);
        p64(&mut a, 24, flags);
        sys_bpf(cmd, &mut a)
    }

    pub fn por(&self, k: &[u8], v: &[u8]) -> io::Result<()> {
        assert!(k.len() == self.chave && v.len() == self.valor);
        self.elem(BPF_MAP_UPDATE_ELEM, k, v.as_ptr() as u64, 0).map(|_| ())
    }

    pub fn ler(&self, k: &[u8], v: &mut [u8]) -> bool {
        assert!(k.len() == self.chave && v.len() == self.valor);
        self.elem(BPF_MAP_LOOKUP_ELEM, k, v.as_mut_ptr() as u64, 0).is_ok()
    }

    pub fn tirar(&self, k: &[u8]) -> bool {
        self.elem(BPF_MAP_DELETE_ELEM, k, 0, 0).is_ok()
    }

    /// todas as chaves (pra limpar mapas pequenos)
    pub fn chaves(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut atual: Option<Vec<u8>> = None;
        let mut prox = vec![0u8; self.chave];
        loop {
            let mut a = [0u8; 32];
            p32(&mut a, 0, self.fd.as_raw_fd() as u32);
            p64(&mut a, 8, atual.as_ref().map(|k| k.as_ptr() as u64).unwrap_or(0));
            p64(&mut a, 16, prox.as_mut_ptr() as u64);
            if sys_bpf(BPF_MAP_GET_NEXT_KEY, &mut a).is_err() || out.len() > self.max as usize {
                break;
            }
            out.push(prox.clone());
            atual = Some(prox.clone());
        }
        out
    }

    pub fn limpar(&self) {
        for k in self.chaves() {
            self.tirar(&k);
        }
    }

    /// Lê o mapa inteiro de uma vez (BPF_MAP_LOOKUP_BATCH, kernel 5.6+).
    /// Cai pra get_next_key + lookup se o kernel não tiver lote.
    /// `buf_k`/`buf_v` são reaproveitados entre chamadas (nada de alocar no engasgo).
    pub fn ler_tudo(&self, buf_k: &mut Vec<u8>, buf_v: &mut Vec<u8>) -> usize {
        let max = self.max as usize;
        buf_k.resize(max * self.chave, 0);
        buf_v.resize(max * self.valor, 0);
        let mut total = 0usize;
        let mut lote_in = [0u8; 8];
        let mut lote_out = [0u8; 8];
        let mut primeiro = true;
        loop {
            let resta = max - total;
            if resta == 0 {
                break;
            }
            let mut a = [0u8; 56];
            p64(&mut a, 0, if primeiro { 0 } else { lote_in.as_mut_ptr() as u64 });
            p64(&mut a, 8, lote_out.as_mut_ptr() as u64);
            p64(&mut a, 16, buf_k[total * self.chave..].as_mut_ptr() as u64);
            p64(&mut a, 24, buf_v[total * self.valor..].as_mut_ptr() as u64);
            p32(&mut a, 32, resta as u32);
            p32(&mut a, 36, self.fd.as_raw_fd() as u32);
            let r = sys_bpf(BPF_MAP_LOOKUP_BATCH, &mut a);
            let n = u32::from_ne_bytes(a[32..36].try_into().unwrap()) as usize;
            total += n;
            match r {
                Ok(_) => {}
                Err(e) if e.raw_os_error() == Some(libc::ENOENT) => break, // acabou
                Err(e) if primeiro && matches!(e.raw_os_error(), Some(libc::EINVAL) | Some(524) | Some(libc::EOPNOTSUPP)) => {
                    return self.ler_tudo_lento(buf_k, buf_v);
                }
                Err(_) => break,
            }
            primeiro = false;
            lote_in = lote_out;
        }
        total
    }

    fn ler_tudo_lento(&self, buf_k: &mut [u8], buf_v: &mut [u8]) -> usize {
        let ks = self.chaves();
        let mut n = 0;
        for k in ks {
            if n >= self.max as usize {
                break;
            }
            let (kc, vc) = (self.chave, self.valor);
            let mut v = vec![0u8; vc];
            if self.ler(&k, &mut v) {
                buf_k[n * kc..(n + 1) * kc].copy_from_slice(&k);
                buf_v[n * vc..(n + 1) * vc].copy_from_slice(&v);
                n += 1;
            }
        }
        n
    }
}

// ---------------- ELF ----------------

struct Secao {
    nome: String,
    tipo: u32,
    off: usize,
    tam: usize,
    link: u32,
    info: u32,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn cstr(b: &[u8], o: usize) -> String {
    let fim = b[o..].iter().position(|&c| c == 0).map(|p| o + p).unwrap_or(b.len());
    String::from_utf8_lossy(&b[o..fim]).into_owned()
}

fn erro(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

struct Elf {
    secoes: Vec<Secao>,
}

fn ler_elf(b: &[u8]) -> io::Result<Elf> {
    if b.len() < 64 || &b[0..4] != b"\x7fELF" || b[4] != 2 || b[5] != 1 {
        return Err(erro("objeto BPF não é ELF64 little-endian"));
    }
    let shoff = u64le(b, 0x28) as usize;
    let shentsize = u16le(b, 0x3a) as usize;
    let shnum = u16le(b, 0x3c) as usize;
    let shstrndx = u16le(b, 0x3e) as usize;
    if shoff + shnum * shentsize > b.len() {
        return Err(erro("ELF cortado"));
    }
    let sh = |i: usize| shoff + i * shentsize;
    let stroff = u64le(b, sh(shstrndx) + 0x18) as usize;
    let mut secoes = Vec::new();
    for i in 0..shnum {
        let o = sh(i);
        secoes.push(Secao {
            nome: cstr(b, stroff + u32le(b, o) as usize),
            tipo: u32le(b, o + 4),
            off: u64le(b, o + 0x18) as usize,
            tam: u64le(b, o + 0x20) as usize,
            link: u32le(b, o + 0x28),
            info: u32le(b, o + 0x2c),
        });
    }
    Ok(Elf { secoes })
}

struct Simbolo {
    nome: String,
    secao: u16,
    valor: u64,
}

fn simbolos(b: &[u8], elf: &Elf) -> Vec<Simbolo> {
    let Some(st) = elf.secoes.iter().find(|s| s.tipo == 2) else { return vec![] };
    let strs = &elf.secoes[st.link as usize];
    (0..st.tam / 24)
        .map(|i| {
            let o = st.off + i * 24;
            Simbolo { nome: cstr(b, strs.off + u32le(b, o) as usize), secao: u16le(b, o + 6), valor: u64le(b, o + 8) }
        })
        .collect()
}

// ---------------- tracefs ----------------

fn tracefs() -> Option<&'static str> {
    let achar = || TRACEFS.iter().copied().find(|d| fs::metadata(format!("{d}/events/sched")).is_ok());
    if let Some(d) = achar() {
        return Some(d);
    }
    // nem todo boot monta o tracefs (runit do Void não monta): somos root, então montamos
    static TENTOU: std::sync::Once = std::sync::Once::new();
    TENTOU.call_once(|| {
        let alvo = TRACEFS[0];
        if fs::metadata(alvo).is_ok() {
            let r = unsafe { libc::mount(c"nodev".as_ptr(), c"/sys/kernel/tracing".as_ptr(), c"tracefs".as_ptr(), 0, std::ptr::null()) };
            if r == 0 {
                eprintln!("nula-engasgo: montei o tracefs em {alvo}");
            }
        }
    });
    achar()
}

/// campo -> (offset, tamanho) lido do arquivo format do tracepoint
pub fn formato(grupo: &str, nome: &str) -> io::Result<HashMap<String, (u32, u32)>> {
    let base = tracefs().ok_or_else(|| erro("tracefs não montado"))?;
    let t = fs::read_to_string(format!("{base}/events/{grupo}/{nome}/format"))?;
    Ok(parse_formato(&t))
}

pub fn parse_formato(t: &str) -> HashMap<String, (u32, u32)> {
    let mut m = HashMap::new();
    for l in t.lines() {
        let l = l.trim();
        let Some(r) = l.strip_prefix("field:") else { continue };
        let partes: Vec<&str> = r.split(';').map(|s| s.trim()).collect();
        if partes.len() < 3 {
            continue;
        }
        // "char prev_comm[16]" -> prev_comm
        let decl = partes[0];
        let ultimo = decl.split_whitespace().last().unwrap_or("");
        let nome = ultimo.split('[').next().unwrap_or("").to_string();
        let off = partes[1].strip_prefix("offset:").and_then(|v| v.parse().ok());
        let tam = partes[2].strip_prefix("size:").and_then(|v| v.parse().ok());
        if let (Some(o), Some(s)) = (off, tam) {
            m.insert(nome, (o, s));
        }
    }
    m
}

fn tp_id(grupo: &str, nome: &str) -> io::Result<u64> {
    let base = tracefs().ok_or_else(|| erro("tracefs não montado"))?;
    let t = fs::read_to_string(format!("{base}/events/{grupo}/{nome}/id"))?;
    t.trim().parse().map_err(|_| erro("id de tracepoint inválido"))
}

fn campo(m: &HashMap<String, (u32, u32)>, n: &str, tam: &[u32]) -> io::Result<u32> {
    match m.get(n) {
        Some(&(o, s)) if tam.contains(&s) && o < 256 => Ok(o),
        Some(_) => Err(erro(&format!("campo {n} com tamanho inesperado"))),
        None => Err(erro(&format!("campo {n} não existe neste kernel"))),
    }
}

// ---------------- programa ----------------

struct Prog {
    grupo: String,
    nome: String,
    fd: OwnedFd,
    obrigatorio: bool,
}

pub struct Engasgo {
    pub mapas: HashMap<String, Mapa>,
    progs: Vec<Prog>,
    ligados: Vec<OwnedFd>,
    pub disco_ok: bool,
}

impl Engasgo {
    /// carrega mapas e programas (passa pelo verificador), sem ligar nada ainda
    pub fn carregar() -> io::Result<Engasgo> {
        let b = OBJETO;
        let elf = ler_elf(b)?;
        let syms = simbolos(b, &elf);
        let maps_idx = elf.secoes.iter().position(|s| s.nome == "maps").ok_or_else(|| erro("sem seção maps"))?;
        let licenca = elf.secoes.iter().find(|s| s.nome == "license").map(|s| b[s.off..s.off + s.tam].to_vec()).unwrap_or_else(|| b"GPL\0".to_vec());

        // mapas
        let mut mapas = HashMap::new();
        let mut por_off: HashMap<u64, String> = HashMap::new();
        let ms = &elf.secoes[maps_idx];
        for s in syms.iter().filter(|s| s.secao as usize == maps_idx) {
            let o = ms.off + s.valor as usize;
            let (tipo, k, v, max, fl) = (u32le(b, o), u32le(b, o + 4), u32le(b, o + 8), u32le(b, o + 12), u32le(b, o + 16));
            let m = Mapa::criar(&s.nome, tipo, k, v, max, fl).map_err(|e| io::Error::new(e.kind(), format!("criar mapa {}: {e}", s.nome)))?;
            por_off.insert(s.valor, s.nome.clone());
            mapas.insert(s.nome.clone(), m);
        }

        // offsets dos campos (formato do tracefs deste kernel)
        let sw = formato("sched", "sched_switch")?;
        let wk = formato("sched", "sched_wakeup")?;
        let mg = formato("sched", "sched_migrate_task")?;
        let mut c = [0u8; 40];
        p32(&mut c, 0, campo(&sw, "prev_pid", &[4])?);
        p32(&mut c, 4, campo(&sw, "prev_state", &[4, 8])?);
        p32(&mut c, 8, sw.get("prev_state").map(|x| x.1).unwrap_or(8));
        p32(&mut c, 12, campo(&sw, "next_pid", &[4])?);
        p32(&mut c, 16, campo(&wk, "pid", &[4])?);
        p32(&mut c, 20, campo(&wk, "target_cpu", &[4])?);
        p32(&mut c, 24, campo(&mg, "pid", &[4])?);
        p32(&mut c, 28, campo(&mg, "orig_cpu", &[4])?);
        p32(&mut c, 32, campo(&mg, "dest_cpu", &[4])?);
        let disco_ok = match formato("block", "block_bio_queue").ok().and_then(|f| campo(&f, "nr_sector", &[4]).ok()) {
            Some(o) => {
                p32(&mut c, 36, o);
                true
            }
            None => false,
        };
        mapas["campos"].por(&0u32.to_ne_bytes(), &c)?;

        // programas
        let mut progs = Vec::new();
        for (i, s) in elf.secoes.iter().enumerate() {
            let Some(tp) = s.nome.strip_prefix("tracepoint/") else { continue };
            let Some((grupo, nome)) = tp.split_once('/') else { continue };
            if grupo == "block" && !disco_ok {
                continue;
            }
            if grupo != "sched" && tp_id(grupo, nome).is_err() {
                continue; // tracepoint que não existe neste kernel (ex.: writeback_dirty_page no 6.x)
            }
            let mut ins = b[s.off..s.off + s.tam].to_vec();
            // relocações de mapa
            for r in elf.secoes.iter().filter(|r| r.tipo == 9 && r.info as usize == i) {
                for j in 0..r.tam / 16 {
                    let o = r.off + j * 16;
                    let off = u64le(b, o) as usize;
                    let sym = (u64le(b, o + 8) >> 32) as usize;
                    let sy = syms.get(sym).ok_or_else(|| erro("relocação com símbolo ruim"))?;
                    if sy.secao as usize != maps_idx {
                        return Err(erro(&format!("relocação pra fora de maps ({}) não suportada", sy.nome)));
                    }
                    let nm = por_off.get(&sy.valor).ok_or_else(|| erro("mapa desconhecido"))?;
                    if off + 8 > ins.len() || ins[off] != 0x18 {
                        return Err(erro("relocação não é ld_imm64"));
                    }
                    ins[off + 1] = (ins[off + 1] & 0x0f) | (1 << 4); // BPF_PSEUDO_MAP_FD
                    ins[off + 4..off + 8].copy_from_slice(&(mapas[nm].fd.as_raw_fd() as u32).to_le_bytes());
                }
            }
            let fd = carregar_prog(&ins, &licenca, nome)?;
            progs.push(Prog { grupo: grupo.into(), nome: nome.into(), fd, obrigatorio: grupo == "sched" });
        }
        Ok(Engasgo { mapas, progs, ligados: Vec::new(), disco_ok })
    }

    pub fn ligado(&self) -> bool {
        !self.ligados.is_empty()
    }

    /// liga os programas nos tracepoints (um perf_event por tracepoint: o
    /// programa roda em todas as CPUs, igual o libbpf faz)
    pub fn ligar(&mut self) -> io::Result<()> {
        if self.ligado() {
            return Ok(());
        }
        let mut fds = Vec::new();
        for p in &self.progs {
            match ligar_tp(&p.grupo, &p.nome, &p.fd) {
                Ok(fd) => fds.push(fd),
                Err(e) if !p.obrigatorio => eprintln!("nula-engasgo: aviso: {}/{} não ligou ({e}); sigo sem ele", p.grupo, p.nome),
                Err(e) => return Err(e),
            }
        }
        self.ligados = fds;
        Ok(())
    }

    /// desliga (fecha os perf_events): sem jogo, custo zero no escalonador
    pub fn desligar(&mut self) {
        self.ligados.clear();
        for n in ["fila", "bloq", "tids"] {
            self.mapas[n].limpar();
        }
        // zera os contadores por CPU
        let z = [0u8; 24];
        for cpu in 0..self.mapas["cpus"].max {
            let _ = self.mapas["cpus"].por(&cpu.to_ne_bytes(), &z);
        }
    }
}

fn carregar_prog(ins: &[u8], licenca: &[u8], nome: &str) -> io::Result<OwnedFd> {
    let mut lic = licenca.to_vec();
    if lic.last() != Some(&0) {
        lic.push(0);
    }
    let mut log = vec![0u8; 0];
    for tentativa in 0..2 {
        let mut a = [0u8; 72];
        p32(&mut a, 0, PROG_TRACEPOINT);
        p32(&mut a, 4, (ins.len() / 8) as u32);
        p64(&mut a, 8, ins.as_ptr() as u64);
        p64(&mut a, 16, lic.as_ptr() as u64);
        if tentativa == 1 {
            log = vec![0u8; 1 << 20];
            p32(&mut a, 24, 1);
            p32(&mut a, 28, log.len() as u32);
            p64(&mut a, 32, log.as_mut_ptr() as u64);
        }
        let n = nome.as_bytes();
        let n = &n[..n.len().min(15)];
        a[48..48 + n.len()].copy_from_slice(n);
        match sys_bpf(BPF_PROG_LOAD, &mut a) {
            Ok(fd) => return Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) }),
            Err(e) if tentativa == 1 => {
                let fim = log.iter().position(|&c| c == 0).unwrap_or(log.len());
                let txt = String::from_utf8_lossy(&log[..fim]);
                let cauda: String = txt.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                return Err(io::Error::new(e.kind(), format!("verificador recusou {nome}: {e}\n{cauda}")));
            }
            Err(_) => {}
        }
    }
    unreachable!()
}

fn ligar_tp(grupo: &str, nome: &str, prog: &OwnedFd) -> io::Result<OwnedFd> {
    let id = tp_id(grupo, nome)?;
    let mut attr = [0u8; 128];
    p32(&mut attr, 0, 2); // PERF_TYPE_TRACEPOINT
    p32(&mut attr, 4, 128); // size
    p64(&mut attr, 8, id); // config
    p64(&mut attr, 16, 1); // sample_period
    p64(&mut attr, 24, 1 << 10); // PERF_SAMPLE_RAW
    p32(&mut attr, 48, 1); // wakeup_events
    let fd = unsafe { libc::syscall(libc::SYS_perf_event_open, attr.as_ptr(), -1i32, 0i32, -1i32, 8u64 /* PERF_FLAG_FD_CLOEXEC */) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    const SET_BPF: libc::c_ulong = 0x4004_2408;
    const ENABLE: libc::c_ulong = 0x2400;
    if unsafe { libc::ioctl(fd.as_raw_fd(), SET_BPF as _, prog.as_raw_fd()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { libc::ioctl(fd.as_raw_fd(), ENABLE as _, 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn formato_do_tracefs() {
        let t = "name: sched_migrate_task\nformat:\n\tfield:unsigned short common_type;\toffset:0;\tsize:2;\tsigned:0;\n\
                 \tfield:__data_loc char[] comm;\toffset:8;\tsize:4;\tsigned:0;\n\tfield:pid_t pid;\toffset:12;\tsize:4;\tsigned:1;\n\
                 \tfield:char prev_comm[16];\toffset:8;\tsize:16;\tsigned:0;\n";
        let m = parse_formato(t);
        assert_eq!(m["pid"], (12, 4));
        assert_eq!(m["comm"], (8, 4));
        assert_eq!(m["prev_comm"], (8, 16));
    }

    #[test]
    fn objeto_embutido_tem_os_programas() {
        let elf = ler_elf(OBJETO).unwrap();
        let nomes: Vec<_> = elf.secoes.iter().map(|s| s.nome.as_str()).collect();
        for p in ["tracepoint/sched/sched_switch", "tracepoint/sched/sched_wakeup", "tracepoint/sched/sched_migrate_task", "maps", "license"] {
            assert!(nomes.contains(&p), "falta {p}");
        }
        let syms = simbolos(OBJETO, &elf);
        let mi = elf.secoes.iter().position(|s| s.nome == "maps").unwrap();
        let mapas: Vec<_> = syms.iter().filter(|s| s.secao as usize == mi).map(|s| s.nome.clone()).collect();
        for m in ["campos", "jogo", "tids", "fila", "bloq", "cpus", "roubo", "disco", "sujo"] {
            assert!(mapas.iter().any(|x| x == m), "falta mapa {m}");
        }
    }

    #[test]
    fn balde_ida_e_volta() {
        let ns = 123_456_789_000u64;
        assert!(balde_ns(balde(ns)) <= ns && ns - balde_ns(balde(ns)) < 1 << BALDE_SHIFT);
    }
}
