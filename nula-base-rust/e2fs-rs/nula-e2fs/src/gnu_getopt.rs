#![allow(dead_code)]
//! Cópia fiel do getopt_long / getopt_long_only da glibc 2.39 (posix/getopt.c). Copiado do utillinux-rs.
//! Mexe no argv do mesmo jeito (permutação), imprime as mesmas mensagens e devolve os mesmos
//! valores, inclusive nos casos esquisitos (byte 0xFF vira -1, '-W foo', ':' no começo etc.).

use crate::comum::eprint_bytes;

pub const NO: u8 = 0;
pub const REQ: u8 = 1;
pub const OPT: u8 = 2;

pub struct LongOpt {
    pub name: Vec<u8>,
    pub has_arg: u8,
    /// true = a opção tem `flag` (o getopt devolve 0 e o valor vai em val), como no getopt(1).
    pub flag: bool,
    pub val: i32,
}

impl LongOpt {
    pub fn new(name: &str, has_arg: u8, val: i32) -> Self {
        LongOpt { name: name.as_bytes().to_vec(), has_arg, flag: false, val }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Ordering {
    RequireOrder,
    Permute,
    ReturnInOrder,
}

pub struct Getopt {
    pub optind: usize,
    pub opterr: bool,
    pub optopt: i32,
    pub optarg: Option<Vec<u8>>,
    /// posição do próximo caractere: (índice no argv, deslocamento). None = NULL no C.
    nextchar: Option<(usize, usize)>,
    first_nonopt: usize,
    last_nonopt: usize,
    ordering: Ordering,
    initialized: bool,
}

impl Default for Getopt {
    fn default() -> Self {
        Self::new()
    }
}

fn strchr(s: &[u8], c: u8) -> Option<usize> {
    s.iter().position(|&x| x == c)
}

fn cat(a: &[u8], b: &[u8], c: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(a.len() + b.len() + c.len());
    v.extend_from_slice(a);
    v.extend_from_slice(b);
    v.extend_from_slice(c);
    v
}

impl Getopt {
    pub fn new() -> Self {
        Getopt { optind: 1, opterr: true, optopt: b'?' as i32, optarg: None, nextchar: None, first_nonopt: 1, last_nonopt: 1, ordering: Ordering::Permute, initialized: false }
    }

    /// Equivale a `optind = 0` no C.
    pub fn restart(&mut self) {
        self.optind = 0;
    }

    fn exchange(&mut self, argv: &mut [Vec<u8>]) {
        let mut bottom = self.first_nonopt;
        let middle = self.last_nonopt;
        let mut top = self.optind;
        while top > middle && middle > bottom {
            if top - middle > middle - bottom {
                let len = middle - bottom;
                for i in 0..len {
                    argv.swap(bottom + i, top - (middle - bottom) + i);
                }
                top -= len;
            } else {
                let len = top - middle;
                for i in 0..len {
                    argv.swap(bottom + i, middle + i);
                }
                bottom += len;
            }
        }
        self.first_nonopt += self.optind - self.last_nonopt;
        self.last_nonopt = self.optind;
    }

    #[allow(clippy::too_many_arguments)]
    fn process_long_option(&mut self, argv: &mut [Vec<u8>], optstring: &[u8], longopts: &[LongOpt], longind: &mut usize, long_only: bool, print_errors: bool, prefix: &[u8]) -> i32 {
        let argc = argv.len();
        let (ni, no) = self.nextchar.unwrap();
        let next: Vec<u8> = argv[ni][no..].to_vec();
        let nameend = next.iter().position(|&c| c == b'=').unwrap_or(next.len());
        let name = &next[..nameend];
        let mut pfound: Option<usize> = longopts.iter().position(|p| p.name.as_slice() == name);
        let mut option_index = pfound.unwrap_or(0);
        if pfound.is_none() {
            let mut ambig: Option<Vec<bool>> = None;
            let mut indfound = 0usize;
            for (k, p) in longopts.iter().enumerate() {
                // strncmp(p->name, nextchar, namelen) == 0: o nome digitado é começo do nome da opção
                if !p.name.starts_with(name) {
                    continue;
                }
                match pfound {
                    None => {
                        pfound = Some(k);
                        indfound = k;
                    }
                    Some(f) => {
                        let pf = &longopts[f];
                        if long_only || pf.has_arg != p.has_arg || pf.flag != p.flag || pf.val != p.val {
                            let set = ambig.get_or_insert_with(|| {
                                let mut v = vec![false; longopts.len()];
                                v[indfound] = true;
                                v
                            });
                            set[k] = true;
                        }
                    }
                }
            }
            if let Some(set) = ambig {
                if print_errors {
                    let mut m = cat(&argv[0], b": option '", prefix);
                    m.extend_from_slice(&next);
                    m.extend_from_slice(b"' is ambiguous; possibilities:");
                    for (k, &b) in set.iter().enumerate() {
                        if b {
                            m.extend_from_slice(b" '");
                            m.extend_from_slice(prefix);
                            m.extend_from_slice(&longopts[k].name);
                            m.push(b'\'');
                        }
                    }
                    m.push(b'\n');
                    eprint_bytes(&m);
                }
                self.nextchar = Some((ni, argv[ni].len()));
                self.optind += 1;
                self.optopt = 0;
                return b'?' as i32;
            }
            option_index = indfound;
        }
        let Some(f) = pfound else {
            let a = &argv[self.optind];
            // strchr(optstring, '\0') no C acha o terminador (não é NULL)
            if !long_only || a.get(1) == Some(&b'-') || (!next.is_empty() && strchr(optstring, next[0]).is_none()) {
                if print_errors {
                    let mut m = cat(&argv[0], b": unrecognized option '", prefix);
                    m.extend_from_slice(&next);
                    m.extend_from_slice(b"'\n");
                    eprint_bytes(&m);
                }
                self.nextchar = None;
                self.optind += 1;
                self.optopt = 0;
                return b'?' as i32;
            }
            return -1;
        };
        let p = &longopts[f];
        self.optind += 1;
        self.nextchar = None;
        if nameend < next.len() {
            if p.has_arg != NO {
                self.optarg = Some(next[nameend + 1..].to_vec());
            } else {
                if print_errors {
                    let mut m = cat(&argv[0], b": option '", prefix);
                    m.extend_from_slice(&p.name);
                    m.extend_from_slice(b"' doesn't allow an argument\n");
                    eprint_bytes(&m);
                }
                self.optopt = p.val;
                return b'?' as i32;
            }
        } else if p.has_arg == REQ {
            if self.optind < argc {
                self.optarg = Some(argv[self.optind].clone());
                self.optind += 1;
            } else {
                if print_errors {
                    let mut m = cat(&argv[0], b": option '", prefix);
                    m.extend_from_slice(&p.name);
                    m.extend_from_slice(b"' requires an argument\n");
                    eprint_bytes(&m);
                }
                self.optopt = p.val;
                return if optstring.first() == Some(&b':') { b':' as i32 } else { b'?' as i32 };
            }
        }
        *longind = option_index;
        if p.flag {
            return 0;
        }
        p.val
    }

    fn initialize<'a>(&mut self, optstring: &'a [u8], posixly_correct: bool) -> &'a [u8] {
        if self.optind == 0 {
            self.optind = 1;
        }
        self.first_nonopt = self.optind;
        self.last_nonopt = self.optind;
        self.nextchar = None;
        let mut o = optstring;
        if o.first() == Some(&b'-') {
            self.ordering = Ordering::ReturnInOrder;
            o = &o[1..];
        } else if o.first() == Some(&b'+') {
            self.ordering = Ordering::RequireOrder;
            o = &o[1..];
        } else if posixly_correct || std::env::var_os("POSIXLY_CORRECT").is_some() {
            self.ordering = Ordering::RequireOrder;
        } else {
            self.ordering = Ordering::Permute;
        }
        self.initialized = true;
        o
    }

