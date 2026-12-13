//! arping (iputils 20250605) em Rust. GPL-2.0-or-later, como o arping.c original
//! (Alexey Kuznetsov, YOSHIFUJI Hideaki). Mesma lógica, mesmas mensagens e mesmo código de saída.
//! As capacidades (CAP_NET_RAW) são tratadas como no C com libcap, mas com capget/capset direto,
//! sem carregar a libcap.

// Todas as funções e textos daqui ficam nas seções "nula_frio"/"nula_frio_ro" (ver ../frio.ld),
// fora das páginas que o tracepath carrega.
use crate::c::{self, errno};
use crate::{cerror, csf, eprintf, printf, trf};
use libc::{c_char, c_int, c_void, in_addr, sockaddr, sockaddr_in, sockaddr_ll, sockaddr_storage, socklen_t};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

const AX25_P_IP: u16 = 0xcc;
const FINAL_PACKS: c_int = 2;
const ARPHRD_ETHER: u16 = 1;
const ARPHRD_AX25: u16 = 3;
const ARPHRD_NETROM: u16 = 0;
const ARPHRD_FDDI: u16 = 774;
const ETH_P_IP: u16 = 0x0800;
const ETH_P_ARP: u16 = 0x0806;
const ARPOP_REQUEST: u16 = 1;
const ARPOP_REPLY: u16 = 2;
const PACKET_HOST: u8 = 0;
const PACKET_BROADCAST: u8 = 1;
const PACKET_MULTICAST: u8 = 2;
const ARPHDR_LEN: usize = 8;

extern "C" {
    fn inet_aton(cp: *const c_char, inp: *mut in_addr) -> c_int;
    fn inet_ntoa(a: in_addr) -> *mut c_char;
}

struct Device {
    name: *const c_char,
    ifindex: c_int,
    ifa: *mut libc::ifaddrs,
}

struct Run {
    device: Device,
    source: *const c_char,
    ifa0: *mut libc::ifaddrs,
    gsrc: in_addr,
    gdst: in_addr,
    gdst_family: c_int,
    target: *mut c_char,
    count: c_int,
    timeout: c_int,
    interval: u32,
    socketfd: c_int,
    me: sockaddr_storage,
    he: sockaddr_storage,
    last: libc::timespec,
    sent: c_int,
    brd_sent: c_int,
    received: c_int,
    brd_recv: c_int,
    req_recv: c_int,
    cap_raw: bool,
    advert: bool,
    broadcast_only: bool,
    dad: bool,
    quiet: bool,
    quit_on_reply: bool,
    unicasting: bool,
    unsolicited: bool,
}

impl Run {
    #[link_section = "nula_frio"]
    fn me(&self) -> sockaddr_ll {
        unsafe { *(&self.me as *const _ as *const sockaddr_ll) }
    }
    #[link_section = "nula_frio"]
    fn he(&mut self) -> &mut sockaddr_ll {
        unsafe { &mut *(&mut self.he as *mut _ as *mut sockaddr_ll) }
    }
}

// ---- capacidades (o que a libcap faz no C: cap_get_proc/cap_set_proc = capget/capset v3) ----
const CAP_V3: u32 = 0x2008_0522;
const CAP_NET_RAW_BIT: u32 = 1 << 13;

