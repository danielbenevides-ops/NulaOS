// Nulit: o init do NulaOS.
//
//   nulit                      (como PID 1) sobe o sistema
//   nulit compilar [dir] [conf] [saída]   gera o grafo (/etc/nulit/grafo)
//   nulit verificar [dir] [conf]          mostra a ordem de partida, sem gravar
//   nulit status                          estado de cada serviço
//   nulit tempos                          quanto cada serviço levou no boot
//   nulit parar|iniciar|reiniciar <serviço>
//   nulit desligar | reiniciar            desliga / reinicia a máquina (reiniciar usa kexec: pula a placa)
//   nulit reiniciar --placa               reinicia passando pela placa (sem kexec)
//   nulit kexec [status|ligar|desligar|carregar]
//   nulit importar-runit [dir do runsvdir] [dir de saída]
//                                         cria serviços do Nulit que rodam os scripts run do runit
//   poweroff, reboot, halt (links pro nulit) fazem o mesmo

mod kexec;
mod pid1;
mod servico;
mod sistema;

use std::os::unix::fs::MetadataExt;
use std::process::exit;

/// Este reinício passa pela placa (sem kexec), mesmo com o kexec ligado.
fn pela_placa() {
    let _ = std::fs::create_dir_all("/run/nulit");
    if let Err(e) = std::fs::write(kexec::PELA_PLACA, "") {
        eprintln!("nulit: {}: {e}", kexec::PELA_PLACA);
        exit(1);
    }
}

fn sinal_pid1(sig: i32) -> ! {
    if unsafe { libc::kill(1, sig) } != 0 {
        eprintln!("nulit: não consegui avisar o PID 1 (precisa ser root)");
        exit(1);
    }
    exit(0)
}

fn ctl(cmd: &str) -> ! {
    match std::fs::OpenOptions::new().write(true).custom_flags_nb().open(pid1::CTL) {
        Ok(mut f) => {
            use std::io::Write;
            if f.write_all(format!("{cmd}\n").as_bytes()).is_err() {
                eprintln!("nulit: falha ao escrever em {}", pid1::CTL);
                exit(1);
            }
            exit(0)
        }
        Err(e) => {
            eprintln!("nulit: {}: {e} (o Nulit é o PID 1?)", pid1::CTL);
            exit(1)
        }
    }
}

trait NaoBloqueia {
    fn custom_flags_nb(&mut self) -> &mut Self;
}
impl NaoBloqueia for std::fs::OpenOptions {
    fn custom_flags_nb(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NONBLOCK)
    }
}

fn mostrar_ordem(g: &servico::Grafo) {
    for &i in &g.ordem {
        let s = &g.servicos[i as usize];
        let deps: Vec<&str> = s.deps.iter().map(|&d| g.servicos[d as usize].nome.as_str()).collect();
        println!(
            "{:<20} prio {:>3}  {:<6} {}{}",
            s.nome,
            s.prioridade,
            if s.tipo == servico::Tipo::Unico { "único" } else { "longo" },
            if deps.is_empty() { String::new() } else { format!("depois de: {}", deps.join(" ")) },
            if s.socket.is_some() { "  [sob demanda]" } else { "" }
        );
    }
}

/// Cada serviço do runit vira um serviço do Nulit que roda o mesmo `run` (compatível na hora,
/// sem reescrever nada). Serviços com `down` ficam com reiniciar = nao e comentados como desligados.
/// O `log/run` vira um serviço separado `<nome>-log` lendo de um fifo não é feito aqui: a saída vai
/// pro console (ou troque `log =` pra um arquivo).
fn importar_runit(origem: &str, destino: &str) -> Result<usize, String> {
    std::fs::create_dir_all(destino).map_err(|e| format!("{destino}: {e}"))?;
    let mut n = 0;
    let mut nomes: Vec<_> = std::fs::read_dir(origem)
        .map_err(|e| format!("{origem}: {e}"))?
        .filter_map(|e| e.ok())
        .collect();
    nomes.sort_by_key(|e| e.file_name());
    for e in nomes {
        let nome = e.file_name().to_string_lossy().into_owned();
        let dir = std::fs::canonicalize(e.path()).map_err(|x| format!("{nome}: {x}"))?;
        let run = dir.join("run");
        if !run.exists() {
            continue;
        }
        let alvo = format!("{destino}/{nome}");
        if std::path::Path::new(&alvo).exists() {
            eprintln!("nulit: {nome} já existe em {destino}, pulei");
            continue;
        }
        let mut t = format!("# importado do runit ({})\nexec = {}\ndir = {}\n", dir.display(), run.display(), dir.display());
        if nome.starts_with("agetty") || nome.contains("getty") {
            t += "prioridade = 100\n";
        }
        if dir.join("down").exists() {
            t += "# tinha o arquivo down no runit: não sobe sozinho\nreiniciar = nao\n";
        }
        std::fs::write(&alvo, t).map_err(|x| format!("{alvo}: {x}"))?;
        n += 1;
    }
    Ok(n)
}

