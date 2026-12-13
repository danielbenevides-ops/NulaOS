//! clockdiff (iputils 20250605) em Rust. BSD-3-Clause, como o clockdiff.c original
//! (Copyright (c) 1985, 1993 The Regents of the University of California). Mesma lógica,
//! mesmas mensagens e mesmo código de saída. Capacidades com capset direto, sem a libcap.

// Todas as funções e textos daqui ficam nas seções "nula_frio"/"nula_frio_ro" (ver ../frio.ld),
// fora das páginas que o tracepath carrega.
use crate::c::{self, errno};
use crate::{cerror, csf, eprintf, printf, trf};
use libc::{c_char, c_int, c_long, c_void, sockaddr, sockaddr_in, socklen_t};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

const RANGE: c_long = 1;
const MSGS: c_int = 50;
const TRIALS: c_int = 10;
const GOOD: c_int = 0;
const UNREACHABLE: c_int = 2;
const NONSTDTIME: c_int = 3;
const BREAK: c_int = 4;
const CONTINUE: c_int = 5;
const HOSTDOWN: c_int = 0x7fffffff;
const BIASP: c_long = 43199999;
const BIASN: c_long = -43200000;
const MODULO: c_long = 86400000;
const PROCESSING_TIME: c_long = 0;
const PACKET_IN: usize = 1024;
const ICMP_ECHOREPLY: u8 = 0;
const ICMP_ECHO: u8 = 8;
const ICMP_TIMESTAMP: u8 = 13;
const ICMP_TIMESTAMPREPLY: u8 = 14;
const IPOPT_TIMESTAMP: u8 = 68;
const IPOPT_TS_PRESPEC: u8 = 3;
const IP_OPTIONS: c_int = 4;

#[repr(C)]
struct LongOpt {
    name: *const c_char,
    has_arg: c_int,
    flag: *mut c_int,
    val: c_int,
}

extern "C" {
    fn getopt_long(argc: c_int, argv: *const *mut c_char, o: *const c_char, l: *const LongOpt, i: *mut c_int) -> c_int;
    fn ppoll(fds: *mut libc::pollfd, n: libc::nfds_t, t: *const libc::timespec, s: *const libc::sigset_t) -> c_int;
    fn strftime(s: *mut c_char, max: usize, f: *const c_char, tm: *const libc::tm) -> usize;
}

#[derive(PartialEq)]
enum Formato {
    Ctime,
    Iso,
}

struct Run {
    interactive: bool,
    id: u16,
    sock_raw: c_int,
    server: sockaddr_in,
    ip_opt_len: c_int,
    measure_delta: c_int,
    measure_delta1: c_int,
    seqno: u16,
    seqno0: u16,
    acked: u16,
    rtt: c_long,
    min_rtt: c_long,
    rtt_sigma: c_long,
    hisname: *mut c_char,
    time_format: Formato,
}

struct Mv {
    ts1: libc::timespec,
    tout: libc::timespec,
    count: c_int,
    cc: c_int,
    packet: [u8; PACKET_IN],
    length: socklen_t,
    msgcount: c_int,
    min1: c_long,
    min2: c_long,
}

#[link_section = "nula_frio"]
fn addcarry(mut sum: c_int) -> c_int {
    if sum as u32 & 0xffff_0000 != 0 {
        sum &= 0xffff;
        sum += 1;
    }
    sum
}

/// in_cksum() do C: soma de palavras de 16 bits na ordem da máquina.
#[link_section = "nula_frio"]
fn in_cksum(b: &[u8]) -> u16 {
    let mut sum: c_int = 0;
    let mut i = 0;
    while i + 1 < b.len() {
        sum += u16::from_ne_bytes([b[i], b[i + 1]]) as c_int;
        sum = addcarry(sum);
        i += 2;
    }
    if b.len() % 2 == 1 {
        sum += u16::from_ne_bytes([b[b.len() - 1], 0]) as c_int;
        sum = addcarry(sum);
    }
    (!sum & 0xffff) as u16
}

#[link_section = "nula_frio"]
fn be32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[link_section = "nula_frio"]
fn ne16(b: &[u8], o: usize) -> u16 {
    u16::from_ne_bytes([b[o], b[o + 1]])
}

