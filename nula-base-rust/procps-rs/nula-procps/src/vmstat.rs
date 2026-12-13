//! vmstat compatível com o do procps-ng 4.0.6: mesmas colunas, contas, arredondamentos e mensagens.
//! (O 4.0.6 mudou duas coisas visíveis: coluna larga demais "empurra" as próximas e elas se
//! encolhem pra compensar, e os percentuais de CPU não são mais cortados em 32 bits; o -s ganhou
//! as linhas de pgalloc e pgfree.)
//! As contas imitam o C bit a bit (conversões double → inteiro, divisões com sinal, campos de 32 bits),
//! porque é isso que aparece na tela quando os contadores do kernel fazem coisas estranhas.

use crate::free::{read_meminfo, Mem};
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;
use std::io::Write;

const LONGOPTS: [LongOpt; 14] = [
    LongOpt { name: "active", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "forks", has: Has::No, val: b'f' as i32 },
    LongOpt { name: "slabs", has: Has::No, val: b'm' as i32 },
    LongOpt { name: "one-header", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "stats", has: Has::No, val: b's' as i32 },
    LongOpt { name: "disk", has: Has::No, val: b'd' as i32 },
    LongOpt { name: "disk-sum", has: Has::No, val: b'D' as i32 },
    LongOpt { name: "partition", has: Has::Req, val: b'p' as i32 },
    LongOpt { name: "unit", has: Has::Req, val: b'S' as i32 },
    LongOpt { name: "wide", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "timestamp", has: Has::No, val: b't' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "no-first", has: Has::No, val: b'y' as i32 },
];

const DISK: u32 = 1;
const VMSUM: u32 = 2;
const SLAB: u32 = 4;
const PART: u32 = 8;
const DISKSUM: u32 = 16;

static mut PROG: String = String::new();
fn prog() -> &'static str {
    unsafe { &*std::ptr::addr_of!(PROG) }
}

fn usage(err: bool) -> ! {
    let t = include_str!("vmstat.help").replacen(" vmstat [options]", &format!(" {} [options]", prog()), 1);
    if err {
        let _ = std::io::stdout().flush();
        eprint!("{}", t);
        std::process::exit(1);
    }
    print!("{}", t);
    crate::close_stdout();
    std::process::exit(0);
}

fn die(msg: &str) -> ! {
    let _ = std::io::stdout().flush();
    eprintln!("{}: {}", prog(), msg);
    std::process::exit(1);
}

fn die_errno(msg: &str) -> ! {
    let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let s = unsafe { std::ffi::CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() };
    die(&format!("{}: {}", msg, s));
}

fn strtol_or_err(s: &[u8]) -> i64 {
    let shown = String::from_utf8_lossy(s);
    if !s.is_empty() {
        let c = std::ffi::CString::new(s).unwrap_or_default();
        let mut end: *mut libc::c_char = std::ptr::null_mut();
        unsafe {
            *libc::__errno_location() = 0;
            let v = libc::strtol(c.as_ptr(), &mut end, 10);
            let e = *libc::__errno_location();
            if e == 0 && end != c.as_ptr() as *mut _ && *end == 0 {
                return v as i64;
            }
            if e != 0 {
                let es = std::ffi::CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned();
                die(&format!("failed to parse argument: '{}': {}", shown, es));
            }
        }
    }
    die(&format!("failed to parse argument: '{}'", shown));
}

// ---------- conversões como o cvttsd2si do C ----------

/// double → long com truncamento; fora da faixa vira LONG_MIN (o que o processador devolve).
fn ci64(x: f64) -> i64 {
    if x.is_nan() || x >= 9223372036854775808.0 || x < -9223372036854775808.0 {
        i64::MIN
    } else {
        x as i64
    }
}

/// double → unsigned long como o gcc gera.
fn d2u(x: f64) -> u64 {
    if x >= 9223372036854775808.0 {
        (ci64(x - 9223372036854775808.0) as u64) ^ (1u64 << 63)
    } else {
        ci64(x) as u64
    }
}

// ---------- leitura do /proc ----------

