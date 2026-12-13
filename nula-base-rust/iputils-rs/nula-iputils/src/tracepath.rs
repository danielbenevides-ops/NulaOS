//! tracepath (iputils 20250605) em Rust. GPL-2.0-or-later, como o tracepath.c original
//! (Alexey Kuznetsov). Mesma lógica, mesmas mensagens e mesmo código de saída.

use crate::c::{self, errno};
use crate::{cerror, cs, printf, tr};
use libc::{c_char, c_int, c_void, sockaddr, sockaddr_in, sockaddr_in6, sockaddr_storage, socklen_t};
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

const MAX_PROBES: c_int = 10;
const MAX_HOPS_DEFAULT: c_int = 30;
const MAX_HOPS_LIMIT: libc::c_long = 255;
const HOST_COLUMN_SIZE: c_int = 52;
const HIS_ARRAY_SIZE: c_int = 64;
const DEFAULT_OVERHEAD_IPV4: c_int = 28;
const DEFAULT_OVERHEAD_IPV6: c_int = 48;
const DEFAULT_MTU_IPV4: c_int = 65535;
const DEFAULT_MTU_IPV6: c_int = 128000;
const DEFAULT_BASEPORT: u16 = 44444;
const ANCILLARY_DATA_LEN: usize = 512;

// constantes do kernel (linux/in.h, in6.h, errqueue.h, icmp.h)
const SOL_IP: c_int = 0;
const SOL_IPV6: c_int = 41;
const IP_TTL: c_int = 2;
const IP_RECVERR: c_int = 11;
const IP_MTU_DISCOVER: c_int = 10;
const IP_RECVTTL: c_int = 12;
const IP_PMTUDISC_PROBE: c_int = 3;
const IPV6_2292HOPLIMIT: c_int = 8;
const IPV6_UNICAST_HOPS: c_int = 16;
const IPV6_MTU_DISCOVER: c_int = 23;
const IPV6_RECVERR: c_int = 25;
const IPV6_HOPLIMIT: c_int = 52;
const IPV6_PMTUDISC_DO: c_int = 2;
const IPV6_PMTUDISC_PROBE: c_int = 3;
const SO_EE_ORIGIN_LOCAL: u8 = 1;
const SO_EE_ORIGIN_ICMP: u8 = 2;
const SO_EE_ORIGIN_ICMP6: u8 = 3;
const ICMP_TIME_EXCEEDED: u8 = 11;
const ICMP_EXC_TTL: u8 = 0;
const ICMPV6_TIME_EXCEED: u8 = 3;
const ICMPV6_EXC_HOPLIMIT: u8 = 0;