    /// _getopt_internal_r. `longopts` None = getopt simples. Devolve -1 no fim.
    pub fn next(&mut self, argv: &mut [Vec<u8>], optstring: &[u8], longopts: Option<&[LongOpt]>, longind: &mut usize, long_only: bool) -> i32 {
        let argc = argv.len();
        let mut print_errors = self.opterr;
        if argc < 1 {
            return -1;
        }
        self.optarg = None;
        let optstring = if self.optind == 0 || !self.initialized {
            self.initialize(optstring, false)
        } else if optstring.first() == Some(&b'-') || optstring.first() == Some(&b'+') {
            &optstring[1..]
        } else {
            optstring
        };
        if optstring.first() == Some(&b':') {
            print_errors = false;
        }
        let nonoption = |argv: &[Vec<u8>], i: usize| argv[i].first() != Some(&b'-') || argv[i].len() == 1;

        let need_advance = match self.nextchar {
            None => true,
            Some((i, o)) => o >= argv[i].len(),
        };
        if need_advance {
            if self.last_nonopt > self.optind {
                self.last_nonopt = self.optind;
            }
            if self.first_nonopt > self.optind {
                self.first_nonopt = self.optind;
            }
            if self.ordering == Ordering::Permute {
                if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                    self.exchange(argv);
                } else if self.last_nonopt != self.optind {
                    self.first_nonopt = self.optind;
                }
                while self.optind < argc && nonoption(argv, self.optind) {
                    self.optind += 1;
                }
                self.last_nonopt = self.optind;
            }
            if self.optind != argc && argv[self.optind].as_slice() == b"--" {
                self.optind += 1;
                if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                    self.exchange(argv);
                } else if self.first_nonopt == self.last_nonopt {
                    self.first_nonopt = self.optind;
                }
                self.last_nonopt = argc;
                self.optind = argc;
            }
            if self.optind == argc {
                if self.first_nonopt != self.last_nonopt {
                    self.optind = self.first_nonopt;
                }
                return -1;
            }
            if nonoption(argv, self.optind) {
                if self.ordering == Ordering::RequireOrder {
                    return -1;
                }
                self.optarg = Some(argv[self.optind].clone());
                self.optind += 1;
                return 1;
            }
            if let Some(lo) = longopts {
                if argv[self.optind].get(1) == Some(&b'-') {
                    self.nextchar = Some((self.optind, 2));
                    return self.process_long_option(argv, optstring, lo, longind, long_only, print_errors, b"--");
                }
                let a = &argv[self.optind];
                if long_only && (a.len() > 2 || strchr(optstring, a[1]).is_none()) {
                    self.nextchar = Some((self.optind, 1));
                    let code = self.process_long_option(argv, optstring, lo, longind, long_only, print_errors, b"-");
                    if code != -1 {
                        return code;
                    }
                }
            }
            self.nextchar = Some((self.optind, 1));
        }
        let (ni, no) = self.nextchar.unwrap();
        let c = argv[ni][no];
        self.nextchar = Some((ni, no + 1));
        let at_end = no + 1 >= argv[ni].len();
        if at_end {
            self.optind += 1;
        }
        let ci = (c as i8) as i32;
        let temp = strchr(optstring, c);
        if temp.is_none() || c == b':' || c == b';' {
            if print_errors {
                let mut m = argv[0].clone();
                m.extend_from_slice(b": invalid option -- '");
                m.push(c);
                m.extend_from_slice(b"'\n");
                eprint_bytes(&m);
            }
            self.optopt = ci;
            return b'?' as i32;
        }
        let t = temp.unwrap();
        let t1 = optstring.get(t + 1).copied().unwrap_or(0);
        let t2 = optstring.get(t + 2).copied().unwrap_or(0);
        if c == b'W' && t1 == b';' && longopts.is_some() {
            let (ni, no) = self.nextchar.unwrap();
            if no < argv[ni].len() {
                // optarg = nextchar (resto deste elemento)
            } else if self.optind == argc {
                if print_errors {
                    let mut m = argv[0].clone();
                    m.extend_from_slice(b": option requires an argument -- '");
                    m.push(c);
                    m.extend_from_slice(b"'\n");
                    eprint_bytes(&m);
                }
                self.optopt = ci;
                return if optstring.first() == Some(&b':') { b':' as i32 } else { b'?' as i32 };
            } else {
                self.nextchar = Some((self.optind, 0));
            }
            self.optarg = None;
            return self.process_long_option(argv, optstring, longopts.unwrap(), longind, false, print_errors, b"-W ");
        }
        if t1 == b':' {
            let (ni, no) = self.nextchar.unwrap();
            if t2 == b':' {
                if no < argv[ni].len() {
                    self.optarg = Some(argv[ni][no..].to_vec());
                    self.optind += 1;
                } else {
                    self.optarg = None;
                }
                self.nextchar = None;
            } else {
                let mut r = ci;
                if no < argv[ni].len() {
                    self.optarg = Some(argv[ni][no..].to_vec());
                    self.optind += 1;
                } else if self.optind == argc {
                    if print_errors {
                        let mut m = argv[0].clone();
                        m.extend_from_slice(b": option requires an argument -- '");
                        m.push(c);
                        m.extend_from_slice(b"'\n");
                        eprint_bytes(&m);
                    }
                    self.optopt = ci;
                    r = if optstring.first() == Some(&b':') { b':' as i32 } else { b'?' as i32 };
                } else {
                    self.optarg = Some(argv[self.optind].clone());
                    self.optind += 1;
                }
                self.nextchar = None;
                return r;
            }
        }
        ci
    }
}
