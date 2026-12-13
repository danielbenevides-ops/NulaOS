//! cal(1) do util-linux (misc-utils/cal.c). Licença BSD-4-Clause-UC (Universidade da
//! Califórnia, Kim Letkeman), igual ao original.
//!
//! Segue o cal 2.41.4; com NULA_UL_COMPAT=2.39 faz como o 2.39 (só muda o `--week`).
//! O Rust só cuida do caso sem cores: stdout que não é terminal e `--color` ausente, `auto` ou
//! `never`, e locale de datas C/POSIX/C.UTF-8 (nomes de mês e de dia em inglês, semana
//! começando no domingo). Passa pro C: terminal no stdout, outras cores, outro locale, `-h`,
//! `-V`, `-c` que não seja um número simples (até 1000), `-n` acima de 10000, um argumento só
//! que não é número nem nome de mês (o C entende datas como "now", "2024-01-15", "+3d"...),
//! TERMINAL_COLORS_DEBUG, e o caso em que o mês inicial sai do intervalo 1-12 (o C lê fora do
//! vetor de nomes).

use crate::comum::{eprint_bytes, fim, repassa_c, short_name, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};
use crate::numeros::{str2num_or_err, str2unum_or_err};

const GREGORIAN: i32 = i32::MIN;
const ISO: i32 = i32::MIN;
const GB1752: i32 = 1752;
const JULIAN: i32 = i32::MAX;

const SUNDAY: i32 = 0;
const MONDAY: i32 = 1;
const WEDNESDAY: i32 = 3;
const FRIDAY: i32 = 5;
const DAYS_IN_WEEK: i32 = 7;
const NONEDAY: i32 = 8;

const JANUARY: i32 = 1;
const MARCH: i32 = 3;
const DECEMBER: i32 = 12;
const REFORMATION_MONTH: i32 = 9;
const NUMBER_MISSING_DAYS: i32 = 11;
const YDAY_AFTER_MISSING: i32 = 258;
const MONTHS_IN_YEAR: i32 = 12;
const DAYS_IN_MONTH: i32 = 31;
const MAXDAYS: usize = 42;
const SPACE: i32 = -1;
const SMALLEST_YEAR: i32 = 1;
const DAY_LEN: usize = 3;
const MONTHS_IN_YEAR_ROW: i32 = 3;
const WNUM_LEN: usize = 3;
const FMT_ST_CHARS: usize = 300;
const DAY_HEADINGS: usize = (7 * DAY_LEN + 1) * 6 + 1;