#[derive(Clone, Copy)]
struct HHistory {
    hops: c_int,
    sendtime: libc::timespec,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ProbeHdr {
    ttl: u32,
    ts: libc::timespec,
}

#[repr(C)]
struct SockExtendedErr {
    ee_errno: u32,
    ee_origin: u8,
    ee_type: u8,
    ee_code: u8,
    ee_pad: u8,
    ee_info: u32,
    ee_data: u32,
}

struct Run {
    his: [HHistory; HIS_ARRAY_SIZE as usize],
    hisptr: c_int,
    target: sockaddr_storage,
    family: c_int,
    socket_fd: c_int,
    targetlen: socklen_t,
    base_port: u16,
    ttl: u8,
    max_hops: c_int,
    overhead: c_int,
    mtu: c_int,
    pktbuf: *mut u8,
    hops_to: c_int,
    hops_from: c_int,
    no_resolve: bool,
    show_both: bool,
    mapped: bool,
}

fn setsockopt_int(fd: c_int, lvl: c_int, opt: c_int, v: c_int) -> c_int {
    unsafe { libc::setsockopt(fd, lvl, opt, &v as *const c_int as *const c_void, size_of::<c_int>() as socklen_t) }
}

fn data_wait(ctl: &Run) {
    unsafe {
        let mut fds: libc::fd_set = zeroed();
        libc::FD_ZERO(&mut fds);
        if ctl.socket_fd >= 0 && ctl.socket_fd < libc::FD_SETSIZE as c_int {
            libc::FD_SET(ctl.socket_fd, &mut fds);
        }
        let mut tv = libc::timeval { tv_sec: 1, tv_usec: 0 };
        libc::select(ctl.socket_fd + 1, &mut fds, null_mut(), null_mut(), &mut tv);
    }
}

fn print_host(ctl: &Run, a: *const c_char, b: *const c_char) {
    let mut plen = printf!(cs!("%s"), a);
    if ctl.show_both {
        plen += printf!(cs!(" (%s)"), b);
    }
    if plen >= HOST_COLUMN_SIZE {
        plen = HOST_COLUMN_SIZE - 1;
    }
    printf!(cs!("%*s"), HOST_COLUMN_SIZE - plen, cs!(""));
}

fn port_of(fam: c_int, a: &sockaddr_storage) -> c_int {
    unsafe {
        match fam {
            libc::AF_INET6 => u16::from_be((*(a as *const _ as *const sockaddr_in6)).sin6_port) as c_int,
            libc::AF_INET => u16::from_be((*(a as *const _ as *const sockaddr_in)).sin_port) as c_int,
            _ => 0,
        }
    }
}

#[inline(never)]
fn recverr(ctl: &mut Run) -> c_int {
    let mut progress: c_int = -1;
    let mut hnamebuf = [0 as c_char; libc::NI_MAXHOST as usize];
    loop {
        // restart:
        let mut rcvbuf: ProbeHdr = unsafe { zeroed() };
        unsafe { libc::memset(&mut rcvbuf as *mut _ as *mut c_void, -1, size_of::<ProbeHdr>()) };
        let mut cbuf = [0u8; ANCILLARY_DATA_LEN];
        let mut addr: sockaddr_storage = unsafe { zeroed() };
        let mut iov = libc::iovec { iov_base: &mut rcvbuf as *mut _ as *mut c_void, iov_len: size_of::<ProbeHdr>() };
        let mut msg: libc::msghdr = unsafe { zeroed() };
        msg.msg_name = &mut addr as *mut _ as *mut c_void;
        msg.msg_namelen = size_of::<sockaddr_storage>() as socklen_t;
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut c_void;
        msg.msg_controllen = ANCILLARY_DATA_LEN;

        let ts = c::now(libc::CLOCK_MONOTONIC);
        let recv_size = unsafe { libc::recvmsg(ctl.socket_fd, &mut msg, libc::MSG_ERRQUEUE) };
        if recv_size < 0 {
            if errno() == libc::EAGAIN {
                return progress;
            }
            continue;
        }

        progress = ctl.mtu;
        let mut rethops: c_int = -1;
        let mut sndhops: c_int = -1;
        let mut e: *const SockExtendedErr = std::ptr::null();
        let mut retts: Option<libc::timespec> = None;
        let mut broken_router = false;

        let slot = port_of(ctl.family, &addr) - ctl.base_port as c_int;
        if slot >= 0 && slot < HIS_ARRAY_SIZE - 1 && ctl.his[slot as usize].hops != 0 {
            sndhops = ctl.his[slot as usize].hops;
            retts = Some(ctl.his[slot as usize].sendtime);
            ctl.his[slot as usize].hops = 0;
        }
        if recv_size as usize == size_of::<ProbeHdr>() {
            if rcvbuf.ttl == 0 || (rcvbuf.ts.tv_sec == 0 && rcvbuf.ts.tv_nsec == 0) {
                broken_router = true;
            } else {
                sndhops = rcvbuf.ttl as c_int;
                retts = Some(rcvbuf.ts);
            }
        }

        unsafe {
            let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
            while !cmsg.is_null() {
                let lvl = (*cmsg).cmsg_level;
                let typ = (*cmsg).cmsg_type;
                let data = libc::CMSG_DATA(cmsg);
                if lvl == SOL_IPV6 {
                    match typ {
                        IPV6_RECVERR => e = data as *const SockExtendedErr,
                        IPV6_HOPLIMIT | IPV6_2292HOPLIMIT => {
                            rethops = std::ptr::read_unaligned(data as *const c_int);
                        }
                        _ => {
                            printf!(tr!("cmsg6:%d\n "), typ);
                        }
                    }
                } else if lvl == SOL_IP {
                    match typ {
                        IP_RECVERR => e = data as *const SockExtendedErr,
                        IP_TTL => rethops = *data as c_int,
                        _ => {
                            printf!(tr!("cmsg4:%d\n "), typ);
                        }
                    }
                }
                cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
            }
        }
        if e.is_null() {
            printf!(tr!("no info\n"));
            return 0;
        }
        let ee: SockExtendedErr = unsafe { std::ptr::read_unaligned(e) };
        if ee.ee_origin == SO_EE_ORIGIN_LOCAL {
            printf!(cs!("%2d?: %-32s "), ctl.ttl as c_int, tr!("[LOCALHOST]"));
        } else if ee.ee_origin == SO_EE_ORIGIN_ICMP6 || ee.ee_origin == SO_EE_ORIGIN_ICMP {
            let mut abuf = [0 as c_char; libc::NI_MAXHOST as usize];
            let sa = unsafe { e.add(1) } as *const sockaddr;
            if sndhops > 0 {
                printf!(cs!("%2d:  "), sndhops);
            } else {
                printf!(cs!("%2d?: "), ctl.ttl as c_int);
            }
            let fam = unsafe { std::ptr::read_unaligned(sa as *const libc::sa_family_t) } as c_int;
            let salen = match fam {
                libc::AF_INET6 => size_of::<sockaddr_in6>(),
                libc::AF_INET => size_of::<sockaddr_in>(),
                _ => 0,
            } as socklen_t;
            unsafe {
                if ctl.no_resolve || ctl.show_both {
                    if libc::getnameinfo(sa, salen, abuf.as_mut_ptr(), abuf.len() as socklen_t, null_mut(), 0, libc::NI_NUMERICHOST) != 0 {
                        libc::strcpy(abuf.as_mut_ptr(), cs!("???"));
                    }
                } else {
                    abuf[0] = 0;
                }
                if !ctl.no_resolve || ctl.show_both {
                    c::fflush_stdout();
                    if libc::getnameinfo(sa, salen, hnamebuf.as_mut_ptr(), hnamebuf.len() as socklen_t, null_mut(), 0, 0) != 0 {
                        libc::strcpy(hnamebuf.as_mut_ptr(), cs!("???"));
                    }
                } else {
                    hnamebuf[0] = 0;
                }
            }
            if ctl.no_resolve {
                print_host(ctl, abuf.as_ptr(), hnamebuf.as_ptr());
            } else {
                print_host(ctl, hnamebuf.as_ptr(), abuf.as_ptr());
            }
        }

        if let Some(rt) = retts {
            let res = c::timespecsub(&ts, &rt);
            printf!(
                tr!("%3lld.%03ldms "),
                (res.tv_sec as libc::c_longlong) * 1000 + (res.tv_nsec / 1_000_000) as libc::c_longlong,
                (res.tv_nsec % 1_000_000) / 1000
            );
            if broken_router {
                printf!(tr!("(This broken router returned corrupted payload) "));
            }
        }

        if rethops <= 64 {
            rethops = 65 - rethops;
        } else if rethops <= 128 {
            rethops = 129 - rethops;
        } else {
            rethops = 256 - rethops;
        }

        match ee.ee_errno as c_int {
            libc::ETIMEDOUT => {
                printf!(cs!("\n"));
            }
            libc::EMSGSIZE => {
                printf!(tr!("pmtu %d\n"), ee.ee_info as c_int);
                ctl.mtu = ee.ee_info as c_int;
                progress = ctl.mtu;
            }
            libc::ECONNREFUSED => {
                printf!(tr!("reached\n"));
                ctl.hops_to = if sndhops < 0 { ctl.ttl as c_int } else { sndhops };
                ctl.hops_from = rethops;
                return 0;
            }
            libc::EPROTO => {
                printf!(cs!("!P\n"));
                return 0;
            }
            libc::EHOSTUNREACH => {
                if (ee.ee_origin == SO_EE_ORIGIN_ICMP && ee.ee_type == ICMP_TIME_EXCEEDED && ee.ee_code == ICMP_EXC_TTL)
                    || (ee.ee_origin == SO_EE_ORIGIN_ICMP6 && ee.ee_type == ICMPV6_TIME_EXCEED && ee.ee_code == ICMPV6_EXC_HOPLIMIT)
                {
                    if rethops >= 0 && ((sndhops >= 0 && rethops != sndhops) || (sndhops < 0 && rethops != ctl.ttl as c_int)) {
                        printf!(tr!("asymm %2d "), rethops);
                    }
                    printf!(cs!("\n"));
                } else {
                    printf!(cs!("!H\n"));
                    return 0;
                }
            }
            libc::ENETUNREACH => {
                printf!(cs!("!N\n"));
                return 0;
            }
            libc::EACCES => {
                printf!(cs!("!A\n"));
                return 0;
            }
            _ => {
                printf!(cs!("\n"));
                cerror!(0, ee.ee_errno, tr!("NET ERROR"));
                return 0;
            }
        }
        // goto restart
    }
}

#[inline(never)]
fn probe_ttl(ctl: &mut Run) -> c_int {
    let hdr = ctl.pktbuf as *mut ProbeHdr;
    unsafe { libc::memset(ctl.pktbuf as *mut c_void, 0, ctl.mtu as usize) };
    'restart: loop {
        let mut i = 0;
        while i < MAX_PROBES {
            unsafe {
                (*hdr).ttl = ctl.ttl as u32;
                let porta = (ctl.base_port as c_int + ctl.hisptr) as u16;
                match ctl.family {
                    libc::AF_INET6 => (*(&mut ctl.target as *mut _ as *mut sockaddr_in6)).sin6_port = porta.to_be(),
                    libc::AF_INET => (*(&mut ctl.target as *mut _ as *mut sockaddr_in)).sin_port = porta.to_be(),
                    _ => {}
                }
                libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut (*hdr).ts);
                let h = ctl.hisptr as usize;
                ctl.his[h].hops = ctl.ttl as c_int;
                ctl.his[h].sendtime = (*hdr).ts;
                if libc::sendto(
                    ctl.socket_fd,
                    ctl.pktbuf as *const c_void,
                    (ctl.mtu - ctl.overhead) as usize,
                    0,
                    &ctl.target as *const _ as *const sockaddr,
                    ctl.targetlen,
                ) > 0
                {
                    break;
                }
            }
            let res = recverr(ctl);
            ctl.his[ctl.hisptr as usize].hops = 0;
            if res == 0 {
                return 0;
            }
            if res > 0 {
                continue 'restart;
            }
            i += 1;
        }
        ctl.hisptr = (ctl.hisptr + 1) & (HIS_ARRAY_SIZE - 1);

