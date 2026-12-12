//! nula-defensivo: arquitetura defensiva mínima pros componentes do NulaOS.
//!
//! A ideia vem do Gerenciador de Tarefas do Windows como o Dave Plummer descreve:
//! a ferramenta que você abre quando o sistema está engasgado tem que ser a última
//! coisa a engasgar. Cada módulo é um padrão pequeno e independente:
//!
//! - [`unica`]: uma instância só, via socket Unix abstrato (some sozinho quando o
//!   processo morre, sem arquivo de trava velho).
//! - [`fixar`]: trava as páginas na RAM (mlockall) e pré-toca a pilha, pra não
//!   depender do disco quando a memória aperta.
//! - [`prioridade`]: nice, classe de E/S, tempo real leve, proteção contra o OOM e
//!   cgroup reservado. Tudo "melhor esforço" com relatório do que pegou.
//! - [`quadro`]: terminal que só redesenha as linhas que mudaram, num write só.
//! - [`leitor`]: lê arquivos do /proc com fd aberto uma vez e buffer fixo.
//! - [`sinais`]: sinais viram fd (signalfd) e entram no mesmo poll do resto.
//! - [`laco`]: poll + timerfd, sem espera ocupada.
//! - [`segredo`]: buffer de senha travado na RAM, fora de core dump, zerado ao sair.
//! - [`falha`]: caminho de falha seguro (restaura o terminal, mensagem curta, sai).

pub mod falha;
pub mod fixar;
pub mod laco;
pub mod leitor;
pub mod prioridade;
pub mod quadro;
pub mod segredo;
pub mod sinais;
pub mod unica;

/// Parte rápida do pacote defensivo: prioridade (nice, tempo real, E/S, OOM).
/// Custa microssegundos, então vem antes da primeira tela. Depois de mostrar
/// algo ao usuário, chame [`Relatorio::completar`] (RAM travada + cgroup), que
/// custa de 1 a 20 ms. Serviços que sobem antes do aperto (nula-oom, nula-sos
/// no tty12) chamam as duas logo de cara.
/// `nice` negativo e tempo real só pegam com CAP_SYS_NICE (root ou setcap).
pub fn blindar(perfil: &prioridade::Perfil) -> Relatorio {
    Relatorio { prioridade: prioridade::aplicar(perfil), ..Default::default() }
}

#[derive(Debug, Default)]
pub struct Relatorio {
    pub memoria_travada: fixar::Trava,
    pub prioridade: prioridade::Aplicado,
}

impl Relatorio {
    /// Parte lenta: trava a RAM (page fault em tudo que está mapeado) e entra
    /// no cgroup reservado (o kernel sincroniza RCU na migração, ~20 ms).
    pub fn completar(&mut self, perfil: &prioridade::Perfil) {
        self.memoria_travada = fixar::travar_tudo();
        fixar::pre_tocar_pilha(256 * 1024);
        prioridade::aplicar_cgroup(perfil, &mut self.prioridade);
    }
}

impl std::fmt::Display for Relatorio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ram={:?} {}", self.memoria_travada, self.prioridade)
    }
}

/// Último erro do sistema como io::Error.
pub(crate) fn erro() -> std::io::Error {
    std::io::Error::last_os_error()
}
