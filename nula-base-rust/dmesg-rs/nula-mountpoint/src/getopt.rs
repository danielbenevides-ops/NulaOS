//! getopt_long do glibc: permutação, abreviações de opções longas e as mesmas mensagens de erro.
//! Cada opção é entregue na ordem em que aparece, como no C, para que erros no meio da linha
//! aconteçam no mesmo ponto.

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

#[allow(dead_code)]
pub enum Ev {
    /// Opção reconhecida: valor (letra ou código) e argumento.
    Opt(i32, Option<Vec<u8>>),
    /// Erro já impresso no stderr; o programa decide o que fazer (equivale ao '?').
    Err,
}

pub struct Getopt<'a> {
    args: &'a [Vec<u8>],
    argv0: String,
    short: &'a [u8],
    long: &'a [LongOpt],
    i: usize,
    j: usize,
    stop: bool,
    posix: bool,
    pub positional: Vec<Vec<u8>>,
}

fn s(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

impl<'a> Getopt<'a> {
    pub fn new(args: &'a [Vec<u8>], short: &'a [u8], long: &'a [LongOpt]) -> Self {
        Getopt { args, argv0: s(&args[0]), short, long, i: 1, j: 0, stop: false, posix: std::env::var_os("POSIXLY_CORRECT").is_some(), positional: Vec::new() }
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
                self.positional.push(a.clone());
                self.i += 1;
                continue;
            }
            if a.as_slice() == b"--" {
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
            eprintln!("{}: invalid option -- '{}'", self.argv0, s(&[c]));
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
                    let v = self.args[self.i + 1].clone();
                    self.j = 0;
                    self.i += 2;
                    Ev::Opt(c as i32, Some(v))
                } else {
                    eprintln!("{}: option requires an argument -- '{}'", self.argv0, s(&[c]));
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
        let a = self.args[self.i].clone();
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
                    let mut m = format!("{}: option '--{}' is ambiguous; possibilities:", self.argv0, s(body));
                    for &k in &cands {
                        m.push_str(&format!(" '--{}'", long[k].name));
                    }
                    eprintln!("{}", m);
                    return Ev::Err;
                }
            }
        }
        let Some(k) = found else {
            eprintln!("{}: unrecognized option '--{}'", self.argv0, s(body));
            return Ev::Err;
        };
        let o = &long[k];
        match o.has {
            Has::No => {
                if val.is_some() {
                    eprintln!("{}: option '--{}' doesn't allow an argument", self.argv0, o.name);
                    return Ev::Err;
                }
                Ev::Opt(o.val, None)
            }
            Has::Req => {
                if val.is_some() {
                    Ev::Opt(o.val, val)
                } else if self.i < self.args.len() {
                    let v = self.args[self.i].clone();
                    self.i += 1;
                    Ev::Opt(o.val, Some(v))
                } else {
                    eprintln!("{}: option '--{}' requires an argument", self.argv0, o.name);
                    Ev::Err
                }
            }
            Has::Opt => Ev::Opt(o.val, val),
        }
    }
}