#[link_section = "nula_frio"]
fn measure_inner_loop(ctl: &mut Run, mv: &mut Mv) -> c_int {
    let mut histime: c_long = 0;
    let mut histime1: c_long = 0;
    let recvtime: c_long;
    let sendtime: c_long;
    let mut p = libc::pollfd { fd: ctl.sock_raw, events: libc::POLLIN | libc::POLLHUP, revents: 0 };
    {
        let tmo = (ctl.rtt + ctl.rtt_sigma).max(1);
        mv.tout.tv_sec = tmo / 1000;
        mv.tout.tv_nsec = (tmo - (tmo / 1000) * 1000) * 1_000_000;
    }
    mv.count = unsafe { ppoll(&mut p, 1, &mv.tout, null()) };
    if mv.count <= 0 {
        return BREAK;
    }
    mv.ts1 = c::now(libc::CLOCK_REALTIME);
    mv.cc = unsafe {
        libc::recvfrom(ctl.sock_raw, mv.packet.as_mut_ptr() as *mut c_void, PACKET_IN, 0, null_mut(), &mut mv.length)
    } as c_int;
    if mv.cc < 0 {
        return -1;
    }
    let pk = &mv.packet;
    let ic = ((pk[0] & 0x0f) as usize) << 2; // ip->ihl << 2
    let typ = pk[ic];
    let id = ne16(pk, ic + 4);
    let seq = ne16(pk, ic + 6);
    if ((ctl.ip_opt_len != 0 && typ == ICMP_ECHOREPLY && pk[20] == IPOPT_TIMESTAMP) || typ == ICMP_TIMESTAMPREPLY)
        && id == ctl.id
        && seq >= ctl.seqno0
        && seq <= ctl.seqno
    {
        if ctl.acked < seq {
            ctl.acked = seq;
        }
        if ctl.ip_opt_len != 0 {
            let opt = &pk[20..];
            if (opt[3] & 0xf) != IPOPT_TS_PRESPEC {
                eprintf!(trf!("Wrong timestamp %d\n"), (opt[3] & 0xf) as c_int);
                return NONSTDTIME;
            }
            if opt[3] >> 4 != 0 && ((opt[3] >> 4) != 1 || ctl.ip_opt_len != 4 + 3 * 8) {
                eprintf!(trf!("Overflow %d hops\n"), (opt[3] >> 4) as c_int);
            }
            let (mut st, mut rt) = (0 as c_long, 0 as c_long);
            let n = (opt[2] as c_int - 5) / 8;
            let mut i = 0;
            while i < n {
                let t = be32(opt, 4 + i as usize * 8 + 4);
                if t & 0x8000_0000 != 0 {
                    return NONSTDTIME;
                }
                let t = t as c_long;
                if i == 0 {
                    st = t;
                }
                if i == 1 {
                    histime = t;
                    histime1 = t;
                }
                if i == 2 {
                    if ctl.ip_opt_len == 4 + 4 * 8 {
                        histime1 = t;
                    } else {
                        rt = t;
                    }
                }
                if i == 3 {
                    rt = t;
                }
                i += 1;
            }
            sendtime = st;
            recvtime = rt;
            if sendtime & histime & histime1 & recvtime == 0 {
                eprintf!(trf!("wrong timestamps\n"));
                return -1;
            }
        } else {
            recvtime = (mv.ts1.tv_sec % (24 * 60 * 60)) * 1000 + mv.ts1.tv_nsec / 1_000_000;
            sendtime = be32(pk, ic + 8) as c_long;
        }
        let diff = recvtime - sendtime;
        // diff pode ser negativo perto da meia-noite
        if diff < 0 {
            return CONTINUE;
        }
        ctl.rtt = (ctl.rtt * 3 + diff) / 4;
        ctl.rtt_sigma = (ctl.rtt_sigma * 3 + (diff - ctl.rtt).abs()) / 4;
        mv.msgcount += 1;
        if ctl.ip_opt_len == 0 {
            histime = be32(pk, ic + 12) as c_long;
            if histime & 0x8000_0000 != 0 {
                return NONSTDTIME;
            }
        }
        if ctl.interactive {
            printf!(csf!("."));
            c::fflush_stdout();
        }
        let mut delta1 = histime - sendtime;
        if delta1 < BIASN {
            delta1 += MODULO;
        } else if delta1 > BIASP {
            delta1 -= MODULO;
        }
        let mut delta2 = if ctl.ip_opt_len != 0 { recvtime - histime1 } else { recvtime - histime };
        if delta2 < BIASN {
            delta2 += MODULO;
        } else if delta2 > BIASP {
            delta2 -= MODULO;
        }
        if delta1 < mv.min1 {
            mv.min1 = delta1;
        }
        if delta2 < mv.min2 {
            mv.min2 = delta2;
        }
        if delta1 + delta2 < ctl.min_rtt {
            ctl.min_rtt = delta1 + delta2;
            ctl.measure_delta1 = ((delta1 - delta2) / 2 + PROCESSING_TIME) as c_int;
        }
        if diff < RANGE {
            mv.min1 = delta1;
            mv.min2 = delta2;
            return BREAK;
        }
    }
    CONTINUE
}

