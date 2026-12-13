//! chattr (misc/chattr.c do e2fsprogs 1.47.2, GPL): muda os atributos de arquivos ext2/3/4.
//! Mesmo jeito de ler os argumentos (sem getopt: "-", "+" e "=" seguidos de letras), mesmas
//! chamadas ao kernel e mesmas mensagens. -V (modo verboso, imprime a versão) vai pro C.

use crate::comum::{com_err, cstr, eprint_bytes, errno, iterate_on_dir, perror, strtol0};
use crate::e2p::{self, *};

const FLAGS: [(u64, u8); 18] = [
    (EXT2_NOATIME_FL, b'A'),
    (EXT2_SYNC_FL, b'S'),
    (EXT2_DIRSYNC_FL, b'D'),
    (EXT2_APPEND_FL, b'a'),
    (EXT2_COMPR_FL, b'c'),
    (EXT2_NOCOMPR_FL, b'm'),
    (EXT2_NODUMP_FL, b'd'),
    (EXT4_EXTENTS_FL, b'e'),
    (EXT2_IMMUTABLE_FL, b'i'),
    (EXT3_JOURNAL_DATA_FL, b'j'),
    (EXT4_PROJINHERIT_FL, b'P'),
    (EXT2_SECRM_FL, b's'),
    (EXT2_UNRM_FL, b'u'),
    (EXT2_NOTAIL_FL, b't'),
    (EXT2_TOPDIR_FL, b'T'),
    (FS_NOCOW_FL, b'C'),
    (FS_DAX_FL, b'x'),
    (EXT4_CASEFOLD_FL, b'F'),
];

fn get_flag(c: u8) -> u64 {
    for &(f, l) in FLAGS.iter() {
        if l == c {
            return f;
        }
    }
    0
}

#[derive(Default)]
struct Ch {
    prog: Vec<u8>,
    add: bool,
    rem: bool,
    set: bool,
    set_version: bool,
    version: u64,
    set_project: bool,
    project: u64,
    recursive: bool,
    silent: bool,
    af: u64,
    rf: u64,
    sf: u64,
}

/// Sai pelo usage() do C.
fn usage(prog: &[u8]) -> ! {
    let mut m = b"Usage: ".to_vec();
    m.extend_from_slice(prog);
    m.extend_from_slice(b" [-RVf] [-+=aAcCdDeijPsStTuFx] [-p project] [-v version] files...\n");
    eprint_bytes(&m);
    unsafe { libc::_exit(1) };
}

impl Ch {
    fn msg(&self, code: i32, texto: &[u8], name: &[u8]) {
        let mut m = texto.to_vec();
        m.extend_from_slice(name);
        com_err(&self.prog, code, &m);
    }

    /// decode_arg: devolve false (EOF) se o argumento não é de opção.
    fn decode_arg(&mut self, i: &mut usize, args: &[Vec<u8>]) -> bool {
        let a = &args[*i];
        match a.first() {
            Some(b'-') => {
                let mut k = 1;
                while k < a.len() {
                    let c = a[k];
                    k += 1;
                    match c {
                        b'R' => self.recursive = true,
                        b'V' => {} // nunca chega aqui: o main manda pro C
                        b'f' => self.silent = true,
                        b'p' | b'v' => {
                            *i += 1;
                            if *i >= args.len() {
                                usage(&self.prog);
                            }
                            let s = &args[*i];
                            let (v, fim) = strtol0(s);
                            if fim < s.len() {
                                let mut m = if c == b'p' { b"bad project - ".to_vec() } else { b"bad version - ".to_vec() };
                                m.extend_from_slice(s);
                                m.push(b'\n');
                                com_err(&self.prog, 0, &m);
                                usage(&self.prog);
                            }
                            if c == b'p' {
                                self.project = v as u64;
                                self.set_project = true;
                            } else {
                                self.version = v as u64;
                                self.set_version = true;
                            }
                        }
                        _ => {
                            let fl = get_flag(c);
                            if fl == 0 {
                                usage(&self.prog);
                            }
                            self.rf |= fl;
                            self.rem = true;
                        }
                    }
                }
                true
            }
            Some(b'+') => {
                self.add = true;
                for &c in &a[1..] {
                    let fl = get_flag(c);
                    if fl == 0 {
                        usage(&self.prog);
                    }
                    self.af |= fl;
                }
                true
            }
            Some(b'=') => {
                self.set = true;
                for &c in &a[1..] {
                    let fl = get_flag(c);
                    if fl == 0 {
                        usage(&self.prog);
                    }
                    self.sf |= fl;
                }
                true
            }
            _ => false,
        }
    }

