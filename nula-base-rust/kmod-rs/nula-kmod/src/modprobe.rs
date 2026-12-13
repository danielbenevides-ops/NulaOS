//! modprobe (tools/modprobe.c), só nos modos que NÃO carregam nem descarregam nada:
//!   -c/--showconfig, --show-modversions, --show-exports, -R/--resolve-alias,
//!   -D/--show-depends, -n/--dry-run (com ou sem -v, com -a, -b, -i, --first-time...)
//!   e -r -n (remoção só de mentira).
//! Todo o resto (carregar ou remover de verdade, --syslog, -vv ou mais, que mostra endereços de
//! memória nas mensagens da libkmod) é repassado ao kmod em C com os mesmos argumentos.

use crate::base::*;
use crate::ctx::{Ctx, ModId};
use crate::elf::{Elf, ModVersion};
use crate::getopt::{Ev, Getopt, Has, LongOpt};

const SHORT: &[u8] = b"arw:RibfDcnC:d:S:sqvVh";
const DEFAULT_VERBOSE: i32 = LOG_WARNING;

const L_VERMAGIC: i32 = 1;
const L_MODVERSION: i32 = 2;
const L_FIRST: i32 = 3;
const L_MODVERSIONS: i32 = 4;
const L_HOLDERS: i32 = 5;
const L_EXPORTS: i32 = 6;

const fn o(name: &'static str, has: Has, val: i32) -> LongOpt {
    LongOpt { name, has, val }
}

static LONG: &[LongOpt] = &[
    o("all", Has::No, b'a' as i32),
    o("remove", Has::No, b'r' as i32),
    o("remove-dependencies", Has::No, L_HOLDERS),
    o("remove-holders", Has::No, L_HOLDERS),
    o("wait", Has::Req, b'w' as i32),
    o("resolve-alias", Has::No, b'R' as i32),
    o("first-time", Has::No, L_FIRST),
    o("ignore-install", Has::No, b'i' as i32),
    o("ignore-remove", Has::No, b'i' as i32),
    o("use-blacklist", Has::No, b'b' as i32),
    o("force", Has::No, b'f' as i32),
    o("force-modversion", Has::No, L_MODVERSION),
    o("force-vermagic", Has::No, L_VERMAGIC),
    o("show-depends", Has::No, b'D' as i32),
    o("showconfig", Has::No, b'c' as i32),
    o("show-config", Has::No, b'c' as i32),
    o("show-modversions", Has::No, L_MODVERSIONS),
    o("dump-modversions", Has::No, L_MODVERSIONS),
    o("show-exports", Has::No, L_EXPORTS),
    o("dry-run", Has::No, b'n' as i32),
    o("show", Has::No, b'n' as i32),
    o("config", Has::Req, b'C' as i32),
    o("dirname", Has::Req, b'd' as i32),
    o("set-version", Has::Req, b'S' as i32),
    o("syslog", Has::No, b's' as i32),
    o("quiet", Has::No, b'q' as i32),
    o("verbose", Has::No, b'v' as i32),
    o("version", Has::No, b'V' as i32),
    o("help", Has::No, b'h' as i32),
];

// bandeiras de kmod_module_probe_insert_module() que importam aqui
const PROBE_IGNORE_COMMAND: u32 = 0x00004;
const PROBE_IGNORE_LOADED: u32 = 0x00008;
const PROBE_FAIL_ON_LOADED: u32 = 0x00020;
const PROBE_APPLY_BLACKLIST: u32 = 0x40000;
const PROBE_APPLY_BLACKLIST_ALIAS_ONLY: u32 = 0x80000;

const RMMOD_FLAG_REMOVE_HOLDERS: i32 = 0x1;
const RMMOD_FLAG_IGNORE_BUILTIN: i32 = 0x2;

const EBUSY: i32 = libc::EBUSY;