#[repr(C)]
struct CapHdr {
    version: u32,
    pid: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

const CAP_VAZIO: [CapData; 2] = [CapData { effective: 0, permitted: 0, inheritable: 0 }; 2];

#[link_section = "nula_frio"]
fn cap_get() -> Option<[CapData; 2]> {
    let mut h = CapHdr { version: CAP_V3, pid: 0 };
    let mut d = CAP_VAZIO;
    let r = unsafe { libc::syscall(libc::SYS_capget, &mut h as *mut CapHdr, d.as_mut_ptr()) };
    if r < 0 {
        None
    } else {
        Some(d)
    }
}

#[link_section = "nula_frio"]
fn cap_set(d: &[CapData; 2]) -> c_int {
    let mut h = CapHdr { version: CAP_V3, pid: 0 };
    unsafe { libc::syscall(libc::SYS_capset, &mut h as *mut CapHdr, d.as_ptr()) as c_int }
}

#[link_section = "nula_frio"]
fn limit_capabilities(ctl: &mut Run) {
    let d = match cap_get() {
        Some(d) => d,
        None => {
            cerror!(-1, errno(), csf!("cap_get_proc"));
            return;
        }
    };
    ctl.cap_raw = d[0].permitted & CAP_NET_RAW_BIT != 0;
    if ctl.cap_raw {
        let mut n = CAP_VAZIO;
        n[0].permitted = CAP_NET_RAW_BIT;
        if cap_set(&n) < 0 {
            cerror!(0, errno(), csf!("cap_set_proc"));
            if errno() != libc::EPERM {
                c::exit(-1);
            }
        }
    }
    unsafe {
        if libc::prctl(libc::PR_SET_KEEPCAPS, 1 as libc::c_ulong) < 0 {
            cerror!(-1, errno(), csf!("prctl"));
        }
        if libc::setuid(libc::getuid()) < 0 {
            cerror!(-1, errno(), csf!("setuid"));
        }
        if libc::prctl(libc::PR_SET_KEEPCAPS, 0 as libc::c_ulong) < 0 {
            cerror!(-1, errno(), csf!("prctl"));
        }
    }
}

#[link_section = "nula_frio"]
fn modify_capability_raw(ctl: &Run, on: bool) -> c_int {
    if !ctl.cap_raw {
        return if on { -1 } else { 0 };
    }
    let mut d = match cap_get() {
        Some(d) => d,
        None => {
            cerror!(-1, errno(), csf!("cap_get_proc"));
            return 0;
        }
    };
    if on {
        d[0].effective |= CAP_NET_RAW_BIT;
    } else {
        d[0].effective &= !CAP_NET_RAW_BIT;
    }
    if cap_set(&d) < 0 {
        cerror!(-1, errno(), csf!("cap_set_proc"));
    }
    0
}

#[link_section = "nula_frio"]
fn drop_capabilities() {
    if cap_set(&CAP_VAZIO) < 0 {
        cerror!(-1, errno(), csf!("cap_set_proc"));
    }
}

#[link_section = "nula_frio"]
fn sll_len(halen: usize) -> usize {
    let len = 12 + halen; // offsetof(struct sockaddr_ll, sll_addr) + halen
    if len < size_of::<sockaddr_ll>() {
        size_of::<sockaddr_ll>()
    } else {
        len
    }
}

#[link_section = "nula_frio"]
fn usage() -> ! {
    eprintf!(trf!("\nUsage:\n  arping [options] <destination>\n\nOptions:\n  -f            quit on first reply\n  -q            be quiet\n  -b            keep on broadcasting, do not unicast\n  -D            duplicate address detection mode\n  -U            unsolicited ARP mode, update your neighbours\n  -A            ARP answer mode, update your neighbours\n  -V            print version and exit\n  -c <count>    how many packets to send\n  -w <timeout>  how long to wait for a reply\n  -i <interval> set interval between packets (default: 1 second)\n  -I <device>   which ethernet device to use"));
    eprintf!(trf!("\n  -s <source>   source IP address\n  <destination> DNS name or IP address\n\nFor more details see arping(8).\n"));
    c::exit(2)
}

#[link_section = "nula_frio"]
fn send_pack(ctl: &mut Run) -> isize {
    let mut buf = [0u8; 256];
    let me = ctl.me();
    let he = *ctl.he();
    let mut hrd = me.sll_hatype;
    if hrd == ARPHRD_FDDI {
        hrd = ARPHRD_ETHER;
    }
    let pro = if hrd == ARPHRD_AX25 || hrd == ARPHRD_NETROM { AX25_P_IP } else { ETH_P_IP };
    let hln = (me.sll_halen as usize).min(8);
    let op = if ctl.advert { ARPOP_REPLY } else { ARPOP_REQUEST };
    buf[0..2].copy_from_slice(&hrd.to_be_bytes());
    buf[2..4].copy_from_slice(&pro.to_be_bytes());
    buf[4] = me.sll_halen;
    buf[5] = 4;
    buf[6..8].copy_from_slice(&op.to_be_bytes());
    let mut p = ARPHDR_LEN;
    buf[p..p + hln].copy_from_slice(&me.sll_addr[..hln]);
    p += hln;
    buf[p..p + 4].copy_from_slice(&ctl.gsrc.s_addr.to_ne_bytes());
    p += 4;
    if ctl.advert {
        buf[p..p + hln].copy_from_slice(&me.sll_addr[..hln]);
    } else {
        buf[p..p + hln].copy_from_slice(&he.sll_addr[..hln]);
    }
    p += hln;
    buf[p..p + 4].copy_from_slice(&ctl.gdst.s_addr.to_ne_bytes());
    p += 4;

    let now = c::now(libc::CLOCK_MONOTONIC);
    let err = unsafe {
        libc::sendto(
            ctl.socketfd,
            buf.as_ptr() as *const c_void,
            p,
            0,
            &ctl.he as *const _ as *const sockaddr,
            sll_len(hln) as socklen_t,
        )
    };
    if err == p as isize {
        ctl.last = now;
        ctl.sent += 1;
        if !ctl.unicasting {
            ctl.brd_sent += 1;
        }
    }
    err
}

#[link_section = "nula_frio"]
fn finish(ctl: &Run) -> c_int {
    if !ctl.quiet {
        printf!(trf!("Sent %d probes (%d broadcast(s))\n"), ctl.sent, ctl.brd_sent);
        printf!(trf!("Received %d response(s)"), ctl.received);
        if ctl.brd_recv != 0 || ctl.req_recv != 0 {
            printf!(csf!(" ("));
            if ctl.req_recv != 0 {
                printf!(trf!("%d request(s)"), ctl.req_recv);
            }
            if ctl.brd_recv != 0 {
                printf!(trf!("%s%d broadcast(s)"), if ctl.req_recv != 0 { csf!(", ") } else { csf!("") }, ctl.brd_recv);
            }
            printf!(csf!(")"));
        }
        printf!(csf!("\n"));
        c::fflush_stdout();
    }
    if ctl.dad {
        return (ctl.received != 0) as c_int;
    }
    if ctl.unsolicited {
        return 0;
    }
    if ctl.timeout != 0 && ctl.count > 0 && !ctl.quit_on_reply {
        return !(ctl.count <= ctl.received) as c_int;
    }
    (ctl.received == 0) as c_int
}

#[link_section = "nula_frio"]
fn print_hex(p: &[u8]) {
    for (i, b) in p.iter().enumerate() {
        printf!(csf!("%02X"), *b as c_int);
        if i + 1 != p.len() {
            printf!(csf!(":"));
        }
    }
}

#[link_section = "nula_frio"]
fn recv_pack(ctl: &mut Run, buf: &[u8; 4096], len: isize, from: &sockaddr_ll) -> c_int {
    let ts = c::now(libc::CLOCK_MONOTONIC);
    if from.sll_pkttype != PACKET_HOST && from.sll_pkttype != PACKET_BROADCAST && from.sll_pkttype != PACKET_MULTICAST {
        return 0;
    }
    let hrd = u16::from_be_bytes([buf[0], buf[1]]);
    let pro = u16::from_be_bytes([buf[2], buf[3]]);
    let hln = buf[4] as usize;
    let pln = buf[5];
    let op = u16::from_be_bytes([buf[6], buf[7]]);
    if op != ARPOP_REQUEST && op != ARPOP_REPLY {
        return 0;
    }
    if hrd != from.sll_hatype && (from.sll_hatype != ARPHRD_FDDI || hrd != ARPHRD_ETHER) {
        return 0;
    }
    if hrd == ARPHRD_AX25 || hrd == ARPHRD_NETROM {
        if pro != AX25_P_IP {
            return 0;
        }
    } else if pro != ETH_P_IP {
        return 0;
    }
    if pln != 4 {
        return 0;
    }
    let me = ctl.me();
    if hln != me.sll_halen as usize || hln > 8 {
        return 0;
    }
    if len < (ARPHDR_LEN + 2 * (4 + hln)) as isize {
        return 0;
    }
    let p = &buf[ARPHDR_LEN..];
    let rd = |o: usize| in_addr { s_addr: u32::from_ne_bytes([p[o], p[o + 1], p[o + 2], p[o + 3]]) };
    let src_ip = rd(hln);
    let dst_ip = rd(hln + 4 + hln);
    let me_addr = &me.sll_addr[..hln];
    let sha = &p[..hln];
    let tha = &p[hln + 4..hln + 4 + hln];
    if !ctl.dad {
        if src_ip.s_addr != ctl.gdst.s_addr {
            return 0;
        }
        if ctl.gsrc.s_addr != dst_ip.s_addr {
            return 0;
        }
        if tha != me_addr {
            return 0;
        }
    } else {
        if src_ip.s_addr != ctl.gdst.s_addr {
            return 0;
        }
        if sha == me_addr {
            return 0;
        }
        if ctl.gsrc.s_addr != 0 && ctl.gsrc.s_addr != dst_ip.s_addr {
            return 0;
        }
    }
    if !ctl.quiet {
        let mut s_printed = false;
        printf!(csf!("%s "), if from.sll_pkttype == PACKET_HOST { trf!("Unicast") } else { trf!("Broadcast") });
        printf!(trf!("%s from "), if op == ARPOP_REPLY { trf!("reply") } else { trf!("request") });
        printf!(csf!("%s ["), unsafe { inet_ntoa(src_ip) });
        print_hex(sha);
        printf!(csf!("] "));
        if dst_ip.s_addr != ctl.gsrc.s_addr {
            printf!(trf!("for %s "), unsafe { inet_ntoa(dst_ip) });
            s_printed = true;
        }
        if tha != me_addr {
            if !s_printed {
                printf!(trf!("for "));
            }
            printf!(csf!("["));
            print_hex(tha);
            printf!(csf!("]"));
        }
        if ctl.last.tv_sec != 0 {
            let mut usecs: libc::c_long =
                (ts.tv_sec - ctl.last.tv_sec) * 1_000_000 + (ts.tv_nsec - ctl.last.tv_nsec + 500) / 1000;
            let msecs: libc::c_long = (usecs + 500) / 1000;
            usecs -= msecs * 1000 - 500;
            printf!(trf!(" %ld.%03ldms\n"), msecs, usecs);
        } else {
            printf!(trf!(" UNSOLICITED?\n"));
        }
        c::fflush_stdout();
    }
    ctl.received += 1;
    if ctl.timeout != 0 && ctl.received == ctl.count {
        return FINAL_PACKS;
    }
    if from.sll_pkttype != PACKET_HOST {
        ctl.brd_recv += 1;
    }
    if op == ARPOP_REQUEST {
        ctl.req_recv += 1;
    }
    if ctl.quit_on_reply || (ctl.count == 0 && ctl.received == ctl.sent) {
        return FINAL_PACKS;
    }
    if !ctl.broadcast_only {
        let mut a = [0u8; 8];
        a[..hln].copy_from_slice(sha);
        ctl.he().sll_addr[..hln].copy_from_slice(&a[..hln]);
        ctl.unicasting = true;
    }
    1
}

// ---- netlink: em que interface sai a rota pro destino (guess_device) ----
const NLMSG_HDRLEN: usize = 16;
const RTMSG_LEN: usize = 12;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NLMSG_OVERRUN: u16 = 4;
const RTM_NEWROUTE: u16 = 24;
const RTM_GETROUTE: u16 = 26;
const RTA_DST: u16 = 1;
const RTA_OIF: u16 = 4;
const NLM_F_REQUEST: u16 = 1;

#[link_section = "nula_frio"]
fn align4(x: usize) -> usize {
    (x + 3) & !3
}

static mut DEV_NAME: [c_char; libc::IF_NAMESIZE] = [0; libc::IF_NAMESIZE];
static mut NL_SEQ: u32 = 0;

#[link_section = "nula_frio"]
fn rd_u16(b: &[u8], o: usize) -> u16 {
    u16::from_ne_bytes([b[o], b[o + 1]])
}
#[link_section = "nula_frio"]
fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_ne_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// outgoing_device(); `m` é a mensagem inteira (cabeçalho + rtmsg + atributos).
#[link_section = "nula_frio"]
fn outgoing_device(ctl: &mut Run, m: &[u8]) -> c_int {
    if rd_u16(m, 4) != RTM_NEWROUTE {
        cerror!(0, 0, csf!("NETLINK new route message type"));
        return 1;
    }
    let nlmsg_len = rd_u32(m, 0) as usize;
    // RTM_PAYLOAD = nlmsg_len - NLMSG_SPACE(sizeof(struct rtmsg))
    let mut len = nlmsg_len.wrapping_sub(NLMSG_HDRLEN + align4(RTMSG_LEN));
    let mut o = NLMSG_HDRLEN + align4(RTMSG_LEN);
    loop {
        let l16 = len as u16 as usize;
        if !(l16 >= 4 && o + 4 <= m.len()) {
            break;
        }
        let rta_len = rd_u16(m, o) as usize;
        if !(rta_len >= 4 && rta_len <= l16) {
            break;
        }
        if rd_u16(m, o + 2) == RTA_OIF && o + 8 <= m.len() {
            ctl.device.ifindex = rd_u32(m, o + 4) as c_int;
            unsafe {
                let dn = std::ptr::addr_of_mut!(DEV_NAME) as *mut c_char;
                if libc::if_indextoname(ctl.device.ifindex as u32, dn).is_null() {
                    cerror!(0, errno(), csf!("if_indextoname failed"));
                    return 1;
                }
                ctl.device.name = dn;
            }
        }
        len = len.wrapping_sub(align4(rta_len));
        o += align4(rta_len);
    }
    0
}

#[link_section = "nula_frio"]
fn netlink_query(ctl: &mut Run, flags: u16, typ: u16, arg: &[u8]) {
    const BUFFER_SIZE: usize = 4096;
    let mut ret = 1;
    let nh = unsafe { libc::calloc(1, BUFFER_SIZE) } as *mut u8;
    if nh.is_null() {
        cerror!(1, errno(), csf!("allocating %zu bytes failed"), BUFFER_SIZE);
    }
    let buf = unsafe { std::slice::from_raw_parts_mut(nh, BUFFER_SIZE) };
    let seq = unsafe {
        NL_SEQ = NL_SEQ.wrapping_add(1);
        NL_SEQ
    };
    buf[0..4].copy_from_slice(&((NLMSG_HDRLEN + arg.len()) as u32).to_ne_bytes());
    buf[4..6].copy_from_slice(&typ.to_ne_bytes());
    buf[6..8].copy_from_slice(&flags.to_ne_bytes());
    buf[8..12].copy_from_slice(&seq.to_ne_bytes());
    buf[NLMSG_HDRLEN..NLMSG_HDRLEN + arg.len()].copy_from_slice(arg);

    let mut sa: libc::sockaddr_nl = unsafe { zeroed() };
    sa.nl_family = libc::AF_NETLINK as u16;
    let mut iov = libc::iovec { iov_base: nh as *mut c_void, iov_len: BUFFER_SIZE };
    let mut mh: libc::msghdr = unsafe { zeroed() };
    mh.msg_name = &mut sa as *mut _ as *mut c_void;
    mh.msg_namelen = size_of::<libc::sockaddr_nl>() as socklen_t;
    mh.msg_iov = &mut iov;
    mh.msg_iovlen = 1;

    let fd = unsafe { libc::socket(libc::PF_NETLINK, libc::SOCK_RAW, libc::NETLINK_ROUTE) };
    'fail: {
        if fd < 0 {
            cerror!(0, errno(), csf!("NETLINK_ROUTE socket failed"));
            break 'fail;
        }
        if unsafe { libc::sendmsg(fd, &mh, 0) } < 0 {
            cerror!(0, errno(), csf!("NETLINK_ROUTE socket failed"));
            break 'fail;
        }
        let mut msg_len;
        loop {
            msg_len = unsafe { libc::recvmsg(fd, &mut mh, 0) };
            if !(msg_len < 0 && errno() == libc::EINTR) {
                break;
            }
        }
        let mut o = 0usize;
        let mut len = msg_len;
        // NLMSG_OK / NLMSG_NEXT
        while len >= NLMSG_HDRLEN as isize {
            let nl = rd_u32(buf, o) as usize;
            if !(nl >= NLMSG_HDRLEN && nl as isize <= len) || o + nl > BUFFER_SIZE {
                break;
            }
            if rd_u32(buf, o + 8) == seq {
                match rd_u16(buf, o + 4) {
                    NLMSG_ERROR | NLMSG_OVERRUN => {
                        c::set_errno(libc::EIO);
                        cerror!(0, 0, csf!("NETLINK_ROUTE unexpected iov element"));
                        break 'fail;
                    }
                    NLMSG_DONE => ret = 0,
                    _ => {
                        let m = buf[o..o + nl].to_owned();
                        ret = outgoing_device(ctl, &m);
                    }
                }
            }
            len -= align4(nl) as isize;
            o += align4(nl);
        }
    }
    unsafe {
        libc::free(nh as *mut c_void);
        if 0 <= fd {
            libc::close(fd);
        }
    }
    if ret != 0 {
        c::exit(1);
    }
}