fn main() {
    if unsafe { libc::getpid() } == 1 {
        pid1::rodar();
    }
    let args: Vec<String> = std::env::args().collect();
    let nome = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
    match nome.as_str() {
        "poweroff" => sinal_pid1(libc::SIGUSR2),
        "reboot" => {
            if args.iter().skip(1).any(|a| a == "--placa" || a == "--firmware") {
                pela_placa();
            }
            sinal_pid1(libc::SIGTERM)
        }
        "halt" => sinal_pid1(libc::SIGUSR1),
        _ => {}
    }
    let a: Vec<&str> = args.iter().skip(1).map(|s| s.as_str()).collect();
    match a.as_slice() {
        ["compilar", resto @ ..] => {
            let dir = resto.first().copied().unwrap_or(pid1::DIR);
            let conf = resto.get(1).copied().unwrap_or(pid1::CONF);
            let saida = resto.get(2).copied().unwrap_or(pid1::GRAFO);
            match servico::compilar(dir, conf) {
                Ok(g) => {
                    let m = std::fs::metadata(dir).map(|m| m.mtime()).unwrap_or(-1);
                    let b = servico::serializar(&g, m);
                    let tmp = format!("{saida}.novo");
                    if let Err(e) = std::fs::write(&tmp, &b).and_then(|_| std::fs::rename(&tmp, saida)) {
                        eprintln!("nulit: {saida}: {e}");
                        exit(1);
                    }
                    println!("{} serviços, grafo de {} bytes em {saida}", g.servicos.len(), b.len());
                }
                Err(e) => {
                    eprintln!("nulit: {e}");
                    exit(1)
                }
            }
        }
        ["verificar", resto @ ..] => {
            let dir = resto.first().copied().unwrap_or(pid1::DIR);
            let conf = resto.get(1).copied().unwrap_or(pid1::CONF);
            match servico::compilar(dir, conf) {
                Ok(g) => mostrar_ordem(&g),
                Err(e) => {
                    eprintln!("nulit: {e}");
                    exit(1)
                }
            }
        }
        ["status"] => match std::fs::read_to_string(pid1::ESTADO) {
            Ok(t) => print!("{t}"),
            Err(e) => {
                eprintln!("nulit: {}: {e}", pid1::ESTADO);
                exit(1)
            }
        },
        ["tempos"] => match std::fs::read_to_string("/run/nulit/tempos") {
            Ok(t) => {
                let mut pid1_ms = 0u64;
                let mut linhas: Vec<(String, u64, u64)> = Vec::new();
                for l in t.lines() {
                    let c: Vec<&str> = l.split_whitespace().collect();
                    match c.as_slice() {
                        ["pid1", m] => pid1_ms = m.parse().unwrap_or(0),
                        [n, i, p] => linhas.push((n.to_string(), i.parse().unwrap_or(0), p.parse().unwrap_or(0))),
                        _ => {}
                    }
                }
                linhas.sort_by_key(|x| if x.2 == 0 { u64::MAX } else { x.2 });
                println!("PID 1 entrou em {pid1_ms} ms de boot");
                for (n, i, p) in linhas {
                    if i == 0 {
                        println!("      -     {n:<20} (não subiu)");
                    } else if p == 0 {
                        println!("      -     {:<20} (subiu em {} ms, ainda não está pronto)", n, i.saturating_sub(pid1_ms));
                    } else {
                        println!("{:>7} ms  {:<20} (subiu em {} ms)", p.saturating_sub(pid1_ms), n, i.saturating_sub(pid1_ms));
                    }
                }
            }
            Err(e) => {
                eprintln!("nulit: /run/nulit/tempos: {e} (o boot ainda não terminou?)");
                exit(1)
            }
        },
        ["importar-runit", resto @ ..] => {
            let origem = resto.first().copied().unwrap_or("/etc/runit/runsvdir/default");
            let destino = resto.get(1).copied().unwrap_or(pid1::DIR);
            match importar_runit(origem, destino) {
                Ok(n) => println!("{n} serviços importados em {destino}; rode `nulit compilar`"),
                Err(e) => {
                    eprintln!("nulit: {e}");
                    exit(1)
                }
            }
        }
        ["desligar"] => sinal_pid1(libc::SIGUSR2),
        ["reiniciar"] => sinal_pid1(libc::SIGTERM),
        ["reiniciar", "--placa"] => {
            pela_placa();
            sinal_pid1(libc::SIGTERM)
        }
        ["kexec", resto @ ..] => exit(kexec::comando(resto)),
        [cmd @ ("parar" | "iniciar" | "reiniciar"), serv] => ctl(&format!("{cmd} {serv}")),
        _ => {
            eprintln!(
                "uso: nulit compilar|verificar [dir] [conf] [saída]\n      nulit status|tempos\n      nulit parar|iniciar|reiniciar <serviço>\n      nulit desligar|reiniciar"
            );
            exit(2)
        }
    }
}