fn help() {
    let p = String::from_utf8_lossy(&prog()).into_owned();
    let mut s = String::new();
    s.push_str("Usage:\n");
    s.push_str(&format!("\t{p} [options] [-i] [-b] modulename\n"));
    s.push_str(&format!("\t{p} [options] -a [-i] [-b] modulename [modulename...]\n"));
    s.push_str(&format!("\t{p} [options] -r [-i] modulename\n"));
    s.push_str(&format!("\t{p} [options] -r -a [-i] modulename [modulename...]\n"));
    s.push_str(&format!("\t{p} [options] -c\n"));
    s.push_str(&format!("\t{p} [options] --dump-modversions filename\n"));
    // kmod 34: "--wait=<MSEC>"
    let texto = concat!(
        "Management Options:\n",
        "\t-a, --all                   Consider every non-argument to\n",
        "\t                            be a module name to be inserted\n",
        "\t                            or removed (-r)\n",
        "\t-r, --remove                Remove modules instead of inserting\n",
        "\t    --remove-dependencies   Deprecated: use --remove-holders\n",
        "\t    --remove-holders        Also remove module holders (use together with -r)\n",
        "\t-w, --wait <MSEC>           When removing a module, wait up to MSEC for\n",
        "\t                            module's refcount to become 0 so it can be\n",
        "\t                            removed (use together with -r)\n",
        "\t    --first-time            Fail if module already inserted or removed\n",
        "\t-i, --ignore-install        Ignore install commands\n",
        "\t-i, --ignore-remove         Ignore remove commands\n",
        "\t-b, --use-blacklist         Apply blacklist to resolved alias.\n",
        "\t-f, --force                 Force module insertion or removal.\n",
        "\t                            implies --force-modversions and\n",
        "\t                            --force-vermagic\n",
        "\t    --force-modversion      Ignore module's version\n",
        "\t    --force-vermagic        Ignore module's version magic\n",
        "\n",
        "Query Options:\n",
        "\t-R, --resolve-alias         Only lookup and print alias and exit\n",
        "\t-D, --show-depends          Only print module dependencies and exit\n",
        "\t-c, --showconfig            Print out known configuration and exit\n",
        "\t-c, --show-config           Same as --showconfig\n",
        "\t    --show-modversions      Dump module symbol version and exit\n",
        "\t    --dump-modversions      Same as --show-modversions\n",
        "\t    --show-exports          Only print module exported symbol versions and exit\n",
        "\n",
        "General Options:\n",
        "\t-n, --dry-run               Do not execute operations, just print out\n",
        "\t-n, --show                  Same as --dry-run\n",
        "\t-C, --config=FILE           Use FILE instead of default search paths\n",
        "\t-d, --dirname=DIR           Use DIR as filesystem root for /lib/modules\n",
        "\t-S, --set-version=VERSION   Use VERSION instead of `uname -r`\n",
        "\t-s, --syslog                print to syslog, not stderr\n",
        "\t-q, --quiet                 disable messages\n",
        "\t-v, --verbose               enables more messages\n",
        "\t-V, --version               show version\n",
        "\t-h, --help                  show this help\n",
    );
    if cfg!(feature = "kmod34") {
        s.push_str(&texto.replace("--wait <MSEC> ", "--wait=<MSEC> "));
    } else {
        s.push_str(texto);
    };
    outs(&s);
}

/// prepend_options_from_env(): põe as palavras de $MODPROBE_OPTIONS logo depois de argv[0].
/// Copia o C ao pé da letra, inclusive as aspas e as palavras vazias de espaços repetidos.
fn prepend_options_from_env(args: &[&[u8]]) -> Vec<Vec<u8>> {
    use std::os::unix::ffi::OsStringExt;
    let env = match std::env::var_os("MODPROBE_OPTIONS") {
        None => return args.iter().map(|a| a.to_vec()).collect(),
        Some(e) => e.into_vec(),
    };
    let mut buf = env.clone();
    buf.push(0);
    let mut str_end = env.len();
    let mut starts: Vec<usize> = Vec::new();
    let mut quote: Option<usize> = None;
    let mut st = 0usize;
    let mut s = 0usize;
    while buf[s] != 0 {
        match quote {
            None => {
                if buf[s] == b' ' {
                    starts.push(st);
                    buf[s] = 0;
                    st = s + 1;
                } else if buf[s] == b'"' || buf[s] == b'\'' {
                    quote = Some(s);
                }
            }
            Some(q) => {
                if buf[s] == buf[q] {
                    if q == st {
                        starts.push(st + 1);
                        buf[s] = 0;
                        st = s + 1;
                    } else {
                        for it in q..s - 1 {
                            buf[it] = buf[it + 1];
                        }
                        for it in s - 1..str_end - 2 {
                            buf[it] = buf[it + 2];
                        }
                        str_end -= 2;
                        buf[str_end] = 0;
                        s -= 2;
                    }
                    quote = None;
                }
            }
        }
        s += 1;
    }
    if st < s {
        starts.push(st);
    }
    let mut v = vec![args[0].to_vec()];
    for i in starts {
        v.push(cstr(&buf[i..]).to_vec());
    }
    v.extend(args[1..].iter().map(|a| a.to_vec()));
    v
}

