//! Afinidade e prioridade de processo, estilo Process Lasso, mas só enquanto o processo vive:
//! nada fica gravado no Windows. Fechou o jogo, acabou.
//! O 4600G tem 2 CCX (3 núcleos e 4 MB de L3 cada). Os grupos vêm do próprio Windows
//! (quais processadores lógicos dividem o mesmo cache L3), então funciona em qualquer Ryzen.

#[cfg_attr(not(windows), allow(dead_code))]
/// Lê o buffer de GetLogicalProcessorInformationEx(RelationCache) e devolve a máscara de cada L3.
pub fn ccx_de_bytes(b: &[u8]) -> Vec<u64> {
    let mut v = Vec::new();
    let mut i = 0;
    while i + 8 <= b.len() {
        let rel = u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let tam = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        if tam < 8 || i + tam > b.len() { break; }
        // CACHE_RELATIONSHIP: Level(8) Assoc(9) LineSize(10) CacheSize(12) Type(16) Reserved(20..38) GroupCount(38) GroupMask(40)
        if rel == 2 && tam >= 48 && b[i + 8] == 3 {
            let tipo = u32::from_le_bytes(b[i + 16..i + 20].try_into().unwrap());
            let mascara = u64::from_le_bytes(b[i + 40..i + 48].try_into().unwrap());
            if (tipo == 0 || tipo == 1) && mascara != 0 && !v.contains(&mascara) { v.push(mascara); }
        }
        i += tam;
    }
    v.sort();
    v
}

pub fn prioridade(nome: &str) -> Result<u32, String> {
    Ok(match nome {
        "alta" => 0x80,
        "acima" => 0x8000,
        "normal" => 0x20,
        "abaixo" => 0x4000,
        "baixa" => 0x40,
        _ => return Err(format!("prioridade {nome} não existe (alta, acima, normal, abaixo, baixa)")),
    })
}

pub fn mostrar_mascara(m: u64) -> String {
    let l: Vec<String> = (0..64).filter(|i| m >> i & 1 == 1).map(|i| i.to_string()).collect();
    format!("processadores {}", l.join(","))
}

#[cfg(windows)]
mod win {
    type H = *mut core::ffi::c_void;
    #[repr(C)]
    struct Entrada { tam: u32, uso: u32, pid: u32, heap: usize, modulo: u32, threads: u32, pai: u32, prio: i32, flags: u32, nome: [u16; 260] }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalProcessorInformationEx(rel: u32, buf: *mut u8, tam: *mut u32) -> i32;
        fn CreateToolhelp32Snapshot(f: u32, pid: u32) -> H;
        fn Process32FirstW(s: H, e: *mut Entrada) -> i32;
        fn Process32NextW(s: H, e: *mut Entrada) -> i32;
        fn OpenProcess(acesso: u32, herdar: i32, pid: u32) -> H;
        fn SetProcessAffinityMask(p: H, m: usize) -> i32;
        fn SetPriorityClass(p: H, c: u32) -> i32;
        fn CloseHandle(h: H) -> i32;
    }
    pub fn ccx() -> Vec<u64> {
        let mut tam = 0u32;
        unsafe { GetLogicalProcessorInformationEx(2, std::ptr::null_mut(), &mut tam) };
        if tam == 0 { return vec![]; }
        let mut b = vec![0u8; tam as usize];
        if unsafe { GetLogicalProcessorInformationEx(2, b.as_mut_ptr(), &mut tam) } == 0 { return vec![]; }
        super::ccx_de_bytes(&b[..tam as usize])
    }
    pub fn pids(nome: &str) -> Vec<u32> {
        let mut v = Vec::new();
        let s = unsafe { CreateToolhelp32Snapshot(2, 0) };
        if s.is_null() || s as isize == -1 { return v; }
        let mut e: Entrada = unsafe { std::mem::zeroed() };
        e.tam = std::mem::size_of::<Entrada>() as u32;
        let mut ok = unsafe { Process32FirstW(s, &mut e) };
        while ok != 0 {
            let fim = e.nome.iter().position(|&c| c == 0).unwrap_or(260);
            if String::from_utf16_lossy(&e.nome[..fim]).eq_ignore_ascii_case(nome) { v.push(e.pid); }
            ok = unsafe { Process32NextW(s, &mut e) };
        }
        unsafe { CloseHandle(s) };
        v
    }
    /// PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION
    pub fn ajustar(pid: u32, mascara: Option<u64>, prio: Option<u32>) -> Result<(), String> {
        let h = unsafe { OpenProcess(0x0200 | 0x1000, 0, pid) };
        if h.is_null() { return Err(format!("não consegui abrir o processo {pid} (anti-cheat bloqueia, ou falta terminal de administrador)")); }
        let mut r = Ok(());
        if let Some(m) = mascara { if unsafe { SetProcessAffinityMask(h, m as usize) } == 0 { r = Err(format!("o Windows recusou a afinidade no processo {pid}")); } }
        if let Some(p) = prio { if unsafe { SetPriorityClass(h, p) } == 0 { r = Err(format!("o Windows recusou a prioridade no processo {pid}")); } }
        unsafe { CloseHandle(h) };
        r
    }
}