#[link_section = "nula_frio"]
fn guess_device(ctl: &mut Run) {
    let addr_len = match ctl.gdst_family {
        libc::AF_INET => 4,
        libc::AF_INET6 => 16,
        _ => {
            cerror!(1, 0, csf!("unknown address family, please, use option -I."));
            unsafe { libc::abort() }
        }
    };
    // struct { struct rtmsg rm; struct rtattr ra; char addr[16]; }
    let mut q = [0u8; RTMSG_LEN + 4 + 16];
    q[0] = ctl.gdst_family as u8;
    q[RTMSG_LEN..RTMSG_LEN + 2].copy_from_slice(&((4 + addr_len) as u16).to_ne_bytes());
    q[RTMSG_LEN + 2..RTMSG_LEN + 4].copy_from_slice(&RTA_DST.to_ne_bytes());
    q[RTMSG_LEN + 4..RTMSG_LEN + 8].copy_from_slice(&ctl.gdst.s_addr.to_ne_bytes());
    let len = align4(RTMSG_LEN) + 4 + addr_len;
    netlink_query(ctl, NLM_F_REQUEST, RTM_GETROUTE, &q[..len]);
}

#[link_section = "nula_frio"]
fn check_ifflags(ctl: &Run, ifflags: u32) -> c_int {
    if ifflags & libc::IFF_UP as u32 == 0 {
        if !ctl.device.name.is_null() {
            if !ctl.quiet {
                printf!(trf!("Interface \"%s\" is down\n"), ctl.device.name);
            }
            c::exit(2);
        }
        return -1;
    }
    if ifflags & (libc::IFF_NOARP | libc::IFF_LOOPBACK) as u32 != 0 {
        if !ctl.device.name.is_null() {
            if !ctl.quiet {
                printf!(trf!("Interface \"%s\" is not ARPable\n"), ctl.device.name);
            }
            c::exit(if ctl.dad { 0 } else { 2 });
        }
        return -1;
    }
    0
}