/// options_from_array(): junta "param=valor" da linha de comando; valor com espaço ganha aspas.
fn options_from_array(args: &[&[u8]]) -> Option<Vec<u8>> {
    let mut opts: Option<Vec<u8>> = None;
    for a in &args[1..] {
        let a = cstr(a);
        let v = opts.get_or_insert_with(Vec::new);
        if !v.is_empty() {
            v.push(b' ');
        }
        let mut quote = None;
        if let Some(k) = a.iter().position(|&c| c == b'=') {
            let val = &a[k + 1..];
            if val.first() != Some(&b'"') && val.first() != Some(&b'\'') && val.contains(&b' ') {
                quote = Some(k + 1);
            }
        }
        match quote {
            None => v.extend_from_slice(a),
            Some(k) => {
                v.extend_from_slice(&a[..k]);
                v.push(b'"');
                v.extend_from_slice(&a[k..]);
                v.push(b'"');
            }
        }
    }
    opts
}

/// module_options_concat()
fn options_concat(opt: Option<&[u8]>, xopt: Option<&[u8]>) -> Vec<u8> {
    let ol = opt.map_or(0, |o| o.len());
    let xl = xopt.map_or(0, |o| o.len());
    let mut r = Vec::new();
    if ol == 0 && xl == 0 {
        return r;
    }
    if let Some(o) = opt {
        r.extend_from_slice(o);
        r.push(b' ');
    }
    if let Some(x) = xopt {
        r.extend_from_slice(x);
    }
    r
}

struct Mp {
    log_priority: i32,
    verbose: i32,
    do_show: bool,
    dry_run: bool,
    ignore_loaded: bool,
    lookup_only: bool,
    first_time: bool,
    ignore_commands: bool,
    use_blacklist: bool,
    remove_holders: bool,
    wait_msec: u64,
}

impl Mp {
    /// LOG(): FATAL (sai) normalmente; com -a vira WARNING e segue.
    fn log(&self, msg: &[u8]) {
        log_printf(self.log_priority, msg);
    }

    fn show(&self, msg: &[u8]) {
        if !self.do_show && self.verbose <= DEFAULT_VERBOSE {
            return;
        }
        out(msg);
        flush();
    }

    // -------------------------------------------------------------- -c

    fn show_config(&self, ctx: &Ctx) -> i32 {
        let c = &ctx.config;
        for b in &c.blacklists {
            out(&fmtb!("blacklist ", b, "\n"));
        }
        for (k, v) in &c.install {
            out(&fmtb!("install ", k, " ", v, "\n"));
        }
        for (k, v) in &c.remove {
            out(&fmtb!("remove ", k, " ", v, "\n"));
        }
        for (k, v) in &c.aliases {
            out(&fmtb!("alias ", k, " ", v, "\n"));
        }
        for (k, v) in &c.options {
            out(&fmtb!("options ", k, " ", v, "\n"));
        }
        for sd in &c.softdeps {
            out(&fmtb!("softdep ", &sd.name, " ", sd.to_text(), "\n"));
        }
        for (n, w) in &c.weakdeps {
            out(&fmtb!("weakdep ", n, " ", w.join(&b' '), "\n"));
        }
        out(b"\n# End of configuration files. Dumping indexes now:\n\n");
        flush();
        ctx.dump_index(crate::ctx::IDX_ALIAS, &mut |b| out(b));
        ctx.dump_index(crate::ctx::IDX_SYMBOL, &mut |b| out(b));
        0
    }

    // -------------------------------------------------------------- --show-modversions/exports