#[link_section = "nula_frio"]
fn measure(ctl: &mut Run) -> c_int {
    let mut mv = Mv {
        ts1: libc::timespec { tv_sec: 0, tv_nsec: 0 },
        tout: libc::timespec { tv_sec: 0, tv_nsec: 0 },
        count: 0,
        cc: 0,
        packet: [0; PACKET_IN],
        length: 0,
        msgcount: 0,
        min1: 0x7fffffff,
        min2: 0x7fffffff,
    };
    let mut op = [0u8; 64];
    let mut p = libc::pollfd { fd: ctl.sock_raw, events: libc::POLLIN | libc::POLLHUP, revents: 0 };
    ctl.min_rtt = 0x7fffffff;
    ctl.measure_delta = HOSTDOWN;
    ctl.measure_delta1 = HOSTDOWN;

    // esvazia a fila de entrada do ICMP
    while unsafe { ppoll(&mut p, 1, &mv.tout, null()) } != 0 {
        mv.length = size_of::<sockaddr_in>() as socklen_t;
        mv.cc = unsafe {
            libc::recvfrom(ctl.sock_raw, mv.packet.as_mut_ptr() as *mut c_void, PACKET_IN, 0, null_mut(), &mut mv.length)
        } as c_int;
        if mv.cc < 0 {
            return -1;
        }
    }

    mv.length = size_of::<sockaddr_in>() as socklen_t;
    op[0] = if ctl.ip_opt_len != 0 { ICMP_ECHO } else { ICMP_TIMESTAMP };
    op[4..6].copy_from_slice(&ctl.id.to_ne_bytes());
    ctl.acked = 0;
    ctl.seqno = 0;
    ctl.seqno0 = 0;

    mv.msgcount = 0;
    while mv.msgcount < MSGS {
        // sem resposta TRIALS vezes seguidas: máquina fora do ar
        if ctl.seqno as c_int - ctl.acked as c_int > TRIALS {
            c::set_errno(libc::EHOSTDOWN);
            return HOSTDOWN;
        }
        ctl.seqno = ctl.seqno.wrapping_add(1);
        op[6..8].copy_from_slice(&ctl.seqno.to_ne_bytes());
        op[2..4].copy_from_slice(&[0, 0]);
        mv.ts1 = c::now(libc::CLOCK_REALTIME);
        let ms = ((mv.ts1.tv_sec % (24 * 60 * 60)) * 1000 + mv.ts1.tv_nsec / 1_000_000) as u32;
        op[8..12].copy_from_slice(&ms.to_be_bytes());
        let ck = in_cksum(&op[..20]);
        op[2..4].copy_from_slice(&ck.to_ne_bytes());
        mv.count = unsafe {
            libc::sendto(
                ctl.sock_raw,
                op.as_ptr() as *const c_void,
                20,
                0,
                &ctl.server as *const _ as *const sockaddr,
                size_of::<sockaddr_in>() as socklen_t,
            )
        } as c_int;
        if mv.count < 0 {
            c::set_errno(libc::EHOSTUNREACH);
            return UNREACHABLE;
        }
        loop {
            match measure_inner_loop(ctl, &mut mv) {
                BREAK => break,
                CONTINUE => continue,
                r => return r,
            }
        }
    }
    ctl.measure_delta = ((mv.min1 - mv.min2) / 2 + PROCESSING_TIME) as c_int;
    GOOD
}

/// cap_set_proc(cap_init()) + setuid(getuid()), sem a libcap.
#[link_section = "nula_frio"]
fn drop_rights() {
    #[repr(C)]
    struct CapHdr {
        version: u32,
        pid: c_int,
    }
    let mut h = CapHdr { version: 0x2008_0522, pid: 0 };
    let d = [0u32; 6];
    if unsafe { libc::syscall(libc::SYS_capset, &mut h as *mut CapHdr, d.as_ptr()) } != 0 {
        cerror!(-1, errno(), csf!("cap_set_proc"));
    }
    if unsafe { libc::setuid(libc::getuid()) } != 0 {
        cerror!(-1, errno(), csf!("setuid"));
    }
}