#[link_section = "nula_frio"]
fn check_device(ctl: &mut Run) -> c_int {
    if unsafe { libc::getifaddrs(&mut ctl.ifa0) } != 0 {
        cerror!(0, errno(), csf!("getifaddrs"));
        return -1;
    }
    let mut n = 0;
    let mut ifa = ctl.ifa0;
    while !ifa.is_null() {
        let i = unsafe { &*ifa };
        let next = i.ifa_next;
        ifa = next;
        if i.ifa_addr.is_null() || unsafe { (*i.ifa_addr).sa_family } as c_int != libc::AF_PACKET {
            continue;
        }
        if !ctl.device.name.is_null() && !i.ifa_name.is_null() && unsafe { libc::strcmp(i.ifa_name, ctl.device.name) } != 0 {
            continue;
        }
        if check_ifflags(ctl, i.ifa_flags) < 0 {
            continue;
        }
        if unsafe { (*(i.ifa_addr as *const sockaddr_ll)).sll_halen } == 0 {
            continue;
        }
        if i.ifa_ifu.is_null() {
            continue;
        }
        ctl.device.ifa = i as *const libc::ifaddrs as *mut libc::ifaddrs;
        let antes = n;
        n += 1;
        if antes != 0 {
            break;
        }
    }
    if n == 1 && !ctl.device.ifa.is_null() {
        let name = unsafe { (*ctl.device.ifa).ifa_name };
        ctl.device.ifindex = unsafe { libc::if_nametoindex(name) } as c_int;
        if ctl.device.ifindex == 0 {
            cerror!(0, errno(), csf!("if_nametoindex"));
            unsafe { libc::freeifaddrs(ctl.ifa0) };
            return -1;
        }
        ctl.device.name = name;
        return 0;
    }
    1
}