#[derive(Default, Clone)]
struct Stat {
    t: [u64; 10], // user nice system idle iowait irq softirq steal guest guest_nice
    intr: u64,
    ctxt: u64,
    btime: u64,
    procs: u64,
    running: u64,
    blocked: u64,
}

fn num(s: &[u8]) -> u64 {
    s.iter().take_while(|c| c.is_ascii_digit()).fold(0u64, |a, &c| a.wrapping_mul(10).wrapping_add((c - b'0') as u64))
}

fn read_stat() -> Option<Stat> {
    let d = proc::read_file(b"/proc/stat", 1 << 20)?;
    let mut s = Stat::default();
    for line in d.split(|&c| c == b'\n') {
        let mut it = line.split(|&c| c == b' ').filter(|x| !x.is_empty());
        let Some(k) = it.next() else { continue };
        match k {
            b"cpu" => {
                for (i, v) in it.take(10).enumerate() {
                    s.t[i] = num(v);
                }
            }
            b"intr" => s.intr = it.next().map(num).unwrap_or(0),
            b"ctxt" => s.ctxt = it.next().map(num).unwrap_or(0),
            b"btime" => s.btime = it.next().map(num).unwrap_or(0),
            b"processes" => s.procs = it.next().map(num).unwrap_or(0),
            b"procs_running" => s.running = it.next().map(num).unwrap_or(0),
            b"procs_blocked" => s.blocked = it.next().map(num).unwrap_or(0),
            _ => {}
        }
    }
    // a libproc2 não conta o próprio vmstat entre os processos rodando
    if s.running > 0 {
        s.running -= 1;
    }
    Some(s)
}

#[derive(Default, Clone, Copy)]
struct Vm {
    pgpgin: u64,
    pgpgout: u64,
    pswpin: u64,
    pswpout: u64,
    pgalloc: [u64; 5],
    pgfree: u64,
}

fn read_vm() -> Vm {
    let mut v = Vm::default();
    let d = proc::read_file(b"/proc/vmstat", 1 << 20).unwrap_or_default();
    for line in d.split(|&c| c == b'\n') {
        let mut it = line.splitn(2, |&c| c == b' ');
        let k = it.next().unwrap_or(b"");
        let n = it.next().map(num).unwrap_or(0);
        match k {
            b"pgpgin" => v.pgpgin = n,
            b"pgpgout" => v.pgpgout = n,
            b"pswpin" => v.pswpin = n,
            b"pswpout" => v.pswpout = n,
            b"pgalloc_dma" => v.pgalloc[0] = n,
            b"pgalloc_dma32" => v.pgalloc[1] = n,
            b"pgalloc_high" => v.pgalloc[2] = n,
            b"pgalloc_movable" => v.pgalloc[3] = n,
            b"pgalloc_normal" => v.pgalloc[4] = n,
            b"pgfree" => v.pgfree = n,
            _ => {}
        }
    }
    v
}

fn read_uptime() -> Option<f64> {
    let d = proc::read_file(b"/proc/uptime", 1024)?;
    let s = String::from_utf8_lossy(&d).into_owned();
    s.split_whitespace().next()?.parse::<f64>().ok()
}

#[derive(Clone)]
struct Disk {
    name: Vec<u8>,
    is_disk: bool,
    f: [u64; 11],
}

fn read_disks() -> Option<Vec<Disk>> {
    let d = proc::read_file(b"/proc/diskstats", 4 << 20)?;
    let mut v = Vec::new();
    for line in d.split(|&c| c == b'\n') {
        let w: Vec<&[u8]> = line.split(|&c| c == b' ' || c == b'\t').filter(|x| !x.is_empty()).collect();
        if w.len() < 3 {
            continue;
        }
        let name: Vec<u8> = w[2].iter().take(31).cloned().collect();
        let mut f = [0u64; 11];
        for i in 0..11 {
            if let Some(x) = w.get(3 + i) {
                f[i] = num(x);
            }
        }
        // como a libproc2: é disco se existir /sys/block/<nome> (com '/' virando '!', caminho de até 31 bytes)
        let mut p: Vec<u8> = b"/sys/block/".to_vec();
        p.extend(name.iter().map(|&c| if c == b'/' { b'!' } else { c }));
        p.truncate(31);
        let is_disk = {
            use std::os::unix::ffi::OsStrExt;
            std::path::Path::new(std::ffi::OsStr::from_bytes(&p)).exists()
        };
        v.push(Disk { name, is_disk, f });
    }
    Some(v)
}