    fn show_elf_list(&self, ctx: &mut Ctx, filename: &[u8], what: &str, f: fn(&Elf) -> Result<Vec<ModVersion>, i32>) -> i32 {
        let id = match ctx.new_from_path(filename) {
            Ok(id) => id,
            Err(e) => {
                self.log(&fmtb!("Module ", filename, " not found.\n"));
                return e;
            }
        };
        let r: Result<Vec<ModVersion>, i32> = match ctx.get_elf(id) {
            // kmod_module_get_*() devolve -errno; uma carga que falhou deixa errno = -EINVAL e
            // o C segue com +22 (lista vazia, sem erro)
            Err(e) => {
                if -e >= 0 {
                    Ok(Vec::new())
                } else {
                    Err(-e)
                }
            }
            Ok(()) => {
                let elf = Elf::new(ctx.elf_data(id)).unwrap();
                f(&elf).map_err(|e| -e)
            }
        };
        let list = match r {
            Err(e) => {
                self.log(&fmtb!("could not get ", what, " of ", filename, ": ", strerror(-e), "\n"));
                ctx.unref(id);
                return e;
            }
            Ok(l) => l,
        };
        for s in &list {
            out(&fmtb!(format!("0x{:08x}\t", s.crc), &s.symbol, "\n"));
        }
        ctx.unref(id);
        0
    }

    // -------------------------------------------------------------- carregar (só de mentira)

    fn print_action(&self, ctx: &mut Ctx, m: ModId, install: bool, options: &[u8]) {
        if install {
            let c = ctx.get_install_commands(m).unwrap_or_default();
            out(&fmtb!("install ", c, " ", options, "\n"));
            return;
        }
        match ctx.get_path(m) {
            None => {
                if ctx.get_initstate(m) == 0 {
                    out(&fmtb!("builtin ", &ctx.m(m).name, "\n"));
                }
            }
            Some(p) => out(&fmtb!("insmod ", p, " ", options, "\n")),
        }
    }

    /// kmod_module_probe_insert_module() com KMOD_PROBE_DRY_RUN (nada é carregado)
    fn probe_insert(&self, ctx: &mut Ctx, id: ModId, flags: u32, extra: Option<&[u8]>, show: bool) -> i32 {
        if flags & PROBE_IGNORE_LOADED == 0 && ctx.is_inkernel(id) {
            return if flags & PROBE_FAIL_ON_LOADED != 0 { -EEXIST } else { 0 };
        }
        let has_alias = ctx.m(id).alias.is_some();
        let bl = if has_alias && flags & PROBE_APPLY_BLACKLIST_ALIAS_ONLY != 0 {
            Some(PROBE_APPLY_BLACKLIST_ALIAS_ONLY)
        } else if flags & PROBE_APPLY_BLACKLIST != 0 {
            Some(PROBE_APPLY_BLACKLIST)
        } else {
            None
        };
        if let Some(f) = bl {
            if ctx.is_blacklisted(id) {
                return f as i32;
            }
        }
        let list = match ctx.get_probe_list(id, flags & PROBE_IGNORE_COMMAND != 0) {
            Ok(l) => l,
            Err(e) => return e,
        };
        let mut err = 0;
        for &m in &list {
            if flags & PROBE_IGNORE_LOADED == 0 && ctx.is_inkernel(m) {
                err = -EEXIST;
            } else {
                let mopts = ctx.get_options(m);
                let cmd = ctx.get_install_commands(m);
                let options = options_concat(mopts.as_deref(), if m == id { extra } else { None });
                let install = cmd.is_some() && !ctx.m(m).ignorecmd;
                if show {
                    self.print_action(ctx, m, install, &options);
                }
            }
            if err == -EEXIST && m == id && flags & PROBE_FAIL_ON_LOADED != 0 {
                break;
            }
            if err == -EEXIST || !ctx.m(m).required {
                err = 0;
            } else if err < 0 {
                break;
            }
        }
        ctx.unref_list(list);
        err
    }