#[link_section = "nula_frio"]
fn find_broadcast_address(ctl: &mut Run) {
    let he_halen = (ctl.he().sll_halen as usize).min(8);
    if !ctl.device.ifa.is_null() {
        let sll = unsafe { *((*ctl.device.ifa).ifa_ifu as *const sockaddr_ll) };
        if sll.sll_halen as usize == ctl.he().sll_halen as usize {
            ctl.he().sll_addr[..he_halen].copy_from_slice(&sll.sll_addr[..he_halen]);
            return;
        }
    }
    if !ctl.quiet {
        eprintf!(trf!("WARNING: using default broadcast address.\n"));
    }
    for b in ctl.he().sll_addr[..he_halen].iter_mut() {
        *b = 0xff;
    }
}

#[link_section = "nula_frio"]
fn event_loop(ctl: &mut Run) -> c_int {
    const SIG: usize = 0;
    const TIMER: usize = 1;
    const TIMEOUT: usize = 2;
    let mut exit_loop = false;
    let mut pfds: [libc::pollfd; 4] = unsafe { zeroed() };
    let ev = libc::POLLIN | libc::POLLERR | libc::POLLHUP;
    let mut packet = [0u8; 4096];
    let mut from: sockaddr_storage = unsafe { zeroed() };
    let mut addr_len = size_of::<sockaddr_storage>() as socklen_t;
    let mut total_expires: u64 = 1;

    unsafe {
        let mut mask: libc::sigset_t = zeroed();
        libc::sigemptyset(&mut mask);
        libc::sigaddset(&mut mask, libc::SIGINT);
        libc::sigaddset(&mut mask, libc::SIGQUIT);
        libc::sigaddset(&mut mask, libc::SIGTERM);
        if libc::sigprocmask(libc::SIG_BLOCK, &mask, null_mut()) == -1 {
            cerror!(0, errno(), csf!("sigprocmask failed"));
            return 1;
        }
        let sfd = libc::signalfd(-1, &mask, 0);
        if sfd == -1 {
            cerror!(0, errno(), csf!("signalfd"));
            return 1;
        }
        pfds[SIG] = libc::pollfd { fd: sfd, events: ev, revents: 0 };

        let tfd = libc::timerfd_create(libc::CLOCK_MONOTONIC, 0);
        if tfd == -1 {
            cerror!(0, errno(), csf!("timerfd_create failed"));
            return 1;
        }
        let iv = libc::timespec { tv_sec: ctl.interval as libc::time_t, tv_nsec: 0 };
        let tv = libc::itimerspec { it_interval: iv, it_value: iv };
        if libc::timerfd_settime(tfd, 0, &tv, null_mut()) != 0 {
            cerror!(0, errno(), csf!("timerfd_settime failed"));
            return 1;
        }
        pfds[TIMER] = libc::pollfd { fd: tfd, events: ev, revents: 0 };

        let timeoutfd = libc::timerfd_create(libc::CLOCK_MONOTONIC, 0);
        if timeoutfd == -1 {
            cerror!(0, errno(), csf!("timerfd_create failed"));
            return 1;
        }
        let to = libc::timespec { tv_sec: ctl.timeout as libc::time_t, tv_nsec: 0 };
        let tov = libc::itimerspec { it_interval: to, it_value: to };
        if libc::timerfd_settime(timeoutfd, 0, &tov, null_mut()) != 0 {
            cerror!(0, errno(), csf!("timerfd_settime failed"));
            return 1;
        }
        pfds[TIMEOUT] = libc::pollfd { fd: timeoutfd, events: ev, revents: 0 };
        pfds[3] = libc::pollfd { fd: ctl.socketfd, events: ev, revents: 0 };
        send_pack(ctl);

        while !exit_loop {
            if ctl.sent == ctl.count && ctl.unsolicited {
                exit_loop = true;
                continue;
            }
            let ret = libc::poll(pfds.as_mut_ptr(), 4, -1);
            if ret <= 0 {
                if errno() == libc::EAGAIN {
                    continue;
                }
                if errno() != 0 {
                    cerror!(0, errno(), csf!("poll failed"));
                }
                exit_loop = true;
                continue;
            }
            for i in 0..4 {
                if pfds[i].revents == 0 {
                    continue;
                }
                match i {
                    SIG => {
                        let mut sv: libc::signalfd_siginfo = zeroed();
                        let s = libc::read(sfd, &mut sv as *mut _ as *mut c_void, size_of::<libc::signalfd_siginfo>());
                        if s != size_of::<libc::signalfd_siginfo>() as isize {
                            cerror!(0, errno(), csf!("could not read signalfd"));
                            continue;
                        }
                        let n = sv.ssi_signo as c_int;
                        if n == libc::SIGINT || n == libc::SIGQUIT || n == libc::SIGTERM {
                            exit_loop = true;
                        } else {
                            cerror!(0, errno(), csf!("unexpected signal: %d"), sv.ssi_signo);
                        }
                    }
                    TIMER => {
                        let mut exp: u64 = 0;
                        let s = libc::read(tfd, &mut exp as *mut u64 as *mut c_void, 8);
                        if s != 8 {
                            cerror!(0, errno(), csf!("could not read timerfd"));
                            continue;
                        }
                        total_expires = total_expires.wrapping_add(exp);
                        if 0 < ctl.count && (ctl.count as u64) < total_expires {
                            exit_loop = true;
                            continue;
                        }
                        send_pack(ctl);
                    }
                    TIMEOUT => exit_loop = true,
                    _ => {
                        let s = libc::recvfrom(
                            ctl.socketfd,
                            packet.as_mut_ptr() as *mut c_void,
                            packet.len(),
                            0,
                            &mut from as *mut _ as *mut sockaddr,
                            &mut addr_len,
                        );
                        if s < 0 {
                            cerror!(0, errno(), csf!("recvfrom"));
                            if errno() == libc::ENETDOWN {
                                return 2;
                            }
                            continue;
                        }
                        let f = *(&from as *const _ as *const sockaddr_ll);
                        if recv_pack(ctl, &packet, s, &f) == FINAL_PACKS {
                            exit_loop = true;
                        }
                    }
                }
            }
        }
        libc::close(sfd);
        libc::close(tfd);
        libc::freeifaddrs(ctl.ifa0);
    }
    finish(ctl)
}