// ---------- estado do programa ----------

struct Cfg {
    a: bool,
    w: bool,
    t: bool,
    y: bool,
    moreheaders: bool,
    height: u32,
    unit: u64,
    unit_lbl: u8,
    mode: u32,
    sleep: u32,
    num: u64,
    infinite: bool,
    part: Vec<u8>,
    kbpp: u64,
}

impl Cfg {
    fn unit_conv(&self, x: u64) -> u64 {
        let k = if self.mode == SLAB { 1.0 } else { 1024.0 };
        d2u(x as f64 / self.unit as f64 * k)
    }
}

fn csleep(s: u32) {
    unsafe {
        libc::sleep(s);
    }
}

fn now_str(fmt: &[u8]) -> String {
    unsafe {
        let mut t: libc::time_t = 0;
        libc::time(&mut t);
        let tm = libc::localtime(&t);
        if tm.is_null() {
            return String::new();
        }
        let mut buf = [0u8; 32];
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, 32, fmt.as_ptr() as *const libc::c_char, tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

fn tz_hdr() -> String {
    let mut z = now_str(b"%Z\0");
    if z.len() > 19 {
        z.truncate(19);
    }
    format!(" {:>19}", z)
}

type Out<'a> = std::io::StdoutLock<'a>;

fn vm_header(o: &mut Out, c: &Cfg) {
    let mut s = String::new();
    if c.w {
        s.push_str("--procs-- -----------------------memory---------------------- ---swap-- -----io---- -system-- ----------cpu----------");
    } else {
        s.push_str("procs -----------memory---------- ---swap-- -----io---- -system-- -------cpu-------");
    }
    if c.t {
        s.push_str(" -----timestamp-----");
    }
    s.push('\n');
    let (b, k) = if c.a { ("inact", "active") } else { ("buff", "cache") };
    if c.w {
        s.push_str(&format!(
            "{:>4} {:>4} {:>12} {:>12} {:>12} {:>12} {:>4} {:>4} {:>5} {:>5} {:>4} {:>4} {:>3} {:>3} {:>3} {:>3} {:>3} {:>3}",
            "r", "b", "swpd", "free", b, k, "si", "so", "bi", "bo", "in", "cs", "us", "sy", "id", "wa", "st", "gu"
        ));
    } else {
        s.push_str(&format!(
            "{:>2} {:>2} {:>6} {:>6} {:>6} {:>6} {:>4} {:>4} {:>5} {:>5} {:>4} {:>4} {:>2} {:>2} {:>2} {:>2} {:>2} {:>2}",
            "r", "b", "swpd", "free", b, k, "si", "so", "bi", "bo", "in", "cs", "us", "sy", "id", "wa", "st", "gu"
        ));
    }
    if c.t {
        s.push_str(&tz_hdr());
    }
    s.push('\n');
    let _ = o.write_all(s.as_bytes());
}

#[allow(clippy::too_many_arguments)]
fn vm_line(o: &mut Out, c: &Cfg, st: &Stat, m: &Mem, io: [u64; 4], sys: [u32; 2], cpu: [u64; 6], ts: &str) {
    let (b, k) = if c.a { (m.inactive, m.active) } else { (m.buffers, m.cached.wrapping_add(m.srecl)) };
    let v: [u64; 18] = [
        st.running as u64,
        st.blocked as u64,
        c.unit_conv(m.swap_used),
        c.unit_conv(m.free),
        c.unit_conv(b),
        c.unit_conv(k),
        io[0] as u32 as u64,
        io[1] as u32 as u64,
        io[2] as u32 as u64,
        io[3] as u32 as u64,
        sys[0] as u64,
        sys[1] as u64,
        cpu[0],
        cpu[1],
        cpu[2],
        cpu[3],
        cpu[4],
        cpu[5],
    ];
    const LARG: [usize; 18] = [2, 2, 6, 6, 6, 6, 4, 4, 5, 5, 4, 4, 2, 2, 2, 2, 2, 2];
    const LARG_W: [usize; 18] = [4, 4, 12, 12, 12, 12, 4, 4, 5, 5, 4, 4, 3, 3, 3, 3, 3, 3];
    // output_line do 4.0.6: o que uma coluna passa da largura ("skew") é descontado das
    // próximas que tiverem folga
    let mut s = String::new();
    let mut skew = 0usize;
    for (n, &x) in v.iter().enumerate() {
        let mut digitos = 1usize;
        let mut t = x;
        while t > 9 {
            t /= 10;
            digitos += 1;
        }
        let mut w = if c.w { LARG_W[n] } else { LARG[n] };
        while skew > 0 && digitos < w {
            w -= 1;
            skew -= 1;
        }
        s.push_str(&format!("{:>w$}", x, w = w));
        if digitos > w {
            skew += digitos - w;
        }
        if n < 17 {
            s.push(' ');
        }
    }
    if c.t {
        s.push(' ');
        s.push_str(ts);
    }
    s.push('\n');
    let _ = o.write_all(s.as_bytes());
}

/// Percentuais como no C: (100*x + Div/2) / Div com divisão com sinal.
fn pcts(us: u64, sy: u64, id: u64, wa: u64, st: u64, gu: u64, div: u64) -> [u64; 6] {
    let half = (div >> 1) as i64;
    let p = |x: u64| -> u64 {
        let n = (x as i64).wrapping_mul(100).wrapping_add(half);
        let d = div as i64;
        if d == -1 {
            n.wrapping_neg() as u64
        } else {
            (n / d) as u64
        }
    };
    [p(us), p(sy), p(id), p(wa), p(st), p(gu)]
}

fn new_format(c: &mut Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    let half = c.sleep >> 1;
    let Some(mut st) = read_stat() else { die_errno("Unable to create system stat structure") };
    let mut up = match read_uptime() {
        Some(u) => u,
        None => die_errno("Unable to get uptime"),
    };
    if up == 0.0 {
        up = 1.0;
    }
    vm_header(&mut o, c);
    let mut vm = read_vm();
    let m = read_meminfo();
    let mut i: u32 = 1;
    let mut debt: i32 = 0;
    if c.y {
        c.num = c.num.wrapping_add(1);
    } else {
        let ts = if c.t { now_str(b"%Y-%m-%d %H:%M:%S\0") } else { String::new() };
        if let Some(s) = read_stat() {
            st = s;
        }
        let t = &st.t;
        let user = t[0].wrapping_add(t[1]);
        let sys = t[2].wrapping_add(t[5]).wrapping_add(t[6]);
        let mut idle = t[3];
        let gue = t[8].wrapping_add(t[9]);
        let mut div = user.wrapping_add(sys).wrapping_add(idle).wrapping_add(t[4]).wrapping_add(t[7]);
        if div == 0 {
            div = 1;
            idle = 1;
        }
        let us = if (user as i64) < (gue as i64) { 0 } else { user.wrapping_sub(gue) };
        let cpu = pcts(us, sys, idle, t[4], t[7], gue, div);
        let cs = (st.ctxt / div) as u32;
        let inn = ci64(st.intr as f64 / up) as u32;
        let bi = ci64(vm.pgpgin as f64 / up) as u64;
        let bo = ci64(vm.pgpgout as f64 / up) as u64;
        let si = ci64(c.unit_conv(vm.pswpin.wrapping_mul(c.kbpp)) as f64 / up) as u64;
        let so = ci64(c.unit_conv(vm.pswpout.wrapping_mul(c.kbpp)) as f64 / up) as u64;
        vm_line(&mut o, c, &st, &m, [si, so, bi, bo], [inn, cs], cpu, &ts);
    }
    loop {
        if !c.infinite && (i as u64) >= c.num {
            break;
        }
        csleep(c.sleep);
        if c.moreheaders && i % c.height == 0 {
            vm_header(&mut o, c);
        }
        let new = read_stat().unwrap_or_else(|| die("Unable to select stat information"));
        // stat_derive_unique da libproc2 4.0.6: se qualquer contador (os 10 do kernel ou as 5
        // somas) andou para trás (CPU saiu/entrou), todos os deltas viram zero
        let sums = |t: &[u64; 10]| {
            let xusr = t[0].wrapping_add(t[1]);
            let xsys = t[2].wrapping_add(t[5]).wrapping_add(t[6]);
            let xidl = t[3].wrapping_add(t[4]);
            let xtot = xusr.wrapping_add(xsys).wrapping_add(xidl).wrapping_add(t[7]);
            let xbsy = xtot.wrapping_sub(xidl);
            [xusr, xsys, xidl, xbsy, xtot]
        };
        let (sn, so) = (sums(&new.t), sums(&st.t));
        let back = (0..5).any(|k| sn[k] < so[k]) || (0..10).any(|k| new.t[k] < st.t[k]);
        let d = |k: usize| if back { 0 } else { new.t[k] - st.t[k] };
        let user = d(0).wrapping_add(d(1));
        let sys = d(2).wrapping_add(d(5)).wrapping_add(d(6));
        let mut idl = d(3);
        let iow = d(4);
        let sto = d(7);
        let gue = d(8).wrapping_add(d(9));
        let dintr = new.intr.wrapping_sub(st.intr) as u32;
        let dctxt = new.ctxt.wrapping_sub(st.ctxt) as u32;
        let nvm = read_vm();
        let m = read_meminfo();
        let ts = if c.t { now_str(b"%Y-%m-%d %H:%M:%S\0") } else { String::new() };
        // "idle can run backwards for a moment" — a mesma gambiarra do C
        if debt != 0 {
            idl = (debt.wrapping_add(idl as i32)) as i64 as u64;
        }
        if (idl as i32) < 0 {
            debt = idl as i32;
            idl = 0;
        } else {
            debt = 0;
        }
        let mut div = user.wrapping_add(sys).wrapping_add(idl).wrapping_add(iow).wrapping_add(sto);
        if div == 0 {
            div = 1;
            idl = 1;
        }
        let us = if (user as i64) < (gue as i64) { 0 } else { user.wrapping_sub(gue) };
        let cpu = pcts(us, sys, idl, iow, sto, gue, div);
        let sl = c.sleep as u64;
        let h = half as u64;
        let si = c.unit_conv(nvm.pswpin.wrapping_sub(vm.pswpin).wrapping_mul(c.kbpp)).wrapping_add(h) / sl;
        let so = c.unit_conv(nvm.pswpout.wrapping_sub(vm.pswpout).wrapping_mul(c.kbpp)).wrapping_add(h) / sl;
        let bi = h.wrapping_sub(vm.pgpgin).wrapping_add(nvm.pgpgin) / sl;
        let bo = h.wrapping_sub(vm.pgpgout).wrapping_add(nvm.pgpgout) / sl;
        let inn = dintr.wrapping_add(half) / c.sleep;
        let cs = dctxt.wrapping_add(half) / c.sleep;
        vm_line(&mut o, c, &new, &m, [si, so, bi, bo], [inn, cs], cpu, &ts);
        st = new;
        vm = nvm;
        i = i.wrapping_add(1);
    }
    0
}

fn disk_header(o: &mut Out, c: &Cfg) {
    let mut s = String::new();
    if c.w {
        s.push_str("disk- -------------------reads------------------- -------------------writes------------------ ------IO-------");
    } else {
        s.push_str("disk- ------------reads------------ ------------writes----------- -----IO------");
    }
    if c.t {
        s.push_str(" -----timestamp-----");
    }
    s.push('\n');
    if c.w {
        s.push_str(&format!(
            "{:>5} {:>9} {:>9} {:>11} {:>11} {:>9} {:>9} {:>11} {:>11} {:>7} {:>7}",
            "", "total", "merged", "sectors", "ms", "total", "merged", "sectors", "ms", "cur", "sec"
        ));
    } else {
        s.push_str(&format!(
            "{:>5} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6}",
            "", "total", "merged", "sectors", "ms", "total", "merged", "sectors", "ms", "cur", "sec"
        ));
    }
    if c.t {
        s.push_str(&tz_hdr());
    }
    s.push('\n');
    let _ = o.write_all(s.as_bytes());
}

fn left(n: &[u8], w: usize) -> String {
    let s = String::from_utf8_lossy(n).into_owned();
    format!("{:<w$}", s, w = w)
}

fn disk_format(c: &Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    if read_disks().is_none() {
        die_errno("Unable to create diskstat structure");
    }
    if !c.moreheaders {
        disk_header(&mut o, c);
    }
    let mut j: u64 = 0;
    loop {
        if !c.infinite && j >= c.num {
            break;
        }
        let ds = read_disks().unwrap_or_else(|| die("Unable to retrieve disk statistics"));
        if c.moreheaders {
            disk_header(&mut o, c);
        }
        for d in ds.iter().filter(|d| d.is_disk) {
            let f = &d.f;
            let cur = (f[8] as i32) / 1000;
            let sec = f[9] / 1000;
            let mut s = if c.w {
                format!(
                    "{} {:>9} {:>9} {:>11} {:>11} {:>9} {:>9} {:>11} {:>11} {:>7} {:>7}",
                    left(&d.name, 5), f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], cur, sec
                )
            } else {
                format!(
                    "{} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6} {:>7} {:>7} {:>6} {:>6}",
                    left(&d.name, 5), f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], cur, sec
                )
            };
            if c.t {
                s.push(' ');
                s.push_str(&now_str(b"%Y-%m-%d %H:%M:%S\0"));
            }
            s.push('\n');
            let _ = o.write_all(s.as_bytes());
        }
        j += 1;
        if !c.infinite && j >= c.num {
            break;
        }
        csleep(c.sleep);
    }
    0
}