    fn change_attributes(&mut self, name: &[u8]) -> i32 {
        let c = cstr(name);
        let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
        if unsafe { libc::lstat64(c.as_ptr(), &mut st) } == -1 {
            let e = errno();
            if !self.silent {
                self.msg(e, b"while trying to stat ", name);
            }
            return -1;
        }
        let eh_dir = (st.st_mode & libc::S_IFMT) == libc::S_IFDIR;
        let mut flags = match e2p::fgetflags(name) {
            Ok(f) => f,
            Err(e) => {
                if !self.silent {
                    self.msg(e, b"while reading flags on ", name);
                }
                return -1;
            }
        };
        if self.set {
            if let Err(e) = e2p::fsetflags(name, self.sf) {
                perror(name, e);
            }
        } else {
            if self.rem {
                flags &= !self.rf;
            }
            if self.add {
                flags |= self.af;
            }
            if !eh_dir {
                flags &= !EXT2_DIRSYNC_FL;
            }
            if let Err(e) = e2p::fsetflags(name, flags) {
                if !self.silent {
                    self.msg(e, b"while setting flags on ", name);
                }
                return -1;
            }
        }
        if self.set_version {
            if let Err(e) = e2p::fsetversion(name, self.version) {
                if !self.silent {
                    self.msg(e, b"while setting version on ", name);
                }
                return -1;
            }
        }
        if self.set_project {
            if let Err(e) = e2p::fsetproject(name, self.project) {
                if !self.silent {
                    self.msg(e, b"while setting project on ", name);
                }
                return -1;
            }
        }
        if eh_dir && self.recursive {
            return iterate_on_dir(name, &mut |d, n| self.dir_proc(d, n));
        }
        0
    }

    fn dir_proc(&mut self, dir: &[u8], nome: &[u8]) -> i32 {
        if nome == b"." || nome == b".." {
            return 0;
        }
        let mut path = Vec::with_capacity(dir.len() + nome.len() + 1);
        path.extend_from_slice(dir);
        path.push(b'/');
        path.extend_from_slice(nome);
        self.change_attributes(&path)
    }
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let mut ch = Ch { prog: args[0].clone(), ..Default::default() };
    let argc = args.len();
    let mut i = 1usize;
    let mut end_arg = false;
    while i < argc && !end_arg {
        if args[i].as_slice() == b"--" {
            i += 1;
            end_arg = true;
        } else if !ch.decode_arg(&mut i, &args) {
            end_arg = true;
        } else {
            i += 1;
        }
    }
    if i >= argc {
        usage(&ch.prog);
    }
    if ch.set && (ch.add || ch.rem) {
        eprint_bytes(b"= is incompatible with - and +\n");
        return 1;
    }
    if (ch.rf & ch.af) != 0 {
        eprint_bytes(b"Can't both set and unset same flag.\n");
        return 1;
    }
    if !(ch.add || ch.rem || ch.set || ch.set_version || ch.set_project) {
        eprint_bytes(b"Must use '-v', =, - or +\n");
        return 1;
    }
    let mut retval = 0;
    for j in i..argc {
        if ch.change_attributes(&args[j]) != 0 {
            retval = 1;
        }
    }
    retval
}
