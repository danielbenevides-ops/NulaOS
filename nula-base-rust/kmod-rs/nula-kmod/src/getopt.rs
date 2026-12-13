//! getopt_long do glibc: permutação, abreviações de opções longas e as mesmas mensagens de erro.
//! Cada opção é entregue na ordem em que aparece, como no C, para que erros no meio da linha
//! aconteçam no mesmo ponto. (Copiado do procps-rs; aqui as mensagens saem como bytes e há o
//! modo "+" do kmod, que para na primeira palavra que não é opção.)

#[derive(Clone, Copy, PartialEq)]
pub enum Has {
    No,
    Req,
    Opt,
}

pub struct LongOpt {
    pub name: &'static str,
    pub has: Has,
    pub val: i32,
}

pub enum Ev {
    /// Opção reconhecida: valor (letra ou código) e argumento.
    Opt(i32, Option<Vec<u8>>),
    /// Erro já impresso no stderr; o programa decide o que fazer (equivale ao '?').
    Err,
}

pub struct Getopt<'a> {
    args: &'a [&'a [u8]],
    argv0: Vec<u8>,
    short: &'a [u8],
    long: &'a [LongOpt],
    i: usize,
    j: usize,
    stop: bool,
    posix: bool,
    /// argumentos que não são opção (o getopt do glibc os passa pro fim), sem cópia
    pub positional: Vec<&'a [u8]>,
    /// true: não imprime as mensagens de erro (primeira passada do depmod)
    pub quiet: bool,
}


impl<'a> Getopt<'a> {
    pub fn new(args: &'a [&'a [u8]], short: &'a [u8], long: &'a [LongOpt]) -> Self {
        let plus = short.first() == Some(&b'+');
        let short = if plus { &short[1..] } else { short };
        Getopt { args, argv0: args[0].to_vec(), short, long, i: 1, j: 0, stop: false, posix: plus || std::env::var_os("POSIXLY_CORRECT").is_some(), positional: Vec::new(), quiet: false }
    }

    fn short_has(&self, c: u8) -> Option<Has> {
        if c == b':' {
            return None;
        }
        let b = self.short;
        let k = b.iter().position(|&x| x == c)?;
        if b.get(k + 1) == Some(&b':') {
            if b.get(k + 2) == Some(&b':') {
                Some(Has::Opt)
            } else {
                Some(Has::Req)
            }
        } else {
            Some(Has::No)
        }
    }

    fn e(&self, parts: &[&[u8]]) {
        if self.quiet {
            return;
        }
        let mut m = self.argv0.clone();
        m.extend_from_slice(b": ");
        for p in parts {
            m.extend_from_slice(p);
        }
        m.push(b'\n');
        crate::base::err(&m);
    }

    /// optind depois do laço: quantas palavras foram consumidas (para o modo "+").
    pub fn rest(&self) -> Vec<&'a [u8]> {
        let mut v = self.positional.clone();
        if self.i < self.args.len() {
            v.extend_from_slice(&self.args[self.i..]);
        }
        v
    }

    pub fn next(&mut self) -> Option<Ev> {
        loop {
            if self.j > 0 {
                let a = &self.args[self.i];
                if self.j < a.len() {
                    return Some(self.short_opt());
                }
                self.j = 0;
                self.i += 1;
            }
            if self.i >= self.args.len() {
                return None;
            }
            let a = &self.args[self.i];
            if self.stop || a.len() < 2 || a[0] != b'-' {
                if self.posix {
                    self.stop = true;
                }
                self.positional.push(a);
                self.i += 1;
                continue;
            }
            if *a == b"--" {
                self.stop = true;
                self.i += 1;
                continue;
            }
            if a[1] == b'-' {
                return Some(self.long_opt());
            }
            self.j = 1;
        }
    }

    fn short_opt(&mut self) -> Ev {
        let a = &self.args[self.i];
        let c = a[self.j];
        let Some(has) = self.short_has(c) else {
            self.e(&[b"invalid option -- '", &[c][..], b"'"]);
            self.j += 1;
            return Ev::Err;
        };
        match has {
            Has::No => {
                self.j += 1;
                Ev::Opt(c as i32, None)
            }
            Has::Req => {
                if self.j + 1 < a.len() {
                    let v = a[self.j + 1..].to_vec();
                    self.j = 0;
                    self.i += 1;
                    Ev::Opt(c as i32, Some(v))
                } else if self.i + 1 < self.args.len() {
                    let v = self.args[self.i + 1].to_vec();
                    self.j = 0;
                    self.i += 2;
                    Ev::Opt(c as i32, Some(v))
                } else {
                    self.e(&[b"option requires an argument -- '", &[c][..], b"'"]);
                    self.j = 0;
                    self.i += 1;
                    Ev::Err
                }
            }
            Has::Opt => {
                let v = if self.j + 1 < a.len() { Some(a[self.j + 1..].to_vec()) } else { None };
                self.j = 0;
                self.i += 1;
                Ev::Opt(c as i32, v)
            }
        }
    }

    fn long_opt(&mut self) -> Ev {
        let a = self.args[self.i].to_vec();
        self.i += 1;
        let body = &a[2..];
        let (name, val) = match body.iter().position(|&c| c == b'=') {
            Some(k) => (&body[..k], Some(body[k + 1..].to_vec())),
            None => (body, None),
        };
        let long = self.long;
        let mut found = long.iter().position(|o| o.name.as_bytes() == name);
        if found.is_none() {
            let cands: Vec<usize> = (0..long.len()).filter(|&k| long[k].name.as_bytes().starts_with(name)).collect();
            if cands.len() == 1 {
                found = Some(cands[0]);
            } else if cands.len() > 1 {
                let f = &long[cands[0]];
                if cands.iter().all(|&k| long[k].has == f.has && long[k].val == f.val) {
                    found = Some(cands[0]);
                } else {
                    let mut m: Vec<u8> = Vec::new();
                    m.extend_from_slice(b"option '--");
                    m.extend_from_slice(body);
                    m.extend_from_slice(b"' is ambiguous; possibilities:");
                    for &k in &cands {
                        m.extend_from_slice(format!(" '--{}'", long[k].name).as_bytes());
                    }
                    self.e(&[&m[..]]);
                    return Ev::Err;
                }
            }
        }
        let Some(k) = found else {
            self.e(&[b"unrecognized option '--", body, b"'"]);
            return Ev::Err;
        };
        let o = &long[k];
        match o.has {
            Has::No => {
                if val.is_some() {
                    self.e(&[b"option '--", o.name.as_bytes(), b"' doesn't allow an argument"]);
                    return Ev::Err;
                }
                Ev::Opt(o.val, None)
            }
            Has::Req => {
                if val.is_some() {
                    Ev::Opt(o.val, val)
                } else if self.i < self.args.len() {
                    let v = self.args[self.i].to_vec();
                    self.i += 1;
                    Ev::Opt(o.val, Some(v))
                } else {
                    self.e(&[b"option '--", o.name.as_bytes(), b"' requires an argument"]);
                    Ev::Err
                }
            }
            Has::Opt => Ev::Opt(o.val, val),
        }
    }
}