fn part_format(c: &Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    let ds = read_disks().unwrap_or_else(|| die_errno("Unable to create diskstat structure"));
    if !ds.iter().any(|d| d.name == c.part) {
        die(&format!("Disk/Partition {} not found", String::from_utf8_lossy(&c.part)));
    }
    let _ = writeln!(o, "{} {:>10}  {:>16}  {:>10}  {:>16}", left(&c.part, 10), "reads", "read sectors", "writes", "requested writes");
    let mut j: u64 = 0;
    loop {
        if !c.infinite && j >= c.num {
            break;
        }
        let ds = read_disks().unwrap_or_else(|| die("Unable to retrieve disk statistics"));
        if let Some(d) = ds.iter().find(|d| d.name == c.part) {
            let _ = writeln!(o, "{:>21}  {:>16}  {:>10}  {:>16}", d.f[0], d.f[2], d.f[4], d.f[6]);
        }
        j += 1;
        if !c.infinite && j >= c.num {
            break;
        }
        csleep(c.sleep);
    }
    0
}

fn disk_sum(_c: &Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    let ds = read_disks().unwrap_or_else(|| die_errno("Unable to create diskstat structure"));
    let (mut nd, mut np) = (0i32, 0i32);
    let mut s = [0u64; 11];
    for d in &ds {
        if !d.is_disk {
            np += 1;
            continue;
        }
        nd += 1;
        for k in 0..8 {
            s[k] = s[k].wrapping_add(d.f[k]);
        }
        s[8] = s[8].wrapping_add(((d.f[8] as i32) / 1000) as i64 as u64);
        s[9] = s[9].wrapping_add(d.f[9] / 1000);
        s[10] = s[10].wrapping_add(d.f[10] / 1000);
    }
    let names = [
        "total reads",
        "merged reads",
        "read sectors",
        "milli reading",
        "writes",
        "merged writes",
        "written sectors",
        "milli writing",
        "inprogress IO",
        "milli spent IO",
        "milli weighted IO",
    ];
    let _ = writeln!(o, "{:>13} disks", nd);
    let _ = writeln!(o, "{:>13} partitions", np);
    for k in 0..11 {
        let _ = writeln!(o, "{:>13} {}", s[k], names[k]);
    }
    0
}

