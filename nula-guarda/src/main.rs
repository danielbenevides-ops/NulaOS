//! nula-guarda: atualização que não pode piorar.
//!
//! Antes de instalar, o gancho `20-guarda` (depois do `10-volta`) anota o ponto
//! de volta que acabou de ser criado. No boot seguinte, o serviço `nula-guarda`
//! espera o sistema assentar, mede boot, RAM parada e 3 microtestes, e compara
//! com a mediana das últimas medições boas. Se piorou além do limite, chama
//! `volta voltar <ponto>` e conta o que aconteceu. Não fica rodando: mede uma
//! vez por boot e sai (o runit fica com um `pause` de poucos KB).

mod decisao;
mod estado;
mod medir;
mod sistema;

use decisao::{Decisao, Medicao, Pendente, Registro, Tipo};
use estado::{Conf, Lugar};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const AJUDA: &str = "nula-guarda: atualização que não pode piorar (NulaOS)

uso:
  nula-guarda estado        o que está acontecendo: atualização pendente, base, último aviso
  nula-guarda historico     medições de cada boot e o que o nula-guarda fez
  nula-guarda medir         mede agora (RAM parada e microtestes) e mostra; --gravar guarda no histórico
  nula-guarda manter        fica com a atualização mesmo assim; a medição nova vira a base
  nula-guarda ciente        apaga o aviso do login
  nula-guarda servico       (o serviço do boot usa este) espera, mede, julga e volta se piorou
  nula-guarda gancho        (o gancho do xbps-install usa este) anota o ponto e os pacotes

opções: --raiz <dir> (padrão /)
config: /etc/nula-guarda.conf
";

struct Ctx {
    conf: Conf,
    l: Lugar,
    run: PathBuf,
}

fn ctx(raiz: &Path) -> Ctx {
    let conf_p = std::env::var("NULA_GUARDA_CONF").map(PathBuf::from).unwrap_or_else(|_| raiz.join("etc/nula-guarda.conf"));
    let run = std::env::var("NULA_GUARDA_RUN").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/run/nula-guarda"));
    Ctx { conf: Conf::ler(&conf_p), l: Lugar::novo(raiz), run }
}

