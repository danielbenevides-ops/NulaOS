//! nula-tela: o mínimo pra um componente do NulaOS pôr uma janela na tela.
//!
//! - [`wl`]: o protocolo do Wayland falado direto no socket (sem libwayland).
//!   Um pedido é escrito no buffer de saída sem alocar; eventos são lidos num
//!   buffer reaproveitado.
//! - [`shm`]: buffer de pixels em memória compartilhada (memfd).
//! - [`desenho`]: preencher, anel, linha, ponto e texto com borda suave.
//! - [`teclado`]: tecla do Wayland → texto, via libxkbcommon (o mapa de teclas
//!   vem do compositor, então ABNT2, US etc. funcionam sem configurar nada).
//!
//! Fonte: DejaVu Sans Mono 15 px rasterizada uma vez (Latin-1, 36 KB), embutida.

pub mod desenho;
pub mod shm;
pub mod teclado;
pub mod wl;

/// Paleta do NulaOS: fundo quase preto, linhas em cinza-oliva, cor só pra estado.
pub mod cor {
    pub const FUNDO: u32 = 0x050505;
    pub const LINHA: u32 = 0xb9b9ad;
    pub const APAGADO: u32 = 0x7d7d73;
    pub const AMBAR: u32 = 0xc9a15a;
    pub const AZUL: u32 = 0x8fa8b5;
    pub const ERRO: u32 = 0xb36a5e;
}