fn sum_format(c: &Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    let st = read_stat().unwrap_or_else(|| die_errno("Unable to create system stat structure"));
    let vm = read_vm();
    let m = read_meminfo();
    let u = c.unit_lbl as char;
    let mem = [
        (m.total, "total memory"),
        (m.used, "used memory"),
        (m.active, "active memory"),
        (m.inactive, "inactive memory"),
        (m.free, "free memory"),
        (m.buffers, "buffer memory"),
        (m.cached.wrapping_add(m.srecl), "swap cache"),
        (m.swap_total, "total swap"),
        (m.swap_used, "used swap"),
        (m.swap_free, "free swap"),
    ];
    let mut s = String::new();
    for (v, n) in mem {
        s.push_str(&format!("{:>13} {} {}\n", c.unit_conv(v), u, n));
    }
    let tn = [
        "non-nice user cpu ticks",
        "nice user cpu ticks",
        "system cpu ticks",
        "idle cpu ticks",
        "IO-wait cpu ticks",
        "IRQ cpu ticks",
        "softirq cpu ticks",
        "stolen cpu ticks",
        "non-nice guest cpu ticks",
        "nice guest cpu ticks",
    ];
    for k in 0..10 {
        s.push_str(&format!("{:>13} {}\n", st.t[k] as i64, tn[k]));
    }
    s.push_str(&format!("{:>13} K paged in\n", vm.pgpgin));
    s.push_str(&format!("{:>13} K paged out\n", vm.pgpgout));
    s.push_str(&format!("{:>13} pages swapped in\n", vm.pswpin));
    s.push_str(&format!("{:>13} pages swapped out\n", vm.pswpout));
    let pa = ["dma", "dma32", "high", "movable", "normal"];
    for k in 0..5 {
        s.push_str(&format!("{:>13} pages alloc in {}\n", vm.pgalloc[k], pa[k]));
    }
    s.push_str(&format!("{:>13} pages free\n", vm.pgfree));
    s.push_str(&format!("{:>13} interrupts\n", st.intr));
    s.push_str(&format!("{:>13} CPU context switches\n", st.ctxt));
    s.push_str(&format!("{:>13} boot time\n", st.btime));
    s.push_str(&format!("{:>13} forks\n", st.procs));
    let _ = o.write_all(s.as_bytes());
    0
}