    fn insmod_insert(&self, ctx: &mut Ctx, id: ModId, flags: u32, extra: Option<&[u8]>) -> i32 {
        let show = self.do_show || self.verbose > DEFAULT_VERBOSE;
        let mut err = 0;
        if self.lookup_only {
            out(&fmtb!(&ctx.m(id).name, "\n"));
        } else {
            err = self.probe_insert(ctx, id, flags, extra, show);
        }
        if err >= 0 {
            return 0;
        }
        let name = ctx.m(id).name.clone();
        match -err {
            EEXIST => terr!("could not insert '", &name, "': Module already in kernel\n"),
            ENOENT => terr!("could not insert '", &name, "': Unknown symbol in module, or unknown parameter (see dmesg)\n"),
            e => terr!("could not insert '", &name, "': ", strerror(e), "\n"),
        }
        err
    }

    fn insmod(&self, ctx: &mut Ctx, alias: &[u8], extra: Option<&[u8]>) -> i32 {
        let alias = cstr(alias);
        let mut single: Option<ModId> = None;
        let mut list: Vec<ModId> = Vec::new();
        if alias.starts_with(b"/") || alias.starts_with(b"./") {
            match ctx.new_from_path(alias) {
                Ok(id) => single = Some(id),
                Err(e) => {
                    self.log(&fmtb!("Failed to get module from path ", alias, ": ", strerror(-e), "\n"));
                    return -ENOENT;
                }
            }
        } else {
            match ctx.new_from_lookup(alias) {
                Ok(l) if !l.is_empty() => list = l,
                _ => {
                    self.log(&fmtb!("Module ", alias, " not found in directory ", &ctx.dirname, "\n"));
                    return -ENOENT;
                }
            }
        }
        let mut flags = PROBE_APPLY_BLACKLIST_ALIAS_ONLY;
        if self.ignore_commands {
            flags |= PROBE_IGNORE_COMMAND;
        }
        if self.ignore_loaded {
            flags |= PROBE_IGNORE_LOADED;
        }
        if self.use_blacklist {
            flags |= PROBE_APPLY_BLACKLIST;
        }
        if self.first_time {
            flags |= PROBE_FAIL_ON_LOADED;
        }
        let mut err = 0;
        if let Some(id) = single {
            err = self.insmod_insert(ctx, id, flags, extra);
            ctx.unref(id);
        } else {
            for &id in &list {
                ctx.module_ref(id);
                err = self.insmod_insert(ctx, id, flags, extra);
                ctx.unref(id);
            }
            ctx.unref_list(list);
        }
        err
    }

    // -------------------------------------------------------------- remover (só de mentira)

    fn remove_module(&self, ctx: &Ctx, id: ModId) -> i32 {
        self.show(&fmtb!("rmmod ", &ctx.m(id).name, "\n"));
        0 // dry_run: nunca remove
    }

    fn command_do(&self, cmd: &[u8], ty: &str) -> i32 {
        let mut cmd = cmd.to_vec();
        const VAR: &[u8] = b"$CMDLINE_OPTS";
        while let Some(k) = cmd.windows(VAR.len()).position(|w| w == VAR) {
            cmd.drain(k..k + VAR.len());
        }
        self.show(&fmtb!(ty, " ", cmd, "\n"));
        0 // dry_run: o comando não roda
    }

    fn rmmod_do_modlist(&self, ctx: &mut Ctx, list: &[ModId], stop_on_errors: bool) -> i32 {
        for &m in list.iter().rev() {
            ctx.module_ref(m);
            let r = self.rmmod_do_module(ctx, m, RMMOD_FLAG_IGNORE_BUILTIN);
            ctx.unref(m);
            if r < 0 && stop_on_errors {
                return r;
            }
        }
        0
    }