#[link_section = "nula_frio"]
fn usage(st: c_int) -> ! {
    drop_rights();
    eprintf!(trf!("\nUsage:\n  clockdiff [options] <destination>\n\nOptions:\n                without -o, use icmp timestamp only (see RFC0792, page 16)\n  -o            use IP timestamp and icmp echo\n  -o1           use three-term IP timestamp and icmp echo\n  -T, --time-format <ctime|iso>\n                  specify display time format, ctime is the default\n  -I            alias of --time-format=iso\n  -h, --help    display this help\n  -V, --version print version and exit\n  <destination> DNS name or IP address\n\nFor more details see clockdiff(8).\n"));
    c::exit(st)
}

#[link_section = "nula_frio"]
fn parse_opts(ctl: &mut Run, argc: c_int, argv: *mut *mut c_char) {
    let longopts = [
        LongOpt { name: csf!("time-format"), has_arg: 1, flag: null_mut(), val: b'T' as c_int },
        LongOpt { name: csf!("version"), has_arg: 0, flag: null_mut(), val: b'V' as c_int },
        LongOpt { name: csf!("help"), has_arg: 0, flag: null_mut(), val: b'h' as c_int },
        LongOpt { name: null(), has_arg: 0, flag: null_mut(), val: 0 },
    ];
    loop {
        let ch = unsafe { getopt_long(argc, argv, csf!("o1T:IVh"), longopts.as_ptr(), null_mut()) };
        if ch == -1 {
            break;
        }
        match ch {
            0x6f /* o */ => ctl.ip_opt_len = 4 + 4 * 8,
            0x31 /* 1 */ => ctl.ip_opt_len = 4 + 3 * 8,
            0x54 /* T */ => unsafe {
                if libc::strcmp(c::optarg, csf!("iso")) == 0 {
                    ctl.time_format = Formato::Iso;
                } else if libc::strcmp(c::optarg, csf!("ctime")) == 0 {
                    ctl.time_format = Formato::Ctime;
                } else {
                    cerror!(1, 0, csf!("invalid time-format argument: %s"), c::optarg);
                }
            },
            0x49 /* I */ => ctl.time_format = Formato::Iso,
            0x56 /* V */ => {
                c::print_version(csf!("clockdiff"));
                c::print_config();
                c::exit(0);
            }
            0x68 /* h */ => usage(0),
            _ => {
                printf!(csf!("Try '%s --help' for more information.\n"), unsafe { c::program_invocation_short_name });
                c::exit(1);
            }
        }
    }
}