        if i < MAX_PROBES {
            data_wait(ctl);
            if unsafe { libc::recv(ctl.socket_fd, ctl.pktbuf as *mut c_void, ctl.mtu as usize, libc::MSG_DONTWAIT) } > 0 {
                printf!(tr!("%2d?: reply received 8)\n"), ctl.ttl as c_int);
                return 0;
            }
            return recverr(ctl);
        }

        printf!(tr!("%2d:  send failed\n"), ctl.ttl as c_int);
        return 0;
    }
}

fn usage() -> ! {
    {
        crate::eprintf!(
            tr!("\nUsage\n  tracepath [options] <destination>\n\nOptions:\n  -4             use IPv4\n  -6             use IPv6\n  -b             print both name and IP\n  -l <length>    use packet <length>\n  -m <hops>      use maximum <hops>\n  -n             no reverse DNS name resolution\n  -p <port>      use destination <port>\n  -V             print version and exit\n  <destination>  DNS name or IP address\n\nFor more details see tracepath(8).\n"),
        );
    }
    c::exit(-1)
}

pub fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let mut ctl = Run {
        his: [HHistory { hops: 0, sendtime: libc::timespec { tv_sec: 0, tv_nsec: 0 } }; HIS_ARRAY_SIZE as usize],
        hisptr: 0,
        target: unsafe { zeroed() },
        family: 0,
        socket_fd: 0,
        targetlen: 0,
        base_port: 0,
        ttl: 0,
        max_hops: MAX_HOPS_DEFAULT,
        overhead: 0,
        mtu: 0,
        pktbuf: null_mut(),
        hops_to: -1,
        hops_from: -1,
        no_resolve: false,
        show_both: false,
        mapped: false,
    };
    let mut hints: libc::addrinfo = unsafe { zeroed() };
    hints.ai_family = libc::AF_UNSPEC;
    hints.ai_socktype = libc::SOCK_DGRAM;
    hints.ai_protocol = libc::IPPROTO_UDP;

    c::atexit_close_stdout();
    c::locale();

    // tracepath4 / tracepath6
    unsafe {
        let a0 = *argv;
        let n = libc::strlen(a0);
        if n > 0 {
            match *a0.add(n - 1) as u8 {
                b'4' => hints.ai_family = libc::AF_INET,
                b'6' => hints.ai_family = libc::AF_INET6,
                _ => {}
            }
        }
    }

    loop {
        let ch = unsafe { libc::getopt(argc, argv, cs!("46nbh?l:m:p:V")) };
        if ch == -1 {
            break;
        }
        match ch as u8 {
            b'4' => {
                if hints.ai_family == libc::AF_INET6 {
                    cerror!(2, 0, tr!("Only one -4 or -6 option may be specified"));
                }
                hints.ai_family = libc::AF_INET;
            }
            b'6' => {
                if hints.ai_family == libc::AF_INET {
                    cerror!(2, 0, tr!("Only one -4 or -6 option may be specified"));
                }
                hints.ai_family = libc::AF_INET6;
            }
            b'n' => ctl.no_resolve = true,
            b'b' => ctl.show_both = true,
            b'l' => ctl.mtu = unsafe { c::strtol_or_err(c::optarg, tr!("invalid argument"), 0, c_int::MAX as libc::c_long) } as c_int,
            b'm' => ctl.max_hops = unsafe { c::strtol_or_err(c::optarg, tr!("invalid argument"), 0, MAX_HOPS_LIMIT) } as c_int,
            b'p' => ctl.base_port = unsafe { c::strtol_or_err(c::optarg, tr!("invalid argument"), 0, u16::MAX as libc::c_long) } as u16,
            b'V' => {
                c::print_version(cs!("tracepath"));
                c::print_config();
                return 0;
            }
            _ => usage(),
        }
    }

    let oi = unsafe { c::optind };
    let argc = argc - oi;
    let argv = unsafe { argv.add(oi as usize) };
    if argc != 1 {
        usage();
    }
    let dest = unsafe { *argv };

    // compatibilidade: destino/porta
    if ctl.base_port == 0 {
        unsafe {
            let p = libc::strchr(dest, b'/' as c_int);
            if !p.is_null() {
                *p = 0;
                ctl.base_port = c::strtol_or_err(p.add(1), tr!("invalid argument"), 0, u16::MAX as libc::c_long) as u16;
            } else {
                ctl.base_port = DEFAULT_BASEPORT;
            }
        }
    }
    let mut pbuf = [0 as c_char; 32];
    unsafe { c::__sprintf_chk(pbuf.as_mut_ptr(), 1, pbuf.len(), cs!("%u"), ctl.base_port as libc::c_uint) };

    let mut result: *mut libc::addrinfo = null_mut();
    let status = unsafe { libc::getaddrinfo(dest, pbuf.as_ptr(), &hints, &mut result) };
    if status != 0 || result.is_null() {
        cerror!(1, 0, cs!("%s: %s"), dest, unsafe { libc::gai_strerror(status) });
        unsafe { libc::abort() };
    }

    let mut ai = result;
    while !ai.is_null() {
        let a = unsafe { &*ai };
        if a.ai_family != libc::AF_INET6 && a.ai_family != libc::AF_INET {
            ai = a.ai_next;
            continue;
        }
        ctl.socket_fd = unsafe { libc::socket(a.ai_family, a.ai_socktype, a.ai_protocol) };
        if ctl.socket_fd < 0 {
            ai = a.ai_next;
            continue;
        }
        unsafe { libc::memcpy(&mut ctl.target as *mut _ as *mut c_void, a.ai_addr as *const c_void, a.ai_addrlen as usize) };
        ctl.targetlen = a.ai_addrlen;
        break;
    }
    if ctl.socket_fd < 0 {
        cerror!(1, errno(), cs!("socket/connect"));
    }
    if ai.is_null() {
        // o C seguiria com ai NULL (não acontece: getaddrinfo só devolve IPv4/IPv6 aqui)
        unsafe { libc::abort() };
    }
    ctl.family = unsafe { (*ai).ai_family };

    let mut v4 = ctl.family == libc::AF_INET;
    if ctl.family == libc::AF_INET6 {
        ctl.overhead = DEFAULT_OVERHEAD_IPV6;
        if ctl.mtu == 0 {
            ctl.mtu = DEFAULT_MTU_IPV6;
        }
        if ctl.mtu <= ctl.overhead {
            pktlen_error(&ctl);
        }
        if setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_MTU_DISCOVER, IPV6_PMTUDISC_PROBE) != 0
            && setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_MTU_DISCOVER, IPV6_PMTUDISC_DO) != 0
        {
            cerror!(1, errno(), cs!("IPV6_MTU_DISCOVER"));
        }
        if setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_RECVERR, 1) != 0 {
            cerror!(1, errno(), cs!("IPV6_RECVERR"));
        }
        if setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_HOPLIMIT, 1) != 0
            && setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_2292HOPLIMIT, 1) != 0
        {
            cerror!(1, errno(), cs!("IPV6_HOPLIMIT"));
        }
        let a6 = unsafe { &*(&ctl.target as *const _ as *const sockaddr_in6) }.sin6_addr.s6_addr;
        if a6[..10].iter().all(|&b| b == 0) && a6[10] == 0xff && a6[11] == 0xff {
            ctl.mapped = true;
            v4 = true;
        }
    }
    if v4 {
        ctl.overhead = DEFAULT_OVERHEAD_IPV4;
        if ctl.mtu == 0 {
            ctl.mtu = DEFAULT_MTU_IPV4;
        }
        if ctl.mtu <= ctl.overhead {
            pktlen_error(&ctl);
        }
        if setsockopt_int(ctl.socket_fd, SOL_IP, IP_MTU_DISCOVER, IP_PMTUDISC_PROBE) != 0 {
            cerror!(1, errno(), cs!("IP_MTU_DISCOVER"));
        }
        if setsockopt_int(ctl.socket_fd, SOL_IP, IP_RECVERR, 1) != 0 {
            cerror!(1, errno(), cs!("IP_RECVERR"));
        }
        if setsockopt_int(ctl.socket_fd, SOL_IP, IP_RECVTTL, 1) != 0 {
            cerror!(1, errno(), cs!("IP_RECVTTL"));
        }
    }

    ctl.pktbuf = unsafe { libc::malloc(ctl.mtu as usize) } as *mut u8;
    if ctl.pktbuf.is_null() {
        cerror!(1, errno(), cs!("malloc"));
    }

    let mut done = false;
    ctl.ttl = 1;
    while ctl.ttl as c_int <= ctl.max_hops {
        let mut res: c_int = -1;
        let on = ctl.ttl as c_int;
        if ctl.family == libc::AF_INET6 {
            if setsockopt_int(ctl.socket_fd, SOL_IPV6, IPV6_UNICAST_HOPS, on) != 0 {
                cerror!(1, errno(), cs!("IPV6_UNICAST_HOPS"));
            }
        }
        if ctl.family == libc::AF_INET || ctl.mapped {
            if setsockopt_int(ctl.socket_fd, SOL_IP, IP_TTL, on) != 0 {
                cerror!(1, errno(), cs!("IP_TTL"));
            }
        }
        'restart: loop {
            let mut i = 0;
            while i < 3 {
                let old_mtu = ctl.mtu;
                res = probe_ttl(&mut ctl);
                if ctl.mtu != old_mtu {
                    continue 'restart;
                }
                if res == 0 {
                    done = true;
                    break 'restart;
                }
                if res > 0 {
                    break;
                }
                i += 1;
            }
            break;
        }
        if done {
            break;
        }
        if res < 0 {
            printf!(tr!("%2d:  no reply\n"), ctl.ttl as c_int);
        }
        ctl.ttl = ctl.ttl.wrapping_add(1);
    }
    if !done {
        printf!(cs!("     Too many hops: pmtu %d\n"), ctl.mtu);
    }

    unsafe { libc::freeaddrinfo(result) };
    printf!(tr!("     Resume: pmtu %d "), ctl.mtu);
    if ctl.hops_to >= 0 {
        printf!(tr!("hops %d "), ctl.hops_to);
    }
    if ctl.hops_from >= 0 {
        printf!(tr!("back %d "), ctl.hops_from);
    }
    printf!(cs!("\n"));
    c::exit(0)
}

fn pktlen_error(ctl: &Run) -> ! {
    cerror!(1, 0, tr!("pktlen must be within: %d < value <= %d"), ctl.overhead, c_int::MAX);
    c::exit(1)
}
