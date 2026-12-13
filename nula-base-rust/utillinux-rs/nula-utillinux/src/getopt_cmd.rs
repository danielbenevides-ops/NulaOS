//! getopt(1) do util-linux 2.39 (misc-utils/getopt.c), GPL-2.0-or-later.
//! Usa a cópia do getopt_long da glibc (gnu_getopt.rs), então a permutação e as mensagens
//! de erro são as mesmas.

use crate::comum::{eprint_bytes, fim, short_name, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};

const GETOPT_EXIT_CODE: i32 = 1;
const PARAMETER_EXIT_CODE: i32 = 2;
const CLOSE_EXIT_CODE: i32 = 3;
const TEST_EXIT_CODE: i32 = 4;

#[derive(PartialEq, Clone, Copy)]
enum Shell {
    Bash,
    Tcsh,
}

struct Ctl {
    shell: Shell,
    optstr: Option<Vec<u8>>,
    name: Option<Vec<u8>>,
    long: Vec<LongOpt>,
    quiet_errors: bool,
    quiet_output: bool,
    quote: bool,
    long_only: bool,
}

struct Run {
    out: Out,
    prog: Vec<u8>,
}

impl Run {
    fn exit(&mut self, code: i32) -> ! {
        fim(&mut self.out, &self.prog, code, CLOSE_EXIT_CODE)
    }
    fn parse_error(&mut self, msg: Option<&str>) -> ! {
        if let Some(m) = msg {
            warnx(&self.prog, m.as_bytes());
        }
        let mut t = b"Try '".to_vec();
        t.extend_from_slice(&self.prog);
        t.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&t);
        self.exit(PARAMETER_EXIT_CODE)
    }
}

fn is_space(c: u8) -> bool {
    c == b' ' || (9..=13).contains(&c)
}

fn print_normalized(out: &mut Out, ctl: &Ctl, arg: &[u8]) {
    if !ctl.quote {
        out.byte(b' ');
        out.put(arg);
        return;
    }
    let mut b = Vec::with_capacity(arg.len() * 4 + 3);
    b.push(b' ');
    b.push(b'\'');
    for &c in arg {
        if ctl.shell == Shell::Tcsh {
            match c {
                b'\\' => {
                    b.extend_from_slice(b"\\\\");
                    continue;
                }
                b'!' => {
                    b.extend_from_slice(b"'\\!'");
                    continue;
                }
                b'\n' => {
                    b.extend_from_slice(b"\\n");
                    continue;
                }
                _ => {}
            }
            if is_space(c) {
                b.extend_from_slice(b"'\\");
                b.push(c);
                b.push(b'\'');
                continue;
            }
        }
        if c == b'\'' {
            b.extend_from_slice(b"'\\''");
        } else {
            b.push(c);
        }
    }
    b.push(b'\'');
    out.put(&b);
}

fn generate_output(r: &mut Run, g: &mut Getopt, ctl: &Ctl, argv: &mut [Vec<u8>]) -> i32 {
    let mut exit_code = 0;
    if ctl.quiet_errors {
        g.opterr = false;
    }
    g.restart();
    let optstr = ctl.optstr.clone().unwrap_or_default();
    let mut longindex = 0usize;
    loop {
        let opt = g.next(argv, &optstr, Some(&ctl.long), &mut longindex, ctl.long_only);
        if opt == -1 {
            break;
        }
        if opt == b'?' as i32 || opt == b':' as i32 {
            exit_code = GETOPT_EXIT_CODE;
        } else if !ctl.quiet_output {
            match opt {
                0 => {
                    let lo = &ctl.long[longindex];
                    r.out.put(b" --");
                    r.out.put(&lo.name);
                    if lo.has_arg != NO {
                        let a = g.optarg.clone().unwrap_or_default();
                        print_normalized(&mut r.out, ctl, &a);
                    }
                }
                1 => {
                    let a = g.optarg.clone().unwrap_or_default();
                    print_normalized(&mut r.out, ctl, &a);
                }
                _ => {
                    let c = opt as u8;
                    r.out.put(&[b' ', b'-', c]);
                    if let Some(k) = optstr.iter().position(|&x| x == c) {
                        if optstr.get(k + 1) == Some(&b':') {
                            let a = g.optarg.clone().unwrap_or_default();
                            print_normalized(&mut r.out, ctl, &a);
                        }
                    }
                }
            }
        }
    }
    if !ctl.quiet_output {
        r.out.put(b" --");
        let mut i = g.optind;
        while i < argv.len() {
            print_normalized(&mut r.out, ctl, &argv[i]);
            i += 1;
        }
        r.out.byte(b'\n');
    }
    exit_code
}

fn add_short_options(ctl: &mut Ctl, o: &[u8]) {
    if o.first() != Some(&b'+') && std::env::var_os("POSIXLY_CORRECT").is_some() {
        let mut v = b"+".to_vec();
        v.extend_from_slice(o);
        ctl.optstr = Some(v);
    } else {
        ctl.optstr = Some(o.to_vec());
    }
}

