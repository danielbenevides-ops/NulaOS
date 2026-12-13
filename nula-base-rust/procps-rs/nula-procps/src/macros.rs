//! Macros de saída do crate (entram com #[macro_use] antes dos outros módulos).
#![allow(unused_macros)]

// eprint!/eprintln! do crate todo: o da std dá panic se o stderr falha (2>/dev/full), e o C só
// segue em frente e sai com 1 no fim. Ver cio::err_raw.
macro_rules! eprint {
    ($($t:tt)*) => { $crate::cio::err_raw(format!($($t)*).as_bytes()) };
}
macro_rules! eprintln {
    () => { $crate::cio::err_raw(b"\n") };
    ($($t:tt)*) => {{
        let mut s = format!($($t)*);
        s.push('\n');
        $crate::cio::err_raw(s.as_bytes());
    }};
}
// print!/println! (só free, uptime e vmstat usam) vão pro stdout da libc, como no C: assim o
// buffer, o /dev/full e o stdout fechado dão o mesmo "write error" que o close_stdout do C.
macro_rules! print {
    ($($t:tt)*) => { $crate::cio::out(format!($($t)*).as_bytes()) };
}
macro_rules! println {
    () => { $crate::cio::out(b"\n") };
    ($($t:tt)*) => {{
        let mut s = format!($($t)*);
        s.push('\n');
        $crate::cio::out(s.as_bytes());
    }};
}