const DAYS_IN_MONTH_TAB: [[i32; 13]; 2] = [
    [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
    [0, 31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
];

const WEEK_NUM_MASK: i32 = 0xff;
const WEEK_NUM_ISO: i32 = 0x100;
const WEEK_NUM_US: i32 = 0x200;

const COLUMNS_MAX_THREE: i64 = -1;
const COLUMNS_AUTO: i64 = -2;

const FULL_MONTH: [&[u8]; 12] = [
    b"January", b"February", b"March", b"April", b"May", b"June", b"July", b"August",
    b"September", b"October", b"November", b"December",
];
const ABBR_MONTH: [&[u8]; 12] = [
    b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
];
const ABDAY: [&[u8]; 7] = [b"Sun", b"Mon", b"Tue", b"Wed", b"Thu", b"Fri", b"Sat"];

struct Ctl {
    reform_year: i32,
    num_months: i32,
    span_months: bool,
    months_in_row: i32,
    weekstart: i32,
    weektype: i32,
    day_width: usize,
    week_width: usize,
    gutter_width: usize,
    req_day: i32,
    req_month: i32,
    req_year: i32,
    req_week: i32,
    req_start_month: i32,
    julian: bool,
    header_year: bool,
    header_hint: bool,
    vertical: bool,
    weekdays: [&'static [u8]; 7],
    day_headings: Vec<u8>,
}

#[derive(Clone)]
struct Mes {
    days: [i32; MAXDAYS],
    weeks: [i32; MAXDAYS / 7],
    month: i32,
    year: i32,
}

fn leap_year(ctl: &Ctl, year: i32) -> usize {
    if year <= ctl.reform_year {
        return (year % 4 == 0) as usize;
    }
    ((year % 4 == 0 && year % 100 != 0) || year % 400 == 0) as usize
}

fn day_in_year(ctl: &Ctl, mut day: i32, month: i32, year: i32) -> i32 {
    let leap = leap_year(ctl, year);
    let mut i = 1;
    while i < month {
        day = day.wrapping_add(DAYS_IN_MONTH_TAB[leap][i as usize]);
        i += 1;
    }
    day
}

fn day_in_week(ctl: &Ctl, day: i32, mut month: i32, mut year: i32) -> i32 {
    const REFORM: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    const OLD: [i64; 12] = [5, 1, 0, 3, 5, 1, 3, 6, 2, 4, 0, 2];
    if month > 0 && month - 1 >= 12 {
        month = 12;
    }
    if year != ctl.reform_year.wrapping_add(1) {
        year = year.wrapping_sub((month < MARCH) as i32);
    } else {
        year = year.wrapping_sub((month < MARCH) as i32 + 14);
    }
    let y = year as i64;
    if ctl.reform_year < year
        || (year == ctl.reform_year && REFORMATION_MONTH < month)
        || (year == ctl.reform_year && month == REFORMATION_MONTH && 13 < day)
    {
        return ((y + (year / 4) as i64 - (year / 100) as i64 + (year / 400) as i64
            + REFORM[(month - 1) as usize]
            + day as i64)
            % 7) as i32;
    }
    if year < ctl.reform_year
        || (year == ctl.reform_year && month < REFORMATION_MONTH)
        || (year == ctl.reform_year && month == REFORMATION_MONTH && day < 3)
    {
        return ((y + (year / 4) as i64 + OLD[(month - 1) as usize] + day as i64) % 7) as i32;
    }
    NONEDAY
}

fn week_number(day: i32, mut month: i32, year: i32, ctl: &Ctl) -> i32 {
    let wday = day_in_week(ctl, 1, JANUARY, year);
    let mut fday = if ctl.weektype & WEEK_NUM_ISO != 0 {
        wday + if wday >= FRIDAY { -2 } else { 5 }
    } else {
        wday + 6
    };
    if day > DAYS_IN_MONTH {
        month = JANUARY;
    }
    let yday = day_in_year(ctl, day, month, year);
    if year == ctl.reform_year && yday >= YDAY_AFTER_MISSING {
        fday -= NUMBER_MISSING_DAYS;
    }
    if yday.wrapping_add(fday) < DAYS_IN_WEEK {
        return week_number(31, DECEMBER, year.wrapping_sub(1), ctl);
    }
    if ctl.weektype == WEEK_NUM_ISO && yday >= 363 && {
        let a = day_in_week(ctl, day, month, year);
        let b = day_in_week(ctl, 31, DECEMBER, year);
        (MONDAY..=WEDNESDAY).contains(&a) && (MONDAY..=WEDNESDAY).contains(&b)
    } {
        return week_number(1, JANUARY, year.wrapping_add(1), ctl);
    }
    yday.wrapping_add(fday) / DAYS_IN_WEEK
}

fn week_to_day(ctl: &Ctl) -> i32 {
    let wday = day_in_week(ctl, 1, JANUARY, ctl.req_year);
    let mut yday = ctl.req_week * DAYS_IN_WEEK - wday;
    if ctl.req_year == ctl.reform_year && yday >= YDAY_AFTER_MISSING {
        yday += NUMBER_MISSING_DAYS;
    }
    if ctl.weektype & WEEK_NUM_ISO != 0 {
        yday -= if wday >= FRIDAY { -2 } else { 5 };
    } else {
        yday -= 6;
    }
    if yday <= 0 {
        return 1;
    }
    yday
}

/// mbsalign com cadeia ASCII, num buffer de `dest_size` bytes (contando o NUL).
/// Devolve (bytes escritos, valor de retorno do mbsalign).
fn alinha(s: &[u8], width: usize, centro: bool, dest_size: usize, dest: &mut Vec<u8>) -> usize {
    let mut n_cols = s.len();
    if n_cols > width {
        n_cols = width;
    }
    let n_spaces = width.saturating_sub(n_cols);
    let ret = n_cols + n_spaces;
    if dest_size != 0 {
        let cap = dest_size - 1;
        let (ini, fim) = if centro { (n_spaces / 2 + n_spaces % 2, n_spaces / 2) } else { (0, n_spaces) };
        let mut usado = 0;
        let n = ini.min(cap);
        dest.extend(std::iter::repeat(b' ').take(n));
        usado += n;
        let n = n_cols.min(cap - usado);
        dest.extend_from_slice(&s[..n]);
        usado += n;
        let n = fim.min(cap - usado);
        dest.extend(std::iter::repeat(b' ').take(n));
    }
    ret
}

fn center(o: &mut Vec<u8>, s: &[u8], len: usize, separate: usize) {
    alinha(s, len, true, FMT_ST_CHARS, o);
    o.extend(std::iter::repeat(b' ').take(separate));
}

fn left(o: &mut Vec<u8>, s: &[u8], len: usize, separate: usize) {
    alinha(s, len, false, FMT_ST_CHARS, o);
    o.extend(std::iter::repeat(b' ').take(separate));
}

fn esp(o: &mut Vec<u8>, n: usize) {
    o.extend(std::iter::repeat(b' ').take(n));
}

fn num(o: &mut Vec<u8>, w: usize, n: i32) {
    use std::io::Write;
    let _ = write!(o, "{:>w$}", n, w = w);
}

fn ano4(y: i32) -> Vec<u8> {
    // printf("%04d")
    format!("{:04}", y).into_bytes()
}

fn headers_init(ctl: &mut Ctl) {
    let year_len = ano4(ctl.req_year).len();
    let mut dh: Vec<u8> = Vec::new();
    for i in 0..7 {
        let space_left = DAY_HEADINGS - dh.len();
        if i > 0 && space_left > 0 {
            dh.push(b' ');
        }
        let space_left = DAY_HEADINGS - dh.len();
        if space_left <= ctl.day_width - 1 {
            break;
        }
        alinha(ctl.weekdays[i], ctl.day_width - 1, true, space_left, &mut dh);
    }
    ctl.day_headings = dh;
    for m in FULL_MONTH.iter() {
        if ctl.week_width < m.len() + year_len {
            ctl.header_hint = true;
        }
    }
}

fn cal_fill_month(m: &mut Mes, ctl: &Ctl) {
    let mut first_week_day = day_in_week(ctl, 1, m.month, m.year);
    let mut j = if ctl.julian { day_in_year(ctl, 1, m.month, m.year) } else { 1 };
    let mut month_days = j + DAYS_IN_MONTH_TAB[leap_year(ctl, m.year)][m.month as usize];
    let mut weeklines = 0;
    if ctl.weekstart != 0 {
        first_week_day -= ctl.weekstart;
        if first_week_day < 0 {
            first_week_day = DAYS_IN_WEEK - ctl.weekstart;
        }
        month_days += ctl.weekstart - 1;
    }
    for i in 0..MAXDAYS {
        if 0 < first_week_day {
            m.days[i] = SPACE;
            first_week_day -= 1;
            continue;
        }
        if j < month_days {
            if m.year == ctl.reform_year && m.month == REFORMATION_MONTH && (j == 3 || j == 247) {
                j += NUMBER_MISSING_DAYS;
            }
            m.days[i] = j;
            j += 1;
            continue;
        }
        m.days[i] = SPACE;
        weeklines += 1;
    }
    if ctl.weektype != 0 {
        let mut weeknum = week_number(1, m.month, m.year, ctl);
        let mut weeklines = (MAXDAYS / 7) as i32 - weeklines / DAYS_IN_WEEK;
        for i in 0..MAXDAYS / 7 {
            if 0 < weeklines {
                if 52 < weeknum {
                    weeknum = week_number(m.days[i * 7], m.month, m.year, ctl);
                }
                m.weeks[i] = weeknum;
                weeknum = weeknum.wrapping_add(1);
            } else {
                m.weeks[i] = SPACE;
            }
            weeklines -= 1;
        }
    }
}

fn cal_output_header(o: &mut Vec<u8>, ms: &[Mes], ctl: &Ctl) {
    let n = ms.len();
    if ctl.header_hint || ctl.header_year {
        for (k, m) in ms.iter().enumerate() {
            center(o, FULL_MONTH[(m.month - 1) as usize], ctl.week_width, if k + 1 == n { 0 } else { ctl.gutter_width });
        }
        if !ctl.header_year {
            o.push(b'\n');
            for (k, m) in ms.iter().enumerate() {
                center(o, &ano4(m.year), ctl.week_width, if k + 1 == n { 0 } else { ctl.gutter_width });
            }
        }
    } else {
        for (k, m) in ms.iter().enumerate() {
            let mut s = FULL_MONTH[(m.month - 1) as usize].to_vec();
            s.push(b' ');
            s.extend_from_slice(&ano4(m.year));
            center(o, &s, ctl.week_width, if k + 1 == n { 0 } else { ctl.gutter_width });
        }
    }
    o.push(b'\n');
    for k in 0..n {
        if ctl.weektype != 0 {
            esp(o, if ctl.julian { ctl.day_width - 1 } else { ctl.day_width });
        }
        o.extend_from_slice(&ctl.day_headings);
        if k + 1 != n {
            esp(o, ctl.gutter_width);
        }
    }
    o.push(b'\n');
}

fn cal_vert_output_header(o: &mut Vec<u8>, ms: &[Mes], ctl: &Ctl) {
    let month_width = ctl.day_width * (MAXDAYS / 7);
    esp(o, ctl.day_width + 1);
    if ctl.header_hint || ctl.header_year {
        for m in ms {
            left(o, FULL_MONTH[(m.month - 1) as usize], month_width, ctl.gutter_width);
        }
        if !ctl.header_year {
            o.push(b'\n');
            esp(o, ctl.day_width + 1);
            for m in ms {
                left(o, &ano4(m.year), month_width, ctl.gutter_width);
            }
        }
    } else {
        for m in ms {
            let mut s = FULL_MONTH[(m.month - 1) as usize].to_vec();
            s.push(b' ');
            s.extend_from_slice(&ano4(m.year));
            left(o, &s, month_width, ctl.gutter_width);
        }
    }
    o.push(b'\n');
}

// Sem cores, o dia pedido nunca é destacado (req.day = 0) e cada número sai com "%*d".
fn cal_output_months(o: &mut Vec<u8>, ms: &[Mes], ctl: &Ctl) {
    let n = ms.len();
    for week_line in 0..MAXDAYS / 7 {
        for (k, m) in ms.iter().enumerate() {
            let mut skip;
            if ctl.weektype != 0 {
                if 0 < m.weeks[week_line] {
                    num(o, 2, m.weeks[week_line]);
                } else {
                    esp(o, 2);
                }
                skip = ctl.day_width;
            } else {
                skip = ctl.day_width - 1;
            }
            for d in 7 * week_line..7 * week_line + 7 {
                if 0 < m.days[d] {
                    num(o, skip, m.days[d]);
                } else {
                    esp(o, skip);
                }
                if skip < ctl.day_width {
                    skip += 1;
                }
            }
            if k + 1 != n {
                esp(o, ctl.gutter_width);
            }
        }
        o.push(b'\n');
    }
}

fn cal_vert_output_months(o: &mut Vec<u8>, ms: &[Mes], ctl: &Ctl) {
    let n = ms.len();
    let skip = ctl.day_width;
    for i in 0..7 {
        left(o, ctl.weekdays[i], ctl.day_width - 1, 0);
        for (k, m) in ms.iter().enumerate() {
            for week in 0..MAXDAYS / 7 {
                let d = i + 7 * week;
                if 0 < m.days[d] {
                    num(o, skip, m.days[d]);
                } else {
                    esp(o, skip);
                }
            }
            if k + 1 != n {
                esp(o, ctl.gutter_width);
            }
        }
        o.push(b'\n');
    }
    if ctl.weektype == 0 {
        return;
    }
    esp(o, ctl.day_width - 1);
    for (k, m) in ms.iter().enumerate() {
        for week in 0..MAXDAYS / 7 {
            if 0 < m.weeks[week] {
                num(o, skip, m.weeks[week]);
            } else {
                esp(o, skip);
            }
        }
        if k + 1 != n {
            esp(o, ctl.gutter_width);
        }
    }
    o.push(b'\n');
}

/// Mês e ano do primeiro mês mostrado (o mesmo cálculo do monthly() do C).
fn mes_inicial(ctl: &Ctl) -> (i32, i32) {
    let mut month = if ctl.req_start_month != 0 { ctl.req_start_month } else { ctl.req_month };
    let mut year = ctl.req_year;
    if ctl.span_months {
        let mut new_month = month - ctl.num_months / 2;
        if new_month < 1 {
            new_month *= -1;
            year = year.wrapping_sub(new_month / MONTHS_IN_YEAR + 1);
            if new_month > MONTHS_IN_YEAR {
                new_month %= MONTHS_IN_YEAR;
            }
            month = MONTHS_IN_YEAR - new_month;
        } else {
            month = new_month;
        }
    }
    (month, year)
}

fn monthly(out: &mut Out, ctl: &Ctl) {
    let (mut month, mut year) = mes_inicial(ctl);
    let mir = ctl.months_in_row;
    let rows = (ctl.num_months - 1) / mir;
    let vazio = Mes { days: [0; MAXDAYS], weeks: [0; MAXDAYS / 7], month: 0, year: 0 };
    let mut o: Vec<u8> = Vec::with_capacity(4096);
    for i in 0..rows + 1 {
        let mut qtd = mir;
        if i == rows && ctl.num_months % mir > 0 {
            qtd = ctl.num_months % mir;
        }
        let mut ms: Vec<Mes> = Vec::with_capacity(qtd as usize);
        for _ in 0..qtd {
            let mut m = vazio.clone();
            m.month = month;
            month += 1;
            m.year = year;
            if MONTHS_IN_YEAR < month {
                year = year.wrapping_add(1);
                month = 1;
            }
            cal_fill_month(&mut m, ctl);
            ms.push(m);
        }
        if ctl.vertical {
            if i > 0 {
                o.push(b'\n');
            }
            cal_vert_output_header(&mut o, &ms, ctl);
            cal_vert_output_months(&mut o, &ms, ctl);
        } else {
            cal_output_header(&mut o, &ms, ctl);
            cal_output_months(&mut o, &ms, ctl);
        }
        if o.len() >= 4096 {
            out.put(&o);
            o.clear();
        }
    }
    out.put(&o);
}

fn yearly(out: &mut Out, ctl: &Ctl) {
    let mir = ctl.months_in_row as usize;
    let year_width = mir * ctl.week_width + (mir - 1) * ctl.gutter_width;
    if ctl.header_year {
        let mut o = Vec::new();
        center(&mut o, &ano4(ctl.req_year), year_width, 0);
        o.extend_from_slice(b"\n\n");
        out.put(&o);
    }
    monthly(out, ctl);
}

fn monthname_to_number(name: &[u8]) -> i32 {
    for (i, m) in FULL_MONTH.iter().enumerate() {
        if m.eq_ignore_ascii_case(name) {
            return i as i32 + 1;
        }
    }
    for (i, m) in ABBR_MONTH.iter().enumerate() {
        if m.eq_ignore_ascii_case(name) {
            return i as i32 + 1;
        }
    }
    -libc::EINVAL
}

fn isdigit_string(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|c| c.is_ascii_digit())
}

/// Locale de datas que o Rust sabe imitar: C, POSIX ou C.qualquer-coisa (C.UTF-8).
fn locale_c() -> bool {
    let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let v = get("LC_ALL").or_else(|| get("LC_TIME")).or_else(|| get("LANG"));
    match v {
        None => true,
        Some(v) => {
            let v = v.as_encoded_bytes();
            v == b"C" || v == b"POSIX" || v.starts_with(b"C.")
        }
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let compat = crate::scols::compat239();
    if unsafe { libc::isatty(1) } == 1 || !locale_c() || std::env::var_os("TERMINAL_COLORS_DEBUG").is_some() {
        repassa_c("cal", &orig);
    }
    let mut out = Out::new();
    let mut ctl = Ctl {
        reform_year: 1752,
        num_months: 0,
        span_months: false,
        months_in_row: 0,
        weekstart: SUNDAY,
        weektype: 0,
        day_width: DAY_LEN,
        week_width: 0,
        gutter_width: 2,
        req_day: 0,
        req_month: 0,
        req_year: 0,
        req_week: 0,
        req_start_month: 0,
        julian: false,
        header_year: false,
        header_hint: false,
        vertical: false,
        weekdays: [b""; 7],
        day_headings: Vec::new(),
    };
    let (mut yflag, mut big_y) = (false, false);
    let mut cols: i64 = COLUMNS_MAX_THREE;
    const OPT_COLOR: i32 = 256;
    const OPT_ISO: i32 = 257;
    const OPT_REFORM: i32 = 258;
    let longopts = [
        LongOpt::new("one", NO, b'1' as i32),
        LongOpt::new("three", NO, b'3' as i32),
        LongOpt::new("sunday", NO, b's' as i32),
        LongOpt::new("monday", NO, b'm' as i32),
        LongOpt::new("julian", NO, b'j' as i32),
        LongOpt::new("months", REQ, b'n' as i32),
        LongOpt::new("span", NO, b'S' as i32),
        LongOpt::new("year", NO, b'y' as i32),
        LongOpt::new("week", OPT, b'w' as i32),
        LongOpt::new("color", OPT, OPT_COLOR),
        LongOpt::new("reform", REQ, OPT_REFORM),
        LongOpt::new("iso", NO, OPT_ISO),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("twelve", NO, b'Y' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("vertical", NO, b'v' as i32),
        LongOpt::new("columns", REQ, b'c' as i32),
    ];
    let errx = |out: &mut Out, msg: &[u8]| -> ! {
        let mut m = prog.clone();
        m.extend_from_slice(b": ");
        m.extend_from_slice(msg);
        m.push(b'\n');
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    // err_exclusive_options com { 'Y','n','y' }
    let mut excl_st: i32 = 0;
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let ch = g.next(&mut argv, b"13mjn:sSywYvc:Vh", Some(&longopts), &mut li, false);
        if ch == -1 {
            break;
        }
        if ch == b'Y' as i32 || ch == b'n' as i32 || ch == b'y' as i32 {
            if excl_st == 0 {
                excl_st = ch;
            } else if excl_st != ch {
                let mut m = prog.clone();
                m.extend_from_slice(b": mutually exclusive arguments: --twelve --months --year\n");
                eprint_bytes(&m);
                fim(&mut out, &prog, 1, 1);
            }
        }
        let arg = g.optarg.clone();
        match ch {
            c if c == b'1' as i32 => ctl.num_months = 1,
            c if c == b'3' as i32 => {
                ctl.num_months = 3;
                ctl.span_months = true;
            }
            c if c == b's' as i32 => ctl.weekstart = SUNDAY,
            c if c == b'm' as i32 => ctl.weekstart = MONDAY,
            c if c == b'j' as i32 => {
                ctl.julian = true;
                ctl.day_width = DAY_LEN + 1;
            }
            c if c == b'y' as i32 => yflag = true,
            c if c == b'Y' as i32 => big_y = true,
            c if c == b'n' as i32 => {
                let v = str2unum_or_err(&mut out, &prog, arg.as_deref().unwrap_or(b""), 10, b"invalid month argument", u32::MAX as u64);
                if v > 10000 {
                    repassa_c("cal", &orig);
                }
                ctl.num_months = v as i32;
            }
            c if c == b'S' as i32 => ctl.span_months = true,
            c if c == b'w' as i32 => {
                if let Some(a) = arg {
                    let mut a: &[u8] = &a;
                    if !compat && a.first() == Some(&b'=') {
                        a = &a[1..];
                    }
                    ctl.req_week = str2num_or_err(&mut out, &prog, a, 10, b"invalid week argument", i32::MIN as i64, i32::MAX as i64) as i32;
                    if ctl.req_week < 1 || 54 < ctl.req_week {
                        errx(&mut out, b"illegal week value: use 1-54");
                    }
                }
                ctl.weektype = WEEK_NUM_US;
            }
            OPT_COLOR => {
                // auto e never sem terminal dão "sem cores"; o resto (always, erro) vai pro C
                if let Some(a) = arg {
                    if a != b"auto" && a != b"never" {
                        repassa_c("cal", &orig);
                    }
                }
            }
            OPT_REFORM => {
                let a = arg.unwrap_or_default();
                let a0 = a.split(|&c| c == 0).next().unwrap_or(&[]);
                ctl.reform_year = if a0.eq_ignore_ascii_case(b"gregorian") {
                    GREGORIAN
                } else if a0.eq_ignore_ascii_case(b"iso") {
                    ISO
                } else if a0.eq_ignore_ascii_case(b"1752") {
                    GB1752
                } else if a0.eq_ignore_ascii_case(b"julian") {
                    JULIAN
                } else {
                    let mut m = b"invalid --reform value: '".to_vec();
                    m.extend_from_slice(a0);
                    m.push(b'\'');
                    errx(&mut out, &m);
                };
            }
            OPT_ISO => ctl.reform_year = ISO,
            c if c == b'v' as i32 => ctl.vertical = true,
            c if c == b'c' as i32 => {
                let a = arg.unwrap_or_default();
                if a == b"auto" {
                    cols = COLUMNS_AUTO;
                } else {
                    // strtosize: só número decimal simples (sem sufixo, sem 0 na frente, até 1000)
                    let simples = isdigit_string(&a) && (a == b"0" || a[0] != b'0') && a.len() <= 4;
                    let v: i64 = if simples { std::str::from_utf8(&a).unwrap().parse().unwrap() } else { 0 };
                    if !simples || v > 1000 {
                        repassa_c("cal", &orig);
                    }
                    cols = v;
                }
            }
            c if c == b'V' as i32 || c == b'h' as i32 => repassa_c("cal", &orig),
            _ => tryhelp(&mut out),
        }
    }
    let args: Vec<Vec<u8>> = argv[g.optind..].to_vec();
    let mut argc = args.len();
    let mut ai = 0usize;

    if ctl.weektype != 0 {
        ctl.weektype = ctl.req_week & WEEK_NUM_MASK;
        ctl.weektype |= if ctl.weekstart == MONDAY { WEEK_NUM_ISO } else { WEEK_NUM_US };
        ctl.week_width = ctl.day_width * 7 + WNUM_LEN;
    } else {
        ctl.week_width = ctl.day_width * 7;
    }
    ctl.week_width -= 1;

    if argc == 1 && !isdigit_string(&args[0]) {
        // o C tenta antes ler como data (parse_timestamp); nome de mês nunca é data válida
        let m = monthname_to_number(&args[0]);
        if m <= 0 {
            repassa_c("cal", &orig);
        }
        ctl.req_month = m;
        argc = 0;
    }
    let mut now: libc::time_t = 0;
    unsafe { libc::time(&mut now) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };

    let arg_or_vazio = |i: usize| -> &[u8] { args[i].split(|&c| c == 0).next().unwrap_or(&[]) };
    match argc {
        1..=3 => {
            if argc == 3 {
                ctl.req_day = str2num_or_err(&mut out, &prog, arg_or_vazio(ai), 10, b"illegal day value", i32::MIN as i64, i32::MAX as i64) as i32;
                ai += 1;
                if ctl.req_day < 1 || DAYS_IN_MONTH < ctl.req_day {
                    errx(&mut out, format!("illegal day value: use 1-{}", DAYS_IN_MONTH).as_bytes());
                }
            }
            if argc >= 2 {
                let a = arg_or_vazio(ai);
                if a.first().map_or(false, |c| c.is_ascii_digit()) {
                    ctl.req_month = str2num_or_err(&mut out, &prog, a, 10, b"illegal month value: use 1-12", i32::MIN as i64, i32::MAX as i64) as i32;
                    ai += 1;
                } else {
                    ctl.req_month = monthname_to_number(a);
                    if ctl.req_month < 0 {
                        let mut m = b"unknown month name: ".to_vec();
                        m.extend_from_slice(a);
                        errx(&mut out, &m);
                    }
                    ai += 1;
                }
                if ctl.req_month < 1 || MONTHS_IN_YEAR < ctl.req_month {
                    errx(&mut out, b"illegal month value: use 1-12");
                }
            }
            ctl.req_year = str2num_or_err(&mut out, &prog, arg_or_vazio(ai), 10, b"illegal year value", i32::MIN as i64, i32::MAX as i64) as i32;
            if ctl.req_year < SMALLEST_YEAR {
                errx(&mut out, b"illegal year value: use positive integer");
            }
            if ctl.req_year == JULIAN {
                errx(&mut out, b"illegal year value");
            }
            if ctl.req_day != 0 {
                let dm = DAYS_IN_MONTH_TAB[leap_year(&ctl, ctl.req_year)][ctl.req_month as usize];
                if ctl.req_day > dm {
                    errx(&mut out, format!("illegal day value: use 1-{}", dm).as_bytes());
                }
                ctl.req_day = day_in_year(&ctl, ctl.req_day, ctl.req_month, ctl.req_year);
            } else if tm.tm_year + 1900 == ctl.req_year {
                ctl.req_day = tm.tm_yday + 1;
            }
            if ctl.req_month == 0 && ctl.req_week == 0 {
                ctl.req_month = tm.tm_mon + 1;
                if ctl.num_months == 0 {
                    yflag = true;
                }
            }
        }
        0 => {
            if compat {
                ctl.req_day = tm.tm_yday + 1;
                if ctl.req_month == 0 {
                    ctl.req_month = tm.tm_mon + 1;
                }
            } else if ctl.req_week == 0 {
                ctl.req_day = tm.tm_yday + 1;
                if ctl.req_month == 0 {
                    ctl.req_month = tm.tm_mon + 1;
                }
            }
            ctl.req_year = tm.tm_year + 1900;
        }
        _ => {
            let mut m = prog.clone();
            m.extend_from_slice(b": bad usage\n");
            eprint_bytes(&m);
            tryhelp(&mut out);
        }
    }

    if 0 < ctl.req_week {
        let mut yday = week_to_day(&ctl);
        let leap = leap_year(&ctl, ctl.req_year);
        let mut m = 1;
        let msg = format!("illegal week value: year {} doesn't have week {}", ctl.req_year, ctl.req_week);
        if yday < 1 {
            errx(&mut out, msg.as_bytes());
        }
        while m <= DECEMBER && yday > DAYS_IN_MONTH_TAB[leap][m as usize] {
            yday -= DAYS_IN_MONTH_TAB[leap][m as usize];
            m += 1;
        }
        if DECEMBER < m && ctl.weektype & WEEK_NUM_ISO != 0 {
            if ctl.req_week != week_number(31, DECEMBER, ctl.req_year.wrapping_sub(1), &ctl) {
                errx(&mut out, msg.as_bytes());
            }
        }
        if ctl.req_month == 0 {
            ctl.req_month = if MONTHS_IN_YEAR < m { 1 } else { m };
        }
    }

    for i in 0..7 {
        ctl.weekdays[i] = ABDAY[((i as i32 + ctl.weekstart) % 7) as usize];
    }
    headers_init(&mut ctl);

    // colors_init devolve 0 (sem terminal e sem --color=always)
    ctl.req_day = 0;
    ctl.weektype &= !WEEK_NUM_MASK;

    if yflag || big_y {
        ctl.gutter_width = 3;
        if ctl.num_months == 0 {
            ctl.num_months = MONTHS_IN_YEAR;
        }
        if yflag {
            ctl.req_start_month = 1;
            ctl.header_year = true;
        }
    }
    if ctl.vertical {
        ctl.gutter_width = 1;
    }
    if ctl.num_months > 1 && ctl.months_in_row == 0 {
        ctl.months_in_row = MONTHS_IN_YEAR_ROW;
        if cols > 0 {
            ctl.months_in_row = cols as i32;
        }
        // stdout não é terminal: o -c auto não muda nada
    } else if ctl.months_in_row == 0 {
        ctl.months_in_row = 1;
    }
    if ctl.num_months == 0 {
        ctl.num_months = 1;
    }
    let (m0, _) = mes_inicial(&ctl);
    if !(1..=12).contains(&m0) {
        repassa_c("cal", &orig);
    }
    if yflag || big_y {
        yearly(&mut out, &ctl);
    } else {
        monthly(&mut out, &ctl);
    }
    fim(&mut out, &prog, 0, 1)
}