#[link_section = "nula_frio"]
pub fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let mut ctl = Run {
        device: Device { name: null(), ifindex: 0, ifa: null_mut() },
        source: null(),
        ifa0: null_mut(),
        gsrc: in_addr { s_addr: 0 },
        gdst: in_addr { s_addr: 0 },
        gdst_family: 0,
        target: null_mut(),
        count: -1,
        timeout: 0,
        interval: 1,
        socketfd: 0,
        me: unsafe { zeroed() },
        he: unsafe { zeroed() },
        last: libc::timespec { tv_sec: 0, tv_nsec: 0 },
        sent: 0,
        brd_sent: 0,
        received: 0,
        brd_recv: 0,
        req_recv: 0,
        cap_raw: false,
        advert: false,
        broadcast_only: false,
        dad: false,
        quiet: false,
        quit_on_reply: false,
        unicasting: false,
        unsolicited: false,
    };

    c::atexit_close_stdout();
    limit_capabilities(&mut ctl);
    c::locale();

    loop {
        let ch = unsafe { libc::getopt(argc, argv, csf!("h?bfDUAqc:w:i:s:I:V")) };
        if ch == -1 {
            break;
        }
        match ch as u8 {
            b'b' => ctl.broadcast_only = true,
            b'D' => {
                ctl.dad = true;
                ctl.quit_on_reply = true;
            }
            b'U' => ctl.unsolicited = true,
            b'A' => {
                ctl.advert = true;
                ctl.unsolicited = true;
            }
            b'q' => ctl.quiet = true,
            b'c' => ctl.count = unsafe { c::strtol_or_err(c::optarg, trf!("invalid argument"), 1, c_int::MAX as libc::c_long) } as c_int,
            b'w' => ctl.timeout = unsafe { c::strtol_or_err(c::optarg, trf!("invalid argument"), 0, c_int::MAX as libc::c_long) } as c_int,
            b'i' => ctl.interval = unsafe { c::strtol_or_err(c::optarg, trf!("invalid argument"), 0, c_int::MAX as libc::c_long) } as u32,
            b'I' => ctl.device.name = unsafe { c::optarg },
            b'f' => ctl.quit_on_reply = true,
            b's' => ctl.source = unsafe { c::optarg },
            b'V' => {
                c::print_version(csf!("arping"));
                c::print_config();
                c::exit(0);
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

    modify_capability_raw(&ctl, true);
    ctl.socketfd = unsafe { libc::socket(libc::PF_PACKET, libc::SOCK_DGRAM, 0) };
    if ctl.socketfd < 0 {
        cerror!(2, errno(), csf!("socket"));
    }
    modify_capability_raw(&ctl, false);

    ctl.target = unsafe { *argv };
    if !ctl.device.name.is_null() && unsafe { *ctl.device.name } == 0 {
        ctl.device.name = null();
    }

    if unsafe { inet_aton(ctl.target, &mut ctl.gdst) } != 1 {
        let mut hints: libc::addrinfo = unsafe { zeroed() };
        hints.ai_family = libc::AF_INET;
        hints.ai_socktype = libc::SOCK_RAW;
        let mut result: *mut libc::addrinfo = null_mut();
        let status = unsafe { libc::getaddrinfo(ctl.target, null(), &hints, &mut result) };
        if status != 0 {
            cerror!(2, 0, csf!("%s: %s"), ctl.target, unsafe { libc::gai_strerror(status) });
        }
        unsafe {
            let r = &*result;
            ctl.gdst = (*(r.ai_addr as *const sockaddr_in)).sin_addr;
            ctl.gdst_family = r.ai_family;
            libc::freeaddrinfo(result);
        }
    } else {
        ctl.gdst_family = libc::AF_INET;
    }

    if ctl.device.name.is_null() {
        guess_device(&mut ctl);
    }
    if check_device(&mut ctl) < 0 {
        c::exit(2);
    }
    if ctl.device.ifindex == 0 {
        if !ctl.device.name.is_null() {
            cerror!(2, 0, trf!("Device %s not available."), ctl.device.name);
        }
        cerror!(0, 0, trf!("Suitable device could not be determined. Please, use option -I."));
    }

    if !ctl.source.is_null() && unsafe { inet_aton(ctl.source, &mut ctl.gsrc) } != 1 {
        cerror!(2, 0, csf!("invalid source %s"), ctl.source);
    }
    if !ctl.dad && ctl.unsolicited && ctl.source.is_null() {
        ctl.gsrc = ctl.gdst;
    }

    if !ctl.dad || !ctl.source.is_null() {
        let mut saddr: sockaddr_in = unsafe { zeroed() };
        let probe_fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
        if probe_fd < 0 {
            cerror!(2, errno(), csf!("socket"));
        }
        if !ctl.device.name.is_null() {
            modify_capability_raw(&ctl, true);
            unsafe {
                if libc::setsockopt(
                    probe_fd,
                    libc::SOL_SOCKET,
                    libc::SO_BINDTODEVICE,
                    ctl.device.name as *const c_void,
                    (libc::strlen(ctl.device.name) + 1) as socklen_t,
                ) == -1
                {
                    cerror!(0, errno(), trf!("WARNING: interface is ignored"));
                }
            }
            modify_capability_raw(&ctl, false);
        }
        saddr.sin_family = libc::AF_INET as u16;
        let sz = size_of::<sockaddr_in>() as socklen_t;
        if !ctl.source.is_null() || ctl.gsrc.s_addr != 0 {
            saddr.sin_addr = ctl.gsrc;
            if unsafe { libc::bind(probe_fd, &saddr as *const _ as *const sockaddr, sz) } == -1 {
                cerror!(2, errno(), csf!("bind"));
            }
        } else if !ctl.dad {
            let on: c_int = 1;
            let mut alen = sz;
            saddr.sin_port = 1025u16.to_be();
            saddr.sin_addr = ctl.gdst;
            if !ctl.unsolicited {
                unsafe {
                    if libc::setsockopt(probe_fd, libc::SOL_SOCKET, libc::SO_DONTROUTE, &on as *const c_int as *const c_void, 4) == -1 {
                        cerror!(0, errno(), trf!("WARNING: setsockopt(SO_DONTROUTE)"));
                    }
                    if libc::connect(probe_fd, &saddr as *const _ as *const sockaddr, sz) == -1 {
                        cerror!(2, errno(), csf!("connect"));
                    }
                    if libc::getsockname(probe_fd, &mut saddr as *mut _ as *mut sockaddr, &mut alen) == -1 {
                        cerror!(2, errno(), csf!("getsockname"));
                    }
                }
            }
            ctl.gsrc = saddr.sin_addr;
        }
        unsafe { libc::close(probe_fd) };
    }

    unsafe {
        let me = &mut *(&mut ctl.me as *mut _ as *mut sockaddr_ll);
        me.sll_family = libc::AF_PACKET as u16;
        me.sll_ifindex = ctl.device.ifindex;
        me.sll_protocol = ETH_P_ARP.to_be();
        if libc::bind(ctl.socketfd, &ctl.me as *const _ as *const sockaddr, size_of::<sockaddr_storage>() as socklen_t) == -1 {
            cerror!(2, errno(), csf!("bind"));
        }
        let mut alen = size_of::<sockaddr_storage>() as socklen_t;
        if libc::getsockname(ctl.socketfd, &mut ctl.me as *mut _ as *mut sockaddr, &mut alen) == -1 {
            cerror!(2, errno(), csf!("getsockname"));
        }
    }
    if ctl.me().sll_halen == 0 {
        if !ctl.quiet {
            printf!(trf!("Interface \"%s\" is not ARPable (no ll address)\n"), ctl.device.name);
        }
        c::exit(if ctl.dad { 0 } else { 2 });
    }

    ctl.he = ctl.me;
    find_broadcast_address(&mut ctl);

    if !ctl.quiet {
        printf!(trf!("ARPING %s "), unsafe { inet_ntoa(ctl.gdst) });
        printf!(trf!("from %s %s\n"), unsafe { inet_ntoa(ctl.gsrc) }, if ctl.device.name.is_null() { csf!("") } else { ctl.device.name });
    }

    if ctl.source.is_null() && ctl.gsrc.s_addr == 0 && !ctl.dad {
        cerror!(2, errno(), trf!("no source address in not-DAD mode"));
    }

    drop_capabilities();
    let r = event_loop(&mut ctl);
    c::exit(r)
}