struct Slab {
    name: Vec<u8>,
    active: u32,
    num: u32,
    size: u32,
    perslab: u32,
}

fn read_slabs() -> Result<Vec<Slab>, ()> {
    use std::io::Read;
    let mut f = std::fs::File::open("/proc/slabinfo").map_err(|e| {
        unsafe { *libc::__errno_location() = e.raw_os_error().unwrap_or(0) };
    })?;
    let mut d = Vec::new();
    let _ = f.read_to_end(&mut d);
    let mut v = Vec::new();
    for line in d.split(|&c| c == b'\n') {
        if line.is_empty() || line[0] == b'#' || line.starts_with(b"slabinfo -") {
            continue;
        }
        let w: Vec<&[u8]> = line.split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
        if w.len() < 6 {
            continue;
        }
        v.push(Slab { name: w[0].to_vec(), active: num(w[1]) as u32, num: num(w[2]) as u32, size: num(w[3]) as u32, perslab: num(w[4]) as u32 });
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(v)
}

fn slab_header(o: &mut Out) {
    let _ = writeln!(o, "{:<24} {:>6} {:>6} {:>6} {:>6}", "Cache", "Num", "Total", "Size", "Pages");
}

fn slab_format(c: &Cfg) -> i32 {
    let out = std::io::stdout();
    let mut o = out.lock();
    if read_slabs().is_err() {
        die_errno("Unable to create slabinfo structure");
    }
    if !c.moreheaders {
        slab_header(&mut o);
    }
    let mut j: u64 = 0;
    loop {
        if !c.infinite && j >= c.num {
            break;
        }
        let v = read_slabs().unwrap_or_else(|_| die("Unable to get slabinfo node data"));
        for (k, s) in v.iter().enumerate() {
            if c.moreheaders && (k as u32) % c.height == 0 {
                slab_header(&mut o);
            }
            let n: String = String::from_utf8_lossy(&s.name).chars().take(24).collect();
            let _ = writeln!(o, "{:<24} {:>6} {:>6} {:>6} {:>6}", n, s.active, s.num, s.size, s.perslab);
        }
        j += 1;
        if !c.infinite && j >= c.num {
            break;
        }
        csleep(c.sleep);
    }
    0
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    unsafe {
        PROG = a0.rsplit('/').next().unwrap_or(&a0).to_string();
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    proc::init_locale();
    let mut c = Cfg {
        a: false,
        w: false,
        t: false,
        y: false,
        moreheaders: true,
        height: 22,
        unit: 1024,
        unit_lbl: b'K',
        mode: 0,
        sleep: 1,
        num: 1,
        infinite: false,
        part: Vec::new(),
        kbpp: (unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64) >> 10,
    };
    let mut g = Getopt::new(&args, b"afmnsdDp:S:wthVy", &LONGOPTS);
    while let Some(ev) = g.next() {
        let (ch, arg) = match ev {
            Ev::Err => usage(true),
            Ev::Opt(ch, a) => (ch, a.unwrap_or_default()),
        };
        match ch as u8 {
            b'a' => c.a = true,
            b'f' => {
                let p = read_stat().map(|s| s.procs).unwrap_or(0);
                println!("{:>13} forks", p);
                crate::close_stdout();
                std::process::exit(0);
            }
            b'm' => c.mode |= SLAB,
            b'n' => c.moreheaders = false,
            b's' => c.mode |= VMSUM,
            b'd' => c.mode |= DISK,
            b'D' => c.mode |= DISKSUM,
            b'p' => {
                c.mode |= PART;
                let p = if arg.starts_with(b"/dev/") { arg[5..].to_vec() } else { arg.clone() };
                c.part = p;
            }
            b'S' => {
                let k = arg.first().copied().unwrap_or(0);
                c.unit = match k {
                    b'B' | b'b' => 1,
                    b'k' => 1000,
                    b'm' => 1000000,
                    b'K' => 1024,
                    b'M' => 1048576,
                    _ => die("-S requires k, K, m or M (default is KiB)"),
                };
                c.unit_lbl = k;
            }
            b'w' => c.w = true,
            b't' => c.t = true,
            b'h' => usage(false),
            b'V' => {
                println!("{} from procps-ng 4.0.6 (nula-procps {})", prog(), env!("CARGO_PKG_VERSION"));
                crate::close_stdout();
                std::process::exit(0);
            }
            b'y' => c.y = true,
            _ => usage(true),
        }
    }
    let mut pos = g.positional.iter();
    if let Some(a) = pos.next() {
        let v = strtol_or_err(a);
        if v <= 0 {
            die("delay must be positive integer");
        }
        if v > u32::MAX as i64 {
            die("too large delay value");
        }
        c.sleep = v as u32;
        c.infinite = true;
    }
    if let Some(a) = pos.next() {
        c.num = strtol_or_err(a) as u64;
        c.infinite = false;
    }
    if pos.next().is_some() {
        usage(true);
    }
    if c.moreheaders {
        let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) };
        c.height = if r == -1 || ws.ws_row == 0 {
            21
        } else {
            let h = ws.ws_row as i32 - 3;
            if h > 0 {
                h as u32
            } else {
                22
            }
        };
    }
    let rc = match c.mode {
        0 => new_format(&mut c),
        DISK => disk_format(&c),
        VMSUM => sum_format(&c),
        SLAB => slab_format(&c),
        PART => part_format(&c),
        DISKSUM => disk_sum(&c),
        _ => usage(true),
    };
    crate::close_stdout();
    rc
}
