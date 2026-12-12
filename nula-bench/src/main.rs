//! nula-bench: medições reproduzíveis do NulaOS.
//!
//!   nula-bench boot [--registrar ARQ]
//!   nula-bench repouso [--esperar S] [--janela S] [--rotulo R] [--saida ARQ]
//!   nula-bench abrir [-n N] [--frio] [--pronto CMD] [--limite S] [--rotulo R] [--saida ARQ] -- programa args...
//!   nula-bench pressao [opções] (veja `nula-bench ajuda`)
//!   nula-bench comparar [--campos a,b,c] ARQ...

mod carga;
mod outros;
mod pressao;
mod sistema;

const AJUDA: &str = "nula-bench: medições reproduzíveis do NulaOS

  boot      quanto o kernel levou até o init e quanto o resto levou até agora
            --registrar ARQ   acrescenta o resultado em ARQ (pra rodar no fim do boot)
  repouso   RAM e CPU com o sistema parado
            --esperar S (0)   --janela S (10)
  abrir     tempo de abrir um programa: nula-bench abrir -n 10 -- programa args
            --frio            limpa o cache de disco antes de cada vez (root)
            --pronto CMD      mede até CMD dar certo (ex.: niri msg -j windows | grep -q foot)
            --limite S (30)
  pressao   latência e quem morre quando a memória aperta
            --ram-alvo MIB    trava RAM com um balão pra simular uma máquina menor (root)
            --jogo MIB (1024) conjunto ativo tocado a 60 quadros/s
            --fundo MIB (2048) apps de fundo com memória quase parada
            --apps N (3)      em quantos processos o fundo é dividido
            --toque PCT (2)   quanto do fundo é tocado por segundo
            --comilao MIB/S   liga o cenário de vazamento (cresce até alguém matar)
            --comilao-max MIB --aquecer S (5) --duracao S (45, aperto) --limite S (150, vazamento)
            --aleat F (0.3)   fração aleatória dos dados (0,3 = comprime ~3x)
            --limiar-mem PCT (10) --limiar-swap PCT (10)  limiares usados pra medir a reação
            --jogo-protegido  dá oom_score_adj -500 pro jogo (como o nula-gamer faria)
  comparar  tabela com a mediana das repetições, por cenário e rótulo
            --campos a,b,c

  Comuns: --rotulo R   --saida ARQ (acrescenta uma linha JSON)
";

fn valor<T: std::str::FromStr>(a: &[String], i: &mut usize) -> T {
    *i += 1;
    a.get(*i).and_then(|x| x.parse().ok()).unwrap_or_else(|| {
        eprintln!("nula-bench: valor inválido pra {}", a[*i - 1]);
        std::process::exit(2)
    })
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sub = a.first().map(|s| s.as_str()).unwrap_or("ajuda");
    let resto = &a[1.min(a.len())..];
    let num = |i: usize| -> f64 { resto.get(i).and_then(|x| x.parse().ok()).unwrap_or(0.0) };
    match sub {
        // processos filhos usados pelo `pressao`
        "_balao" => carga::balao(num(0) as usize, &resto[1]),
        "_jogo" => carga::jogo(num(0) as usize, num(1), num(2) as usize, num(3), &resto[4]),
        "_fundo" => carga::fundo(num(0) as usize, num(1), num(2), num(3) as u64, &resto[4]),
        "_comilao" => carga::comilao(num(0), num(1) as usize, num(2), &resto[3]),

        "boot" => {
            let reg = resto.iter().position(|x| x == "--registrar").and_then(|i| resto.get(i + 1)).map(|s| s.as_str());
            outros::boot(reg)
        }
        "repouso" => {
            let (mut esperar, mut janela, mut rotulo, mut saida) = (0.0, 10.0, String::new(), None);
            let mut i = 0;
            while i < resto.len() {
                match resto[i].as_str() {
                    "--esperar" => esperar = valor(resto, &mut i),
                    "--janela" => janela = valor(resto, &mut i),
                    "--rotulo" => rotulo = valor(resto, &mut i),
                    "--saida" => saida = Some(valor::<String>(resto, &mut i)),
                    x => {
                        eprintln!("nula-bench: opção desconhecida {x}");
                        std::process::exit(2)
                    }
                }
                i += 1;
            }
            outros::repouso(esperar, janela, &rotulo, saida.as_deref())
        }
        "abrir" => {
            let (mut n, mut frio, mut pronto, mut limite, mut rotulo, mut saida) = (5usize, false, None, 30.0, String::new(), None);
            let mut i = 0;
            let mut cmd = vec![];
            while i < resto.len() {
                match resto[i].as_str() {
                    "-n" => n = valor(resto, &mut i),
                    "--frio" => frio = true,
                    "--pronto" => pronto = Some(valor::<String>(resto, &mut i)),
                    "--limite" => limite = valor(resto, &mut i),
                    "--rotulo" => rotulo = valor(resto, &mut i),
                    "--saida" => saida = Some(valor::<String>(resto, &mut i)),
                    "--" => {
                        cmd = resto[i + 1..].to_vec();
                        break;
                    }
                    _ => {
                        cmd = resto[i..].to_vec();
                        break;
                    }
                }
                i += 1;
            }
            if cmd.is_empty() {
                eprintln!("nula-bench abrir: falta o programa (ex.: nula-bench abrir -n 10 -- foot -e true)");
                std::process::exit(2);
            }
            outros::abrir(&cmd, n, frio, pronto.as_deref(), limite, &rotulo, saida.as_deref())
        }
        "pressao" => {
            let mut o = pressao::Opcoes::default();
            let mut i = 0;
            while i < resto.len() {
                match resto[i].as_str() {
                    "--ram-alvo" => o.ram_alvo = valor(resto, &mut i),
                    "--jogo" => o.jogo = valor(resto, &mut i),
                    "--fundo" => o.fundo = valor(resto, &mut i),
                    "--apps" => o.apps = valor(resto, &mut i),
                    "--toque" => o.toque_pct = valor(resto, &mut i),
                    "--comilao" => o.comilao_taxa = valor(resto, &mut i),
                    "--comilao-max" => o.comilao_max = valor(resto, &mut i),
                    "--aquecer" => o.aquecer = valor(resto, &mut i),
                    "--duracao" => o.duracao = valor(resto, &mut i),
                    "--limite" => o.limite = valor(resto, &mut i),
                    "--aleat" => o.aleat = valor(resto, &mut i),
                    "--limiar-mem" => o.limiar_mem = valor(resto, &mut i),
                    "--limiar-swap" => o.limiar_swap = valor(resto, &mut i),
                    "--jogo-protegido" => o.jogo_protegido = true,
                    "--rotulo" => o.rotulo = valor(resto, &mut i),
                    "--saida" => o.saida = Some(valor(resto, &mut i)),
                    x => {
                        eprintln!("nula-bench: opção desconhecida {x}");
                        std::process::exit(2)
                    }
                }
                i += 1;
            }
            let saida = o.saida.clone();
            let r = pressao::rodar(o);
            pressao::salvar(&r, &saida);
        }
        "comparar" => {
            let mut campos = None;
            let mut arqs = vec![];
            let mut i = 0;
            while i < resto.len() {
                if resto[i] == "--campos" {
                    campos = resto.get(i + 1).cloned();
                    i += 2;
                    continue;
                }
                arqs.push(resto[i].clone());
                i += 1;
            }
            outros::comparar(&arqs, campos.as_deref())
        }
        "versao" | "--version" | "-V" => println!("nula-bench {}", env!("CARGO_PKG_VERSION")),
        _ => print!("{AJUDA}"),
    }
}