#[link_section = "nula_frio"]
pub fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let mut ctl = Run {
        interactive: false,
        id: 0,
        sock_raw: 0,
        server: unsafe { zeroed() },
        ip_opt_len: 0,
        measure_delta: 0,
        measure_delta1: 0,
        seqno: 0,
        seqno0: 0,
        acked: 0,
        rtt: 1000,
        min_rtt: 0,
        rtt_sigma: 0,
        hisname: null_mut(),
        time_format: Formato::Ctime,
    };
    c::locale();
    c::atexit_close_stdout();

    parse_opts(&mut ctl, argc, argv);
    let oi = unsafe { c::optind };
    let argc = argc - oi;
    let argv = unsafe { argv.add(oi as usize) };
    if argc != 1 {
        usage(1);
    }

    ctl.sock_raw = unsafe { libc::socket(libc::AF_INET, libc::SOCK_RAW, libc::IPPROTO_ICMP) };
    if ctl.sock_raw < 0 {
        cerror!(1, errno(), csf!("socket"));
    }
    if unsafe { libc::nice(-16) } == -1 {
        cerror!(1, errno(), csf!("nice"));
    }
    drop_rights();

    unsafe {
        if libc::isatty(0) != 0 && libc::isatty(1) != 0 {
            ctl.interactive = true;
        }
    }
    ctl.id = unsafe { libc::getpid() } as u16;

    let mut hints: libc::addrinfo = unsafe { zeroed() };
    hints.ai_family = libc::AF_INET;
    hints.ai_socktype = libc::SOCK_RAW;
    hints.ai_flags = libc::AI_CANONNAME;
    let mut result: *mut libc::addrinfo = null_mut();
    let dest = unsafe { *argv };
    let status = unsafe { libc::getaddrinfo(dest, null(), &hints, &mut result) };
    if status != 0 {
        cerror!(1, 0, csf!("%s: %s"), dest, unsafe { libc::gai_strerror(status) });
    }
    unsafe {
        ctl.hisname = libc::strdup((*result).ai_canonname);
        libc::memcpy(&mut ctl.server as *mut _ as *mut c_void, (*result).ai_addr as *const c_void, size_of::<sockaddr_in>());
        libc::freeaddrinfo(result);
    }

    if unsafe { libc::connect(ctl.sock_raw, &ctl.server as *const _ as *const sockaddr, size_of::<sockaddr_in>() as socklen_t) } == -1 {
        cerror!(1, errno(), csf!("connect"));
    }
    if ctl.ip_opt_len != 0 {
        let mut myaddr: sockaddr_in = unsafe { zeroed() };
        let mut addrlen = size_of::<sockaddr_in>() as socklen_t;
        let n = ctl.ip_opt_len as usize;
        let rspace = unsafe { libc::calloc(n, 1) } as *mut u8;
        if rspace.is_null() {
            cerror!(1, errno(), csf!("allocating %zu bytes failed"), n);
        }
        let r = unsafe { std::slice::from_raw_parts_mut(rspace, n) };
        r[0] = IPOPT_TIMESTAMP;
        r[1] = n as u8;
        r[2] = 5;
        r[3] = IPOPT_TS_PRESPEC;
        if unsafe { libc::getsockname(ctl.sock_raw, &mut myaddr as *mut _ as *mut sockaddr, &mut addrlen) } == -1 {
            cerror!(1, errno(), csf!("getsockname"));
        }
        let me = myaddr.sin_addr.s_addr.to_ne_bytes();
        let him = ctl.server.sin_addr.s_addr.to_ne_bytes();
        r[4..8].copy_from_slice(&me);
        r[12..16].copy_from_slice(&him);
        r[20..24].copy_from_slice(&me);
        if n == 4 + 4 * 8 {
            r[20..24].copy_from_slice(&him);
            r[28..32].copy_from_slice(&me);
        }
        if unsafe { libc::setsockopt(ctl.sock_raw, libc::IPPROTO_IP, IP_OPTIONS, rspace as *const c_void, n as socklen_t) } < 0 {
            cerror!(0, errno(), csf!("IP_OPTIONS (fallback to icmp tstamps)"));
            ctl.ip_opt_len = 0;
        }
        unsafe { libc::free(rspace as *mut c_void) };
    }

    let st = measure(&mut ctl);
    if st < 0 {
        if errno() != 0 {
            cerror!(1, errno(), csf!("measure"));
        }
        cerror!(1, 0, trf!("measure: unknown failure"));
    }
    match st {
        HOSTDOWN => cerror!(1, 0, trf!("%s is down"), ctl.hisname),
        NONSTDTIME => cerror!(1, 0, trf!("%s time transmitted in a non-standard format"), ctl.hisname),
        UNREACHABLE => cerror!(1, 0, trf!("%s is unreachable"), ctl.hisname),
        _ => {}
    }

    let now = unsafe { libc::time(null_mut()) };
    if ctl.interactive {
        let mut s = [0 as c_char; 32];
        let mut tm: libc::tm = unsafe { zeroed() };
        unsafe {
            libc::localtime_r(&now, &mut tm);
            if ctl.time_format == Formato::Iso {
                strftime(s.as_mut_ptr(), s.len(), csf!("%Y-%m-%dT%H:%M:%S%z"), &tm);
            } else {
                strftime(s.as_mut_ptr(), s.len(), csf!("%a %b %e %H:%M:%S %Y"), &tm);
            }
        }
        printf!(
            trf!("\nhost=%s rtt=%ld(%ld)ms/%ldms delta=%dms/%dms %s\n"),
            ctl.hisname,
            ctl.rtt,
            ctl.rtt_sigma,
            ctl.min_rtt,
            ctl.measure_delta,
            ctl.measure_delta1,
            s.as_ptr()
        );
    } else {
        printf!(csf!("%lld %d %d\n"), now as libc::c_longlong, ctl.measure_delta, ctl.measure_delta1);
    }
    c::exit(0)
}
