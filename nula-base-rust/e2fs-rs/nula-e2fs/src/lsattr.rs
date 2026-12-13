//! lsattr (misc/lsattr.c do e2fsprogs 1.47.2, GPL): lista os atributos de arquivos ext2/3/4.
//! -V (versão) vai pro C, junto com o resto do comando.

use crate::comum::{com_err, cstr, errno, iterate_on_dir, num, pad, perror, Out};
use crate::e2p;
use crate::gnu_getopt::Getopt;

struct Ls {
    prog: Vec<u8>,
    all: bool,
    dirs_opt: bool,
    longo: bool,
    recursive: bool,
    generation_opt: bool,
    project_opt: bool,
    out: Out,
}

fn lstat(name: &[u8]) -> Result<libc::stat64, i32> {
    let c = cstr(name);
    let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
    if unsafe { libc::lstat64(c.as_ptr(), &mut st) } == -1 {
        return Err(errno());
    }
    Ok(st)
}

fn is_dir(st: &libc::stat64) -> bool {
    (st.st_mode & libc::S_IFMT) == libc::S_IFDIR
}

impl Ls {
    fn msg(&mut self, code: i32, texto: &[u8], name: &[u8]) {
        let mut m = texto.to_vec();
        m.extend_from_slice(name);
        com_err(&self.prog, code, &m);
    }

    fn list_attributes(&mut self, name: &[u8]) -> i32 {
        let flags = match e2p::fgetflags(name) {
            Ok(f) => f,
            Err(e) => {
                self.msg(e, b"While reading flags on ", name);
                return -1;
            }
        };
        if self.project_opt {
            match e2p::fgetproject(name) {
                Ok(p) => {
                    let s = pad(&num(p as u64), 5, false);
                    self.out.put(&s);
                    self.out.byte(b' ');
                }
                Err(e) => {
                    self.msg(e, b"While reading project on ", name);
                    return -1;
                }
            }
        }
        if self.generation_opt {
            match e2p::fgetversion(name) {
                Ok(g) => {
                    let s = pad(&num(g as u64), 10, true);
                    self.out.put(&s);
                    self.out.byte(b' ');
                }
                Err(e) => {
                    self.msg(e, b"While reading version on ", name);
                    return -1;
                }
            }
        }
        if self.longo {
            let s = pad(name, 28, true);
            self.out.put(&s);
            self.out.byte(b' ');
            e2p::print_flags(&mut self.out, flags, true);
            self.out.byte(b'\n');
        } else {
            e2p::print_flags(&mut self.out, flags, false);
            self.out.byte(b' ');
            self.out.put(name);
            self.out.byte(b'\n');
        }
        0
    }

    fn args(&mut self, name: &[u8]) -> i32 {
        match lstat(name) {
            Err(e) => {
                self.msg(e, b"while trying to stat ", name);
                -1
            }
            Ok(st) => {
                if is_dir(&st) && !self.dirs_opt {
                    self.dir(name)
                } else {
                    self.list_attributes(name)
                }
            }
        }
    }

    fn dir(&mut self, name: &[u8]) -> i32 {
        iterate_on_dir(name, &mut |d, n| self.dir_proc(d, n))
    }

    fn dir_proc(&mut self, dir: &[u8], nome: &[u8]) -> i32 {
        let mut path = Vec::with_capacity(dir.len() + nome.len() + 1);
        path.extend_from_slice(dir);
        if !(dir.last() == Some(&b'/')) {
            path.push(b'/');
        }
        path.extend_from_slice(nome);
        match lstat(&path) {
            Err(e) => perror(&path, e),
            Ok(st) => {
                if nome.first() != Some(&b'.') || self.all {
                    self.list_attributes(&path);
                    if is_dir(&st) && self.recursive && nome != b"." && nome != b".." {
                        self.out.byte(b'\n');
                        self.out.put(&path);
                        self.out.put(b":\n");
                        self.dir(&path);
                        self.out.byte(b'\n');
                    }
                }
            }
        }
        0
    }
}

pub fn main(mut args: Vec<Vec<u8>>) -> i32 {
    let prog = args[0].clone();
    let mut ls = Ls { prog: prog.clone(), all: false, dirs_opt: false, longo: false, recursive: false, generation_opt: false, project_opt: false, out: Out::new() };
    let mut g = Getopt::new();
    let mut li = 0usize;
    loop {
        let c = g.next(&mut args, b"RVadlvp", None, &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'R' => ls.recursive = true,
            b'a' => ls.all = true,
            b'd' => ls.dirs_opt = true,
            b'l' => ls.longo = true,
            b'v' => ls.generation_opt = true,
            b'p' => ls.project_opt = true,
            // b'V' nunca chega aqui: o main manda pro C antes
            _ => {
                let mut m = b"Usage: ".to_vec();
                m.extend_from_slice(&prog);
                m.extend_from_slice(b" [-RVadlpv] [files...]\n");
                crate::comum::eprint_bytes(&m);
                return 1;
            }
        }
    }
    let mut retval = 0;
    if g.optind >= args.len() {
        if ls.args(b".") == -1 {
            retval = 1;
        }
    } else {
        for i in g.optind..args.len() {
            let a = args[i].clone();
            if ls.args(&a) != 0 {
                retval = 1;
            }
        }
    }
    ls.out.flush();
    retval
}