#[cfg(windows)]
pub use win::{ajustar, ccx, pids};

#[cfg(not(windows))]
pub fn ccx() -> Vec<u64> { vec![0b0000_0011_1111, 0b1111_1100_0000] }
#[cfg(not(windows))]
pub fn pids(_nome: &str) -> Vec<u32> { vec![] }
#[cfg(not(windows))]
pub fn ajustar(_pid: u32, _m: Option<u64>, _p: Option<u32>) -> Result<(), String> { Err("fora do Windows".into()) }

/// nula-win fixar NOME.exe [--ccx 0|1] [--prioridade P] [--esperar]
pub fn fixar(nome: &str, ccx_n: Option<usize>, prio: Option<&str>, esperar: bool) -> Result<String, String> {
    if ccx_n.is_none() && prio.is_none() { return Err("diga --ccx N e/ou --prioridade P".into()); }
    let p = prio.map(prioridade).transpose()?;
    let mascara = match ccx_n {
        None => None,
        Some(n) => {
            let g = ccx();
            if g.len() < 2 { return Err(format!("o Windows mostrou {} grupo(s) de L3; não tem CCX pra escolher", g.len())); }
            Some(*g.get(n).ok_or(format!("CCX {n} não existe (tem {}: 0 a {})", g.len(), g.len() - 1))?)
        }
    };
    let mut lista = pids(nome);
    if lista.is_empty() && esperar {
        println!("esperando {nome} abrir (até 10 min; Ctrl+C cancela)...");
        for _ in 0..300 {
            std::thread::sleep(std::time::Duration::from_secs(2));
            lista = pids(nome);
            if !lista.is_empty() { std::thread::sleep(std::time::Duration::from_secs(3)); lista = pids(nome); break; }
        }
    }
    if lista.is_empty() { return Err(format!("{nome} não está rodando")); }
    let mut ok = 0;
    let mut erros = Vec::new();
    for pid in &lista { match ajustar(*pid, mascara, p) { Ok(()) => ok += 1, Err(e) => erros.push(e) } }
    if ok == 0 { return Err(erros.join("; ")); }
    Ok(format!("{nome}: {ok} processo(s) ajustado(s){}{}. Vale até o processo fechar.{}",
               mascara.map(|m| format!(", {}", mostrar_mascara(m))).unwrap_or_default(),
               prio.map(|x| format!(", prioridade {x}")).unwrap_or_default(),
               if erros.is_empty() { String::new() } else { format!("\naviso: {}", erros.join("; ")) }))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn registro_cache(nivel: u8, tipo: u32, mascara: u64) -> Vec<u8> {
        let mut r = vec![0u8; 56];
        r[0..4].copy_from_slice(&2u32.to_le_bytes());
        r[4..8].copy_from_slice(&56u32.to_le_bytes());
        r[8] = nivel;
        r[16..20].copy_from_slice(&tipo.to_le_bytes());
        r[38..40].copy_from_slice(&1u16.to_le_bytes());
        r[40..48].copy_from_slice(&mascara.to_le_bytes());
        r
    }

    #[test]
    fn acha_os_dois_ccx_do_4600g() {
        let mut b = Vec::new();
        for c in 0..6u64 { b.extend(registro_cache(1, 1, 0b11 << (2 * c))); b.extend(registro_cache(2, 0, 0b11 << (2 * c))); }
        b.extend(registro_cache(3, 0, 0x03f));
        b.extend(registro_cache(3, 0, 0xfc0));
        assert_eq!(ccx_de_bytes(&b), vec![0x03f, 0xfc0]);
        assert_eq!(mostrar_mascara(0x03f), "processadores 0,1,2,3,4,5");
        assert!(prioridade("tempo real").is_err());
        assert_eq!(prioridade("acima").unwrap(), 0x8000);
    }
}