    fn rmmod_do_module(&self, ctx: &mut Ctx, id: ModId, flags: i32) -> i32 {
        let name = ctx.m(id).name.clone();
        let (mut pre, mut post) = (Vec::new(), Vec::new());
        let mut cmd = None;
        if !self.ignore_commands {
            let (a, b) = ctx.get_softdeps(id);
            pre = a;
            post = b;
            cmd = ctx.get_remove_commands(id);
        }
        let err = 'fim: {
            if cmd.is_none() && !self.ignore_loaded {
                let state = ctx.get_initstate(id);
                if state < 0 {
                    if self.first_time {
                        self.log(&fmtb!("Module ", &name, " is not in kernel.\n"));
                        break 'fim -ENOENT;
                    }
                    break 'fim 0;
                } else if state == 0 {
                    if flags & RMMOD_FLAG_IGNORE_BUILTIN != 0 {
                        break 'fim 0;
                    }
                    self.log(&fmtb!("Module ", &name, " is builtin.\n"));
                    break 'fim -ENOENT;
                }
            }
            self.rmmod_do_modlist(ctx, &post, false);
            if flags & RMMOD_FLAG_REMOVE_HOLDERS != 0 {
                let names = crate::lsmod::sys_holders(ctx, &name);
                let holders: Vec<ModId> = names.iter().map(|n| ctx.new_from_name(n)).collect();
                let e = self.rmmod_do_modlist(ctx, &holders, true);
                ctx.unref_list(holders);
                if e < 0 {
                    break 'fim e;
                }
            }
            if cmd.is_none() && !self.ignore_loaded && self.wait_msec == 0 {
                let usage = crate::lsmod::sys_refcnt(ctx, &name);
                if usage > 0 {
                    self.log(&fmtb!("Module ", &name, " is in use.\n"));
                    break 'fim -EBUSY;
                }
            }
            let e = match &cmd {
                None => self.remove_module(ctx, id),
                Some(c) => self.command_do(c, "remove"),
            };
            if e < 0 {
                break 'fim e;
            }
            if cmd.is_none() {
                let deps = ctx.get_dependencies(id);
                for &d in &deps {
                    let dn = ctx.m(d).name.clone();
                    if crate::lsmod::sys_refcnt(ctx, &dn) == 0 {
                        self.remove_module(ctx, d);
                    }
                }
                ctx.unref_list(deps);
            }
            self.rmmod_do_modlist(ctx, &pre, false);
            e
        };
        ctx.unref_list(pre);
        ctx.unref_list(post);
        err
    }

    fn rmmod(&self, ctx: &mut Ctx, alias: &[u8]) -> i32 {
        let alias = cstr(alias);
        let list = match ctx.new_from_lookup(alias) {
            Err(e) => return e,
            Ok(l) => l,
        };
        let mut err = 0;
        if list.is_empty() {
            self.log(&fmtb!("Module ", alias, " not found.\n"));
            err = -ENOENT;
        }
        for &id in &list {
            ctx.module_ref(id);
            let f = if self.remove_holders { RMMOD_FLAG_REMOVE_HOLDERS } else { 0 };
            err = self.rmmod_do_module(ctx, id, f);
            ctx.unref(id);
            if err < 0 {
                break;
            }
        }
        ctx.unref_list(list);
        err
    }
}

