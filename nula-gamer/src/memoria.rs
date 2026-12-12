//! O que o daemon aprendeu de cada jogo: guarda no disco e usa no próximo exec.
//! Jogo achado por comportamento (sem estar em lista nenhuma) vira jogo conhecido:
//! da segunda vez entra no modo jogo no exec, já no nível de potência que ele costuma usar.
//! Arquivo de texto: chave<TAB>nível<TAB>vezes<TAB>unix. Grava só quando um jogo fecha.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const MAX: usize = 300;

pub fn dir_dados() -> PathBuf {
    std::env::var_os("NULA_GAMER_DADOS").map(PathBuf::from).unwrap_or_else(|| "/var/lib/nula-gamer".into())
}

pub struct Memoria {
    m: BTreeMap<String, (u8, u32, u64)>,
}

fn agora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Memoria {
    pub fn carregar() -> Memoria {
        let mut m = BTreeMap::new();
        if let Ok(t) = fs::read_to_string(dir_dados().join("jogos")) {
            for l in t.lines() {
                let c: Vec<&str> = l.split('\t').collect();
                if let [k, n, v, ts] = c.as_slice() {
                    if let (Ok(n), Ok(v), Ok(ts)) = (n.parse(), v.parse(), ts.parse()) {
                        m.insert(k.to_string(), (n, v, ts));
                    }
                }
            }
        }
        Memoria { m }
    }

    pub fn nivel(&self, chave: &str) -> Option<u8> {
        self.m.get(chave).map(|x| x.0)
    }

    pub fn len(&self) -> usize {
        self.m.len()
    }

    pub fn lembrar(&mut self, chave: &str, nivel: u8) {
        let e = self.m.entry(chave.to_string()).or_insert((nivel, 0, 0));
        e.0 = nivel;
        e.1 += 1;
        e.2 = agora();
        // limite: some o jogo mais antigo
        while self.m.len() > MAX {
            let velho = self.m.iter().min_by_key(|(_, v)| v.2).map(|(k, _)| k.clone());
            match velho {
                Some(k) => self.m.remove(&k),
                None => break,
            };
        }
        self.salvar();
    }

    fn salvar(&self) {
        let d = dir_dados();
        fs::create_dir_all(&d).ok();
        let mut s = String::new();
        for (k, (n, v, ts)) in &self.m {
            s.push_str(&format!("{}\t{}\t{}\t{}\n", k, n, v, ts));
        }
        let tmp = d.join("jogos.tmp");
        if fs::write(&tmp, s).is_ok() {
            fs::rename(&tmp, d.join("jogos")).ok();
        }
    }
}