fn data(epoch: u64) -> String {
    std::process::Command::new("date")
        .args(["-d", &format!("@{epoch}"), "+%d/%m/%Y %H:%M"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| epoch.to_string())
}

fn mb(kb: u64) -> String {
    format!("{} MB", decisao::num(kb as f64 / 1024.0, 0))
}

fn resumo_medicao(m: &Medicao) -> String {
    let mut s = format!(
        "boot {} s, RAM parada {}, CPU {} ms, arquivos {} ms, processos {} ms",
        decisao::num(m.boot_ms as f64 / 1000.0, 2),
        mb(m.ram_kb),
        decisao::num(m.cpu_us as f64 / 1000.0, 0),
        decisao::num(m.arq_us as f64 / 1000.0, 0),
        decisao::num(m.proc_us as f64 / 1000.0, 0)
    );
    if m.sessao_kb > 0 {
        s += &format!(" (+ {} da sessão, fora da conta)", mb(m.sessao_kb));
    }
    if !m.faltou.is_empty() {
        s += &format!("; não subiram: {}", m.faltou.join(", "));
    }
    s
}

/// "mesa e linux6.6", "mesa, linux6.6, xorg e mais 4"
fn quais(nomes: &[String]) -> String {
    let n: Vec<&str> = nomes.iter().map(|s| s.split_whitespace().next().unwrap_or(s)).collect();
    match n.len() {
        0 => "o sistema".into(),
        1 => n[0].into(),
        2..=3 => format!("{} e {}", n[..n.len() - 1].join(", "), n[n.len() - 1]),
        k => format!("{} e mais {}", n[..3].join(", "), k - 3),
    }
}

fn pacotes_do_pendente(p: &Pendente) -> Vec<String> {
    p.pacotes.split_whitespace().map(|x| estado::nome_pkg(x).to_string()).collect()
}

// ------------------------------------------------------------------ gancho

fn gancho(c: &Ctx) -> Result<(), String> {
    if std::env::var("NULA_GUARDA").as_deref() == Ok("0") || !c.conf.ligado {
        return Ok(());
    }
    let pacotes = std::env::var("XBPS_GANCHO_PACOTES").unwrap_or_default();
    let agora = sistema::agora();

    // avisa se algo daqui já foi recusado antes
    let rec = estado::ler_recusados(&c.l);
    for p in pacotes.split_whitespace().filter(|p| !p.starts_with('-')) {
        if let Some((_, d, m)) = rec.iter().find(|r| r.0 == p) {
            eprintln!("nula-guarda: atenção: {p} já foi recusado em {} ({m}).", data(*d));
            eprintln!("             se piorar de novo eu volto de novo; pra aceitar dessa vez: nula-guarda manter");
        } else if let Some((r, d, _)) = rec.iter().find(|r| estado::nome_pkg(&r.0) == estado::nome_pkg(p)) {
            eprintln!("nula-guarda: {p} é uma versão nova de {r}, que foi recusado em {}. Vou medir de novo.", data(*d));
        }
    }

    // o ponto que o 10-volta acabou de criar
    let raiz_s = c.l.raiz.to_string_lossy().to_string();
    let (ponto, sem_ponto) = if std::env::var("NULA_VOLTA").as_deref() == Ok("0") {
        (None, "a atualização foi feita com NULA_VOLTA=0 (sem ponto de volta)".to_string())
    } else {
        let (ok, s) = sistema::rodar(&c.conf.volta, &["--raiz", &raiz_s, "ultimo"]);
        let linha = s.lines().next().unwrap_or("").to_string();
        let col: Vec<&str> = linha.split('\t').collect();
        let n = col.first().and_then(|v| v.parse::<u32>().ok());
        let d = col.get(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match (ok, n) {
            (true, Some(n)) if col.get(2) == Some(&"auto") && d + 600 >= agora => (Some(n), String::new()),
            (true, Some(_)) => (None, "o volta não criou um ponto agora (o último é antigo)".into()),
            _ if !Path::new(&raiz_s).exists() => (None, "raiz não existe".into()),
            _ => (None, format!("sem ponto de volta ({})", linha.trim().trim_start_matches("volta: "))),
        }
    };

    let mut p = match estado::ler_pendente(&c.l) {
        Some(p) if p.voltou.is_some() => {
            eprintln!("nula-guarda: já voltei pro ponto {} nesta sessão; reinicie antes de atualizar de novo. Não vou julgar esta atualização.", p.ponto.unwrap_or(0));
            return Ok(());
        }
        // duas atualizações sem reiniciar no meio: o ponto que vale é o de antes da primeira,
        // porque é com ele que a base foi medida
        Some(mut p) => {
            if p.ponto.is_none() {
                p.ponto = ponto;
                p.sem_ponto = sem_ponto.clone();
            }
            p.pacotes = format!("{} {}", p.pacotes, pacotes).trim().to_string();
            p.tentativas = 0;
            p.remedidas = 0;
            p
        }
        None => Pendente { ponto, data: agora, pacotes: pacotes.clone(), sem_ponto: sem_ponto.clone(), ..Default::default() },
    };
    if c.l.arq("aceitar").exists() {
        p.aceitar = true;
        let _ = std::fs::remove_file(c.l.arq("aceitar"));
    }
    estado::gravar_pendente(&c.l, &p).map_err(|e| format!("não consegui gravar o pendente: {e}"))?;
    match p.ponto {
        Some(n) => eprintln!("nula-guarda: no próximo boot eu meço; se piorar, volto pro ponto {n}."),
        None => eprintln!("nula-guarda: no próximo boot eu meço, mas não vou conseguir voltar: {}.", p.sem_ponto),
    }
    Ok(())
}

// ------------------------------------------------------------------ voltar

fn aviso(c: &Ctx, msg: &str) {
    let _ = estado::gravar(&c.l.arq("aviso"), msg);
    eprintln!("nula-guarda: {}", msg.lines().next().unwrap_or(""));
    sistema::notificar("Atualização desfeita", msg.lines().next().unwrap_or(msg));
}

/// Volta pro ponto do pendente. `medicao` é a medição ruim (se houve).
fn voltar(c: &Ctx, mut p: Pendente, motivo: &str, medicao: Option<Medicao>) -> Result<(), String> {
    let agora = sistema::agora();
    let Some(n) = p.ponto else {
        let msg = format!("Depois da última atualização, {motivo}. Não dá pra voltar sozinho: {}.\n", p.sem_ponto);
        aviso(c, &msg);
        estado::evento(&c.l, agora, &msg);
        estado::apagar_pendente(&c.l);
        return Ok(());
    };
    let mut detalhes = sistema::mudou(&c.conf.volta, &c.l.raiz, n);
    if detalhes.is_empty() {
        detalhes = p.pacotes.split_whitespace().map(String::from).collect();
    }
    // na ordem em que o xbps-install listou (o que o usuário pediu vem primeiro)
    let ordem: Vec<String> = p.pacotes.split_whitespace().map(|x| estado::nome_pkg(x).to_string()).collect();
    detalhes.sort_by_key(|d| ordem.iter().position(|o| d.split_whitespace().next() == Some(o.as_str())).unwrap_or(usize::MAX));
    let frase = format!("depois de atualizar {}, {motivo}", quais(&detalhes));
    let raiz_s = c.l.raiz.to_string_lossy().to_string();
    // o nome do subvolume da raiz tem que ser lido antes: depois do voltar ele vira @.antes-…
    let montagem = sistema::achar_montagem(&c.l.raiz);
    let (ok, saida) = sistema::rodar(&c.conf.volta, &["--raiz", &raiz_s, "voltar", &n.to_string(), "--sim"]);
    if !ok {
        let msg = format!("Queria voltar pro ponto {n} porque {frase}, mas o volta falhou: {}\nVeja `volta listar` e volte na mão se quiser.\n", saida.trim());
        aviso(c, &msg);
        estado::evento(&c.l, agora, &msg);
        // não tenta de novo a cada boot: o pendente sai, a medição fica marcada
        if let Some(m) = medicao {
            let mut h = estado::ler_historico(&c.l);
            h.push(Registro { tipo: Tipo::Ruim, m, ponto: Some(n), base: false });
            let _ = estado::gravar_historico(&c.l, &h);
        }
        estado::apagar_pendente(&c.l);
        return Err("o volta falhou".into());
    }
    let guardado = saida.split("guardado como ").nth(1).and_then(|r| r.split(';').next()).map(|s| s.trim().to_string()).unwrap_or_default();

    if let Some(m) = medicao {
        let mut h = estado::ler_historico(&c.l);
        h.push(Registro { tipo: Tipo::Ruim, m, ponto: Some(n), base: false });
        let _ = estado::gravar_historico(&c.l, &h);
    }
    let mut rec = estado::ler_recusados(&c.l);
    for pk in p.pacotes.split_whitespace().filter(|x| !x.starts_with('-')) {
        rec.retain(|r| r.0 != pk);
        rec.push((pk.to_string(), agora, motivo.to_string()));
    }
    let _ = estado::gravar_recusados(&c.l, &rec);
    let mut msg = String::new();
    let mut f = frase.clone();
    if let Some(ch) = f.get(..1) {
        f.replace_range(..1, &ch.to_uppercase());
    }
    msg += &format!("{f}.\n");
    if c.conf.reiniciar_sozinho {
        msg += &format!("Voltei pro ponto {n} (de antes da atualização) e reiniciei sozinho: você já está nele.\n");
    } else {
        msg += &format!("Voltei pro ponto {n} (de antes da atualização). Reinicie pra entrar nele.\n");
    }
    if detalhes.len() > 1 || detalhes.iter().any(|d| d.contains('→')) {
        msg += &format!("O que tinha mudado: {}\n", detalhes.join("; "));
    }
    msg += "Pra ficar com a atualização mesmo assim: nula-guarda manter\n";
    estado::evento(&c.l, agora, &format!("voltei pro ponto {n}: {frase}"));
    p.voltou = Some(guardado.clone());
    let _ = estado::gravar_pendente(&c.l, &p);
    let _ = estado::gravar(&c.l.arq("aviso"), &msg);

    // a raiz nova (o ponto) não tem nada disso: leva histórico, eventos, recusados e o aviso pra lá
    if let Err(e) = levar_estado(c, montagem) {
        estado::evento(&c.l, agora, &format!("não consegui copiar o histórico pra raiz nova: {e}"));
    }
    eprintln!("nula-guarda: {}", msg.replace('\n', "\n             ").trim_end());
    sistema::notificar("Atualização desfeita", &msg);
    if c.conf.reiniciar_sozinho {
        sistema::sincronizar_disco();
        let _ = sistema::rodar("reboot", &[]);
    }
    Ok(())
}

/// Copia o estado pra dentro do subvolume da raiz que vai subir no próximo boot.
fn levar_estado(c: &Ctx, montagem: Option<(String, String)>) -> Result<(), String> {
    let (dev, sub) = montagem.ok_or("a raiz não está em btrfs")?;
    let t = sistema::Topo::abrir(&dev)?;
    let destino = t.0.join(&sub).join("var/lib/nula-guarda");
    // nunca copiar um arquivo em cima dele mesmo (zeraria o histórico)
    if destino.canonicalize().ok() == c.l.dir.canonicalize().ok() {
        return Err("a raiz nova é a mesma de agora".into());
    }
    sistema::copiar_estado(&c.l.dir, &destino, &["historico", "eventos", "recusados", "aviso"])?;
    let _ = std::fs::remove_file(destino.join("pendente"));
    let _ = std::fs::remove_file(destino.join("aceitar"));
    sistema::sincronizar_disco();
    Ok(())
}

// ------------------------------------------------------------------ serviço do boot

fn medicao_injetada() -> Option<String> {
    std::env::var("NULA_GUARDA_MEDICAO").ok().filter(|s| !s.is_empty())
}

fn servico(c: &Ctx, ja: bool) -> Result<(), String> {
    if !c.conf.ligado {
        return Ok(());
    }
    let feito = c.run.join("feito");
    if feito.exists() {
        return Ok(());
    }
    let _ = std::fs::create_dir_all(&c.run);
    let inj = medicao_injetada();
    let agora = sistema::agora();
    let lim = &c.conf.lim;

    let mut pend = estado::ler_pendente(&c.l);
    if let Some(p) = pend.as_mut() {
        if p.voltou.is_some() {
            let msg = format!(
                "Eu já tinha voltado pro ponto {}, mas o sistema subiu de novo na raiz da atualização. O fstab monta subvol=@? Confira com `volta listar`.",
                p.ponto.unwrap_or(0)
            );
            estado::evento(&c.l, agora, &msg);
            eprintln!("nula-guarda: {msg}");
            let _ = std::fs::write(&feito, "");
            return Ok(());
        }
        if let Some(motivo) = decisao::decidir_inicio(lim, p) {
            let r = voltar(c, p.clone(), &motivo, None);
            let _ = std::fs::write(&feito, "");
            return r;
        }
        p.tentativas += 1;
        estado::gravar_pendente(&c.l, p).map_err(|e| e.to_string())?;
        sistema::sincronizar_disco();
    }
    // teste: simula um boot que morreu antes de terminar
    if inj.as_deref() == Some("falha") {
        return Ok(());
    }

    let (boot_ms, faltou) = match &inj {
        Some(s) => {
            let m = estado::medicao_de(&estado::campos(s));
            (m.boot_ms, m.faltou)
        }
        None => {
            let (b, f, no_prazo) = medir::esperar_boot(&c.conf);
            if !no_prazo {
                eprintln!("nula-guarda: nem todos os serviços ficaram de pé em {} s: {}", c.conf.espera_max_s, f.join(", "));
            }
            (b, f)
        }
    };
    // o boot terminou (ou pelo menos o nula-guarda chegou aqui): zera o contador
    if let Some(p) = pend.as_mut() {
        p.tentativas = 0;
        let _ = estado::gravar_pendente(&c.l, p);
    }

    let nova = match &inj {
        Some(s) => {
            let mut m = estado::medicao_de(&estado::campos(s));
            m.data = agora;
            m
        }
        None => {
            if !ja {
                std::thread::sleep(Duration::from_secs(c.conf.espera_s));
            }
            if !medir::esperar_quieto(&c.conf) {
                let (r, s) = medir::ram(1, Duration::ZERO, c.conf.contar_sessao);
                let m = Medicao { data: sistema::agora(), boot_ms, ram_kb: r, sessao_kb: s, faltou, ..Default::default() };
                let mut h = estado::ler_historico(&c.l);
                h.push(Registro { tipo: Tipo::Ocupado, m, ponto: pend.as_ref().and_then(|p| p.ponto), base: false });
                let _ = estado::gravar_historico(&c.l, &h);
                eprintln!("nula-guarda: o PC ficou ocupado; não dá pra medir RAM parada agora. Tento no próximo boot.");
                let _ = std::fs::write(&feito, "");
                return Ok(());
            }
            medir::medir(&c.conf, &c.l.raiz, boot_ms, faltou)
        }
    };
    eprintln!("nula-guarda: medi {}", resumo_medicao(&nova));

    let mut h = estado::ler_historico(&c.l);
    let anterior = pend.as_ref().filter(|p| p.remedidas > 0).and_then(|p| h.iter().rev().find(|r| r.tipo == Tipo::Pos && r.ponto == p.ponto && r.m.data >= p.data).map(|r| r.m.clone()));
    let d = decisao::decidir(lim, &h, pend.as_ref(), &nova, anterior.as_ref());
    let ponto = pend.as_ref().and_then(|p| p.ponto);
    let reg = |tipo, base| Registro { tipo, m: nova.clone(), ponto, base };
    let juntar = |pi: &[decisao::Piora]| pi.iter().map(|x| x.texto.clone()).collect::<Vec<_>>().join(" e ");
    let nomes = pend.as_ref().map(pacotes_do_pendente).unwrap_or_default();
    match d {
        Decisao::SemPendente => h.push(reg(Tipo::Boa, false)),
        Decisao::Aceita => {
            h.push(reg(Tipo::Boa, false));
            estado::apagar_pendente(&c.l);
            estado::evento(&c.l, agora, &format!("atualizei {}: nada piorou além do limite ({})", quais(&nomes), resumo_medicao(&nova)));
            eprintln!("nula-guarda: a atualização passou: nada piorou além do limite.");
        }
        Decisao::AceitaManter => {
            h.push(reg(Tipo::Boa, true));
            estado::apagar_pendente(&c.l);
            estado::evento(&c.l, agora, &format!("atualizei {} e você pediu pra manter: esta medição virou a base ({})", quais(&nomes), resumo_medicao(&nova)));
        }
        Decisao::HistoricoCurto => {
            h.push(reg(Tipo::Boa, false));
            estado::apagar_pendente(&c.l);
            let n = h.iter().filter(|r| r.tipo == Tipo::Boa).count() - 1;
            estado::evento(&c.l, agora, &format!("atualizei {}, mas só tinha {n} medições antes (preciso de {}): não julguei", quais(&nomes), lim.historico_minimo));
            eprintln!("nula-guarda: ainda tenho poucas medições ({n}); não dá pra julgar esta atualização com segurança.");
        }
        Decisao::Remedir(pi) => {
            h.push(reg(Tipo::Pos, false));
            if let Some(p) = pend.as_mut() {
                p.remedidas += 1;
                let _ = estado::gravar_pendente(&c.l, p);
            }
            let t = format!("depois de atualizar {}, {} — pode ser ruído; meço de novo no próximo boot antes de voltar", quais(&nomes), juntar(&pi));
            estado::evento(&c.l, agora, &t);
            eprintln!("nula-guarda: {t}");
        }
        Decisao::SemPonto(pi) => {
            h.push(reg(Tipo::Boa, true));
            let _ = estado::gravar_historico(&c.l, &h);
            let p = pend.clone().unwrap_or_default();
            voltar(c, p, &juntar(&pi), None)?;
            let _ = std::fs::write(&feito, "");
            return Ok(());
        }
        Decisao::Voltar(pi) => {
            let _ = estado::gravar_historico(&c.l, &h);
            let r = voltar(c, pend.clone().unwrap_or_default(), &juntar(&pi), Some(nova));
            let _ = std::fs::write(&feito, "");
            return r;
        }
    }
    estado::gravar_historico(&c.l, &h).map_err(|e| e.to_string())?;
    let _ = std::fs::write(&feito, "");
    Ok(())
}

// ------------------------------------------------------------------ manter, estado, histórico

fn manter(c: &Ctx) -> Result<(), String> {
    let agora = sistema::agora();
    let mut h = estado::ler_historico(&c.l);
    match estado::ler_pendente(&c.l) {
        // já voltei, mas ainda não reiniciou: desfaz a troca de raiz
        Some(p) if p.voltou.is_some() => {
            let guardado = p.voltou.clone().unwrap_or_default();
            if guardado.is_empty() {
                return Err("não sei o nome da raiz guardada; veja `volta listar`".into());
            }
            // a raiz em uso já se chama @.antes-…; o ponto que vai subir está como @
            let (dev, sub_agora) = sistema::achar_montagem(&c.l.raiz).ok_or("a raiz não está em btrfs")?;
            let t = sistema::Topo::abrir(&dev)?;
            let antiga = t.0.join(&sub_agora);
            let pai = antiga.parent().ok_or("subvolume estranho")?.to_path_buf();
            let nome = guardado.rsplit_once(".antes-").map(|x| x.0).ok_or("nome da raiz guardada estranho")?;
            let atual = pai.join(nome);
            if antiga.file_name().map(|f| f.to_string_lossy() != guardado.as_str()).unwrap_or(true) {
                return Err(format!("a raiz em uso não é {guardado}; já reiniciou? então use `nula-guarda manter` de novo depois de reinstalar"));
            }
            if !antiga.exists() {
                return Err(format!("a raiz da atualização ({guardado}) não existe mais; atualize de novo e rode `nula-guarda manter` antes de reiniciar"));
            }
            let lixo = format!("{}.antes-{agora}-desfeito", atual.file_name().unwrap().to_string_lossy());
            std::fs::rename(&atual, pai.join(&lixo)).map_err(|e| format!("não consegui tirar o ponto do lugar: {e}"))?;
            if let Err(e) = std::fs::rename(&antiga, &atual) {
                let _ = std::fs::rename(pai.join(&lixo), &atual);
                return Err(format!("não consegui pôr a raiz da atualização de volta: {e} (nada mudou)"));
            }
            drop(t);
            if let Some(r) = h.iter_mut().rev().find(|r| r.tipo == Tipo::Ruim && r.ponto == p.ponto) {
                r.tipo = Tipo::Boa;
                r.base = true;
            }
            let pk: Vec<&str> = p.pacotes.split_whitespace().collect();
            let mut rec = estado::ler_recusados(&c.l);
            rec.retain(|r| !pk.contains(&r.0.as_str()));
            let _ = estado::gravar_recusados(&c.l, &rec);
            estado::apagar_pendente(&c.l);
            let _ = std::fs::remove_file(c.l.arq("aviso"));
            estado::evento(&c.l, agora, "você pediu pra manter: desfiz a volta, a atualização fica e a medição dela virou a base");
            println!("pronto: desfiz a volta. A atualização fica; no próximo boot nada muda.");
            println!("(o ponto que ia entrar ficou como {lixo}; `volta limpar` apaga)");
        }
        // ainda medindo (ou esperando confirmar)
        Some(mut p) => {
            if let Some(r) = h.iter_mut().rev().find(|r| r.tipo == Tipo::Pos && r.ponto == p.ponto && r.m.data >= p.data) {
                r.tipo = Tipo::Boa;
                r.base = true;
                estado::apagar_pendente(&c.l);
                println!("pronto: fico com a atualização; a medição de depois dela virou a base.");
            } else {
                p.aceitar = true;
                estado::gravar_pendente(&c.l, &p).map_err(|e| e.to_string())?;
                println!("pronto: no próximo boot eu meço e a medição vira a base, sem julgar.");
            }
            estado::evento(&c.l, agora, "você pediu pra manter a atualização pendente");
        }
        None => {
            let rec = estado::ler_recusados(&c.l);
            if let Some(ult) = rec.iter().map(|r| r.1).max() {
                let ultimos: Vec<String> = rec.iter().filter(|r| r.1 == ult).map(|r| r.0.clone()).collect();
                estado::gravar(&c.l.arq("aceitar"), &(ultimos.join(" ") + "\n")).map_err(|e| e.to_string())?;
                let resto: Vec<_> = rec.into_iter().filter(|r| r.1 != ult).collect();
                let _ = estado::gravar_recusados(&c.l, &resto);
                let _ = std::fs::remove_file(c.l.arq("aviso"));
                println!("pronto: a volta já aconteceu. Na próxima atualização ({}…) eu aceito a medição nova como base, sem voltar.", ultimos.first().map(|s| estado::nome_pkg(s)).unwrap_or(""));
                println!("pra reinstalar agora: xbps-install -Su");
                estado::evento(&c.l, agora, &format!("você pediu pra manter {}: a próxima atualização vira base sem julgamento", ultimos.join(" ")));
            } else if let Some(r) = h.iter_mut().rev().find(|r| r.tipo == Tipo::Boa) {
                r.base = true;
                println!("pronto: a medição de {} virou a base.", data(r.m.data));
                estado::evento(&c.l, agora, "você pediu pra usar a medição atual como base");
            } else {
                println!("nada pra manter: ainda não há medições.");
                return Ok(());
            }
        }
    }
    estado::gravar_historico(&c.l, &h).map_err(|e| e.to_string())
}

fn mostrar_estado(c: &Ctx) {
    println!("nula-guarda {}", if c.conf.ligado { "ligado" } else { "DESLIGADO (ligado=nao no /etc/nula-guarda.conf)" });
    println!("init: {}", medir::qual_init(&c.conf));
    let h = estado::ler_historico(&c.l);
    match decisao::base(&c.conf.lim, &h) {
        Some((b, n)) => println!("base (mediana de {n} boots bons): {}", resumo_medicao(&b)),
        None => {
            let boas = h.iter().filter(|r| r.tipo == Tipo::Boa).count();
            println!("base: ainda não ({boas} de {} medições boas); até lá, atualização não é julgada", c.conf.lim.historico_minimo)
        }
    }
    if let Some(r) = h.last() {
        println!("última medição ({}): {}", data(r.m.data), resumo_medicao(&r.m));
    }
    let l = &c.conf.lim;
    println!(
        "limites: RAM +{}% (mín. {}), boot +{}% (mín. {} s), CPU +{}%, arquivos +{}%, processos +{}%",
        decisao::num(l.ram_pct, 0),
        mb(l.ram_min_kb),
        decisao::num(l.boot_pct, 0),
        decisao::num(l.boot_min_ms as f64 / 1000.0, 1),
        decisao::num(l.cpu_pct, 0),
        decisao::num(l.arq_pct, 0),
        decisao::num(l.proc_pct, 0)
    );
    match estado::ler_pendente(&c.l) {
        Some(p) if p.voltou.is_some() => println!("já voltei pro ponto {}: reinicie pra entrar nele (ou `nula-guarda manter`)", p.ponto.unwrap_or(0)),
        Some(p) => {
            let pt = p.ponto.map(|n| format!("ponto {n}")).unwrap_or_else(|| format!("sem ponto: {}", p.sem_ponto));
            println!("pendente desde {} ({pt}): {}", data(p.data), quais(&pacotes_do_pendente(&p)));
            if p.remedidas > 0 {
                println!("  piorou um pouco no 1º boot; confirmo no próximo");
            }
            if p.tentativas > 0 {
                println!("  {} boot(s) sem terminar (volto com {})", p.tentativas, l.tentativas_boot);
            }
        }
        None => println!("nenhuma atualização esperando medição"),
    }
    let rec = estado::ler_recusados(&c.l);
    if !rec.is_empty() {
        println!("recusados: {}", rec.iter().map(|r| r.0.clone()).collect::<Vec<_>>().join(", "));
    }
    if let Ok(a) = std::fs::read_to_string(c.l.arq("aviso")) {
        println!("\naviso:\n{}", a.trim_end());
    }
}

fn mostrar_historico(c: &Ctx) {
    let h = estado::ler_historico(&c.l);
    if h.is_empty() {
        println!("nenhuma medição ainda");
    } else {
        println!("{:<17} {:<8} {:>7} {:>8} {:>7} {:>7} {:>7}  ponto", "data", "tipo", "boot s", "RAM MB", "CPU ms", "arq ms", "proc ms");
        for r in &h {
            let t = match r.tipo {
                Tipo::Boa => "boa",
                Tipo::Pos => "confirma",
                Tipo::Ruim => "ruim",
                Tipo::Ocupado => "ocupado",
            };
            println!(
                "{:<17} {:<8} {:>7} {:>8} {:>7} {:>7} {:>7}  {}{}",
                data(r.m.data),
                t,
                decisao::num(r.m.boot_ms as f64 / 1000.0, 2),
                r.m.ram_kb / 1024,
                r.m.cpu_us / 1000,
                r.m.arq_us / 1000,
                r.m.proc_us / 1000,
                r.ponto.map(|p| p.to_string()).unwrap_or_else(|| "-".into()),
                if r.base { "  ← base" } else { "" }
            );
        }
    }
    let ev = std::fs::read_to_string(c.l.arq("eventos")).unwrap_or_default();
    if !ev.trim().is_empty() {
        println!("\no que aconteceu:");
        for l in ev.lines() {
            if let Some((d, m)) = l.split_once('\t') {
                println!("  {}  {m}", data(d.parse().unwrap_or(0)));
            }
        }
    }
}

fn medir_agora(c: &Ctx, gravar: bool) -> Result<(), String> {
    let ini = std::time::Instant::now();
    let v = medir::servicos(&c.conf);
    let boot = (v.iter().filter(|s| s.ok).map(|s| s.em).fold(0.0, f64::max) * 1000.0) as u64;
    let faltou: Vec<String> = v.iter().filter(|s| !s.ok).map(|s| s.nome.clone()).collect();
    let m = medir::medir(&c.conf, &c.l.raiz, boot, faltou);
    println!("{}", resumo_medicao(&m));
    eprintln!("(levou {} s, 4 deles esperando entre as 3 leituras de RAM)", decisao::num(ini.elapsed().as_secs_f64(), 1));
    if gravar {
        let mut h = estado::ler_historico(&c.l);
        h.push(Registro { tipo: Tipo::Boa, m, ponto: None, base: false });
        estado::gravar_historico(&c.l, &h).map_err(|e| e.to_string())?;
        println!("gravada no histórico");
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut raiz = PathBuf::from("/");
    if let Some(i) = args.iter().position(|a| a == "--raiz") {
        if let Some(r) = args.get(i + 1) {
            raiz = PathBuf::from(r);
        }
        args.drain(i..(i + 2).min(args.len()));
    }
    if let Ok(r) = std::env::var("XBPS_GANCHO_RAIZ") {
        if args.first().map(|s| s.as_str()) == Some("gancho") {
            raiz = PathBuf::from(r);
        }
    }
    let tem = |f: &str| args.iter().any(|a| a == f);
    let c = ctx(&raiz);
    let r = match args.first().map(|s| s.as_str()) {
        Some("estado") | Some("status") => {
            mostrar_estado(&c);
            Ok(())
        }
        Some("historico") | Some("histórico") => {
            mostrar_historico(&c);
            Ok(())
        }
        Some("medir") => medir_agora(&c, tem("--gravar")),
        Some("manter") => manter(&c),
        Some("ciente") => {
            let _ = std::fs::remove_file(c.l.arq("aviso"));
            Ok(())
        }
        Some("servico") | Some("serviço") => servico(&c, tem("--agora")),
        Some("gancho") => gancho(&c).or_else(|e| {
            // o gancho nunca derruba a instalação
            eprintln!("nula-guarda: {e}");
            Ok(())
        }),
        Some("ajuda") | Some("-h") | Some("--help") => {
            print!("{AJUDA}");
            Ok(())
        }
        _ => {
            eprint!("{AJUDA}");
            return ExitCode::from(1);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nula-guarda: {e}");
            ExitCode::from(1)
        }
    }
}