pub fn main(orig: &[&[u8]]) -> i32 {
    let argv_dono = prepend_options_from_env(orig);
    let argv: Vec<&[u8]> = argv_dono.iter().map(|a| a.as_slice()).collect();
    let mut mp = Mp {
        log_priority: LOG_CRIT,
        verbose: DEFAULT_VERBOSE,
        do_show: false,
        dry_run: false,
        ignore_loaded: false,
        lookup_only: false,
        first_time: false,
        ignore_commands: false,
        use_blacklist: false,
        remove_holders: false,
        wait_msec: 0,
    };
    let (mut use_all, mut do_remove, mut show_cfg, mut show_mv, mut show_exp, mut use_syslog) = (false, false, false, false, false, false);
    let mut config_paths: Option<Vec<Vec<u8>>> = None;
    let mut root: Option<Vec<u8>> = None;
    let mut kversion: Option<Vec<u8>> = None;
    let mut g = Getopt::new(&argv, SHORT, LONG);
    while let Some(ev) = g.next() {
        let (c, a) = match ev {
            Ev::Err => return 1,
            Ev::Opt(c, a) => (c, a.map(|x| cstr(&x).to_vec())),
        };
        match c {
            L_HOLDERS => mp.remove_holders = true,
            L_FIRST => mp.first_time = true,
            L_MODVERSION | L_VERMAGIC => {}
            L_MODVERSIONS => show_mv = true,
            L_EXPORTS => show_exp = true,
            _ => match c as u8 {
                b'a' => {
                    mp.log_priority = LOG_WARNING;
                    use_all = true;
                }
                b'r' => do_remove = true,
                b'w' => {
                    let a = a.unwrap();
                    let c_ = cs(&a);
                    let mut end: *mut libc::c_char = std::ptr::null_mut();
                    let v = unsafe { libc::strtoul(c_.as_ptr(), &mut end, 0) };
                    let rest = unsafe { *end };
                    if a.is_empty() || rest != 0 {
                        terr!("unexpected wait value '", &a, "'.\n");
                        return 1;
                    }
                    mp.wait_msec = v as u64;
                }
                b'i' => mp.ignore_commands = true,
                b'b' => mp.use_blacklist = true,
                b'f' => {}
                b'D' => {
                    mp.ignore_loaded = true;
                    mp.dry_run = true;
                    mp.do_show = true;
                }
                b'R' => mp.lookup_only = true,
                b'c' => show_cfg = true,
                b'n' => mp.dry_run = true,
                b'C' => config_paths.get_or_insert_with(Vec::new).push(a.unwrap()),
                b'd' => root = a,
                b'S' => kversion = a,
                b's' => use_syslog = true,
                b'q' => mp.verbose = LOG_EMERG,
                b'v' => mp.verbose += 1,
                b'V' => {
                    crate::modinfo::print_version();
                    return 0;
                }
                b'h' => {
                    help();
                    return 0;
                }
                _ => return 1,
            },
        }
    }
    let args = g.rest();
    let nargs = args.len();

    // Daqui para a frente: ou faz tudo aqui (sem carregar nada) ou repassa ao C.
    let mut stbuf: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(2, &mut stbuf) } != 0 {
        use_syslog = true;
    }
    let seguro = if show_cfg || nargs == 0 || show_mv || show_exp {
        true
    } else if do_remove {
        mp.dry_run
    } else {
        mp.lookup_only || mp.dry_run
    };
    // -vv ou mais: a libkmod imprime endereços de memória ("context 0x... released")
    if use_syslog || !seguro || mp.verbose >= LOG_INFO {
        crate::passthrough(orig);
    }

    if !show_cfg && nargs == 0 {
        terr!("missing parameters. See -h.\n");
        return 1;
    }

    let mut dirname: Option<Vec<u8>> = None;
    if root.is_some() || kversion.is_some() {
        let r = root.unwrap_or_default();
        let k = match kversion {
            Some(k) => k,
            None => {
                let mut u: libc::utsname = unsafe { std::mem::zeroed() };
                unsafe { libc::uname(&mut u) };
                unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }.to_bytes().to_vec()
            }
        };
        let mut d = fmtb!(&r, crate::ctx::MODULE_DIRECTORY, "/", &k);
        if cfg!(feature = "kmod34") && d.len() >= PATH_MAX {
            terr!("bad directory ", &r, crate::ctx::MODULE_DIRECTORY, "/", &k, ": path too long\n");
            return 1;
        }
        d.truncate(PATH_MAX - 1);
        dirname = Some(d);
    }
    let mut ctx = match Ctx::new(dirname.as_deref(), config_paths.as_deref()) {
        Some(c) => c,
        None => {
            terr!("kmod_new() failed!\n");
            return 1;
        }
    };
    ctx.setup_tool_log(mp.verbose);
    ctx.load_resources();

    let err = if show_cfg {
        mp.show_config(&ctx)
    } else if show_mv {
        mp.show_elf_list(&mut ctx, cstr(&args[0]), "modversions", |e| e.modversions())
    } else if show_exp {
        mp.show_elf_list(&mut ctx, cstr(&args[0]), "symbols", |e| e.symbols())
    } else if do_remove {
        let mut err = 0;
        for a in &args {
            let r = mp.rmmod(&mut ctx, a);
            if r < 0 {
                err = r;
            }
        }
        err
    } else if use_all {
        let mut err = 0;
        for a in &args {
            let r = mp.insmod(&mut ctx, a, None);
            if r < 0 {
                err = r;
            }
        }
        err
    } else {
        let opts = options_from_array(&args);
        mp.insmod(&mut ctx, &args[0], opts.as_deref())
    };
    if err >= 0 {
        0
    } else {
        1
    }
}