/// add_long_options: separa por vírgula, espaço, tab e quebra de linha (strtok).
fn add_long_options(r: &mut Run, ctl: &mut Ctl, o: &[u8]) {
    let delim = |c: u8| c == b',' || c == b' ' || c == b'\t' || c == b'\n';
    let mut i = 0;
    while i < o.len() {
        while i < o.len() && delim(o[i]) {
            i += 1;
        }
        if i >= o.len() {
            break;
        }
        let st = i;
        while i < o.len() && !delim(o[i]) {
            i += 1;
        }
        let mut tok = o[st..i].to_vec();
        let len = tok.len();
        let mut has = NO;
        if tok[len - 1] == b':' {
            // com len 1 o C lê o byte de antes do token, que nunca é ':' (é '\0', um
            // delimitador, 'l' ou '='): então ':' sozinho é sempre "opção vazia".
            let prev = if len >= 2 { tok[len - 2] } else { 0 };
            if prev == b':' {
                tok.truncate(len - 2);
                has = OPT;
            } else {
                tok.truncate(len - 1);
                has = REQ;
            }
            if tok.is_empty() {
                r.parse_error(Some("empty long option after -l or --long argument"));
            }
        }
        ctl.long.push(LongOpt { name: tok, has_arg: has, flag: true, val: ctl.long.len() as i32 });
        i += 1;
    }
}

fn shell_type(r: &mut Run, s: &[u8]) -> Shell {
    match s {
        b"bash" | b"sh" => Shell::Bash,
        b"tcsh" | b"csh" => Shell::Tcsh,
        _ => r.parse_error(Some("unknown shell after -s or --shell argument")),
    }
}

const USAGE: &str = "\nUsage:\n %1 <optstring> <parameters>\n %1 [options] [--] <optstring> <parameters>\n %1 [options] -o|--options <optstring> [options] [--] <parameters>\n\nParse command options.\n\nOptions:\n -a, --alternative             allow long options starting with single -\n -l, --longoptions <longopts>  the long options to be recognized\n -n, --name <progname>         the name under which errors are reported\n -o, --options <optstring>     the short options to be recognized\n -q, --quiet                   disable error reporting by getopt(3)\n -Q, --quiet-output            no normal output\n -s, --shell <shell>           set quoting conventions to those of <shell>\n -T, --test                    test for getopt(1) version\n -u, --unquoted                do not quote the output\n\n -h, --help                    display this help\n -V, --version                 display version\n\nFor more details see getopt(1).\n";

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let mut r = Run { out: Out::new(), prog: prog.clone() };
    let mut ctl = Ctl { shell: Shell::Bash, optstr: None, name: None, long: Vec::new(), quiet_errors: false, quiet_output: false, quote: true, long_only: false };
    let compatible = std::env::var_os("GETOPT_COMPATIBLE").is_some();
    let argc = argv.len();
    if argc == 1 {
        if compatible {
            r.out.put(b" --\n");
            r.exit(0);
        }
        r.parse_error(Some("missing optstring argument"));
    }
    if argv[1].first() != Some(&b'-') || compatible {
        ctl.quote = false;
        let a = &argv[1];
        let k = a.iter().position(|&c| c != b'-' && c != b'+').unwrap_or(a.len());
        ctl.optstr = Some(a[k..].to_vec());
        argv[1] = argv[0].clone();
        let mut g = Getopt::new();
        let code = generate_output(&mut r, &mut g, &ctl, &mut argv[1..]);
        r.exit(code);
    }

    let longopts = vec![
        LongOpt::new("options", REQ, b'o' as i32),
        LongOpt::new("longoptions", REQ, b'l' as i32),
        LongOpt::new("quiet", NO, b'q' as i32),
        LongOpt::new("quiet-output", NO, b'Q' as i32),
        LongOpt::new("shell", REQ, b's' as i32),
        LongOpt::new("test", NO, b'T' as i32),
        LongOpt::new("unquoted", NO, b'u' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("alternative", NO, b'a' as i32),
        LongOpt::new("name", REQ, b'n' as i32),
        LongOpt::new("version", NO, b'V' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0usize;
    loop {
        let opt = g.next(&mut argv, b"+ao:l:n:qQs:TuhV", Some(&longopts), &mut li, false);
        if opt == -1 {
            break;
        }
        let optarg = g.optarg.clone().unwrap_or_default();
        match opt as u8 {
            b'a' => ctl.long_only = true,
            b'o' => add_short_options(&mut ctl, &optarg),
            b'l' => add_long_options(&mut r, &mut ctl, &optarg),
            b'n' => ctl.name = Some(optarg),
            b'q' => ctl.quiet_errors = true,
            b'Q' => ctl.quiet_output = true,
            b's' => ctl.shell = shell_type(&mut r, &optarg),
            b'T' => r.exit(TEST_EXIT_CODE),
            b'u' => ctl.quote = false,
            b'V' => {
                r.out.put(&prog);
                r.out.put(b" from util-linux 2.39.3 (nula-utillinux 0.1.0)\n");
                r.exit(0);
            }
            b'h' => {
                let u = USAGE.replace("%1", &String::from_utf8_lossy(&prog));
                r.out.put(u.as_bytes());
                r.exit(0);
            }
            _ => r.parse_error(None),
        }
    }
    let mut optind = g.optind;
    if ctl.optstr.is_none() {
        if optind >= argc {
            r.parse_error(Some("missing optstring argument"));
        }
        let o = argv[optind].clone();
        add_short_options(&mut ctl, &o);
        optind += 1;
    }
    argv[optind - 1] = match &ctl.name {
        Some(n) => n.clone(),
        None => argv[0].clone(),
    };
    let mut g2 = Getopt::new();
    let code = generate_output(&mut r, &mut g2, &ctl, &mut argv[optind - 1..]);
    r.exit(code)
}

