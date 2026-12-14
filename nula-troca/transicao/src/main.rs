//! nula-transicao: o ∅ do NulaOS na troca Nula ⇄ Windows.
//!
//! `nula-transicao saida`: cobre a tela (camada overlay do Wayland) com o
//! fundo #050505 enquanto o ∅ se desenha em traço fino cinza-oliva. Escreve
//! "pronto" na saída padrão quando a tela está toda coberta e fica parado.
//! O nula-windows hiberna nesse ponto; o processo dorme junto e acorda com o
//! Nula. Ao receber SIGUSR1 (ou SIGTERM) o ∅ se abre e some, mostrando a
//! área de trabalho de novo, e o programa sai.
//!
//! `nula-transicao demo`: entra, segura 1,2 s e sai (pra ver a animação).
//! `nula-transicao quadros PASTA`: grava a animação em PPM, sem Wayland.

use std::f32::consts::{PI, TAU};
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
    Connection, QueueHandle,
};

// Cores do NulaOS.
const FUNDO: [f32; 3] = [5.0 / 255.0, 5.0 / 255.0, 5.0 / 255.0]; // #050505
const TRACO: [f32; 3] = [185.0 / 255.0, 185.0 / 255.0, 173.0 / 255.0]; // #b9b9ad

// Tempos (ms).
const ENTRADA: f32 = 700.0;
const SAIDA: f32 = 650.0;
const LIMITE_SEGURA: Duration = Duration::from_secs(180);

static ACORDA: AtomicBool = AtomicBool::new(false);

extern "C" fn ao_sinal(_: libc::c_int) {
    ACORDA.store(true, Ordering::SeqCst);
}

/// Estado visual de um quadro.
#[derive(Clone, Copy, Debug)]
struct Quadro {
    fundo: f32,   // opacidade do fundo, 0..1
    anel: f32,    // quanto do círculo está desenhado, 0..1
    risco: f32,   // quanto do traço diagonal está desenhado, 0..1
    simbolo: f32, // opacidade do ∅, 0..1
    escala: f32,  // raio relativo do ∅
}

fn suave(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn trecho(t: f32, de: f32, ate: f32) -> f32 {
    suave((t - de) / (ate - de))
}

fn quadro_entrada(ms: f32) -> Quadro {
    Quadro {
        fundo: trecho(ms, 0.0, 350.0),
        anel: trecho(ms, 150.0, 560.0),
        risco: trecho(ms, 450.0, ENTRADA),
        simbolo: 1.0,
        escala: 1.0,
    }
}

fn quadro_saida(ms: f32) -> Quadro {
    let s = trecho(ms, 0.0, 400.0);
    Quadro {
        fundo: 1.0 - trecho(ms, 250.0, SAIDA),
        anel: 1.0,
        risco: 1.0,
        simbolo: 1.0 - s,
        escala: 1.0 + 0.18 * s,
    }
}

/// Desenha um quadro em ARGB8888 pré-multiplicado (little-endian: B G R A).
fn desenhar(buf: &mut [u8], w: usize, h: usize, q: Quadro) {
    let a = q.fundo;
    let px_fundo = [
        (FUNDO[2] * a * 255.0 + 0.5) as u8,
        (FUNDO[1] * a * 255.0 + 0.5) as u8,
        (FUNDO[0] * a * 255.0 + 0.5) as u8,
        (a * 255.0 + 0.5) as u8,
    ];
    for p in buf[..w * h * 4].chunks_exact_mut(4) {
        p.copy_from_slice(&px_fundo);
    }
    if q.simbolo <= 0.0 || (q.anel <= 0.0 && q.risco <= 0.0) {
        return;
    }

    let m = w.min(h) as f32;
    let r = 0.085 * m * q.escala;
    let lw = (0.0035 * m).max(2.0); // traço fino
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    // Diagonal do ∅: de baixo-esquerda pra cima-direita, passando do anel.
    let ext = r * 1.32;
    let (dx, dy) = (PI / 4.0).sin_cos();
    let p0 = (cx - ext * dy, cy + ext * dx);
    let p1 = (cx + ext * dy, cy - ext * dx);
    let fim = (p0.0 + (p1.0 - p0.0) * q.risco, p0.1 + (p1.1 - p0.1) * q.risco);

    let marg = ext + lw * 2.0;
    let x0 = ((cx - marg).floor().max(0.0)) as usize;
    let x1 = ((cx + marg).ceil() as usize).min(w);
    let y0 = ((cy - marg).floor().max(0.0)) as usize;
    let y1 = ((cy + marg).ceil() as usize).min(h);

    for y in y0..y1 {
        for x in x0..x1 {
            let fx = x as f32 + 0.5 - cx;
            let fy = y as f32 + 0.5 - cy;
            let mut cob = 0.0f32;

            // Anel, desenhado a partir do topo no sentido horário.
            if q.anel > 0.0 {
                let d = (fx * fx + fy * fy).sqrt();
                let c = (lw / 2.0 - (d - r).abs() + 0.5).clamp(0.0, 1.0);
                if c > 0.0 {
                    let u = (fy.atan2(fx) + PI / 2.0).rem_euclid(TAU) / TAU;
                    let borda = ((q.anel - u) * TAU * r + 0.5).clamp(0.0, 1.0);
                    cob = cob.max(c * borda);
                }
            }
            // Traço diagonal.
            if q.risco > 0.0 {
                let (ax, ay) = (p0.0 - cx, p0.1 - cy);
                let (bx, by) = (fim.0 - cx, fim.1 - cy);
                let (vx, vy) = (bx - ax, by - ay);
                let l2 = vx * vx + vy * vy;
                let t = if l2 > 0.0 {
                    (((fx - ax) * vx + (fy - ay) * vy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (qx, qy) = (ax + vx * t - fx, ay + vy * t - fy);
                let d = (qx * qx + qy * qy).sqrt();
                cob = cob.max((lw / 2.0 - d + 0.5).clamp(0.0, 1.0));
            }
            if cob <= 0.0 {
                continue;
            }
            let k = cob * q.simbolo;
            let i = (y * w + x) * 4;
            let out_a = k + a * (1.0 - k);
            for (j, ch) in [2usize, 1, 0].iter().enumerate() {
                let v = TRACO[*ch] * k + FUNDO[*ch] * a * (1.0 - k);
                buf[i + j] = (v * 255.0 + 0.5) as u8;
            }
            buf[i + 3] = (out_a * 255.0 + 0.5) as u8;
        }
    }
}

fn gravar_quadros(pasta: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(pasta)?;
    let (w, h) = (640usize, 360usize);
    let mut buf = vec![0u8; w * h * 4];
    let mut n = 0;
    let mut grava = |q: Quadro, n: &mut usize| -> std::io::Result<()> {
        desenhar(&mut buf, w, h, q);
        // Compõe sobre um "desktop" cinza médio pra ver a transparência.
        let mut f = std::fs::File::create(format!("{pasta}/q{:03}.ppm", *n))?;
        write!(f, "P6\n{w} {h}\n255\n")?;
        let mut px = Vec::with_capacity(w * h * 3);
        for p in buf.chunks_exact(4) {
            let a = p[3] as f32 / 255.0;
            let fundo = 70.0 * (1.0 - a);
            px.push((p[2] as f32 + fundo) as u8);
            px.push((p[1] as f32 + fundo) as u8);
            px.push((p[0] as f32 + fundo) as u8);
        }
        f.write_all(&px)?;
        *n += 1;
        Ok(())
    };
    let mut t = 0.0;
    while t <= ENTRADA {
        grava(quadro_entrada(t), &mut n)?;
        t += 1000.0 / 30.0;
    }
    for _ in 0..15 {
        grava(quadro_entrada(ENTRADA), &mut n)?;
    }
    let mut t = 0.0;
    while t <= SAIDA + 40.0 {
        grava(quadro_saida(t), &mut n)?;
        t += 1000.0 / 30.0;
    }
    println!("{n} quadros em {pasta}");
    Ok(())
}

#[derive(PartialEq, Clone, Copy)]
enum Fase {
    Entrando(Instant),
    Segurando(Instant),
    Saindo(Instant),
    Fim,
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,
    pool: Option<SlotPool>,
    layer: LayerSurface,
    tam: Option<(u32, u32)>,
    fase: Fase,
    demo: bool,
    avisou: bool,
    fechado: bool,
}

impl App {
    fn quadro(&self) -> Option<Quadro> {
        match self.fase {
            Fase::Entrando(t0) => Some(quadro_entrada(t0.elapsed().as_secs_f32() * 1000.0)),
            Fase::Segurando(_) => Some(quadro_entrada(ENTRADA)),
            Fase::Saindo(t0) => Some(quadro_saida(t0.elapsed().as_secs_f32() * 1000.0)),
            Fase::Fim => None,
        }
    }

    fn avancar(&mut self) {
        let agora = Instant::now();
        self.fase = match self.fase {
            Fase::Entrando(t0) if agora - t0 >= Duration::from_millis(ENTRADA as u64) => {
                if !self.avisou {
                    println!("pronto");
                    let _ = std::io::stdout().flush();
                    self.avisou = true;
                }
                Fase::Segurando(agora)
            }
            Fase::Segurando(t0) => {
                let limite = if self.demo { Duration::from_millis(1200) } else { LIMITE_SEGURA };
                if ACORDA.load(Ordering::SeqCst) || agora - t0 >= limite {
                    Fase::Saindo(agora)
                } else {
                    Fase::Segurando(t0)
                }
            }
            Fase::Saindo(t0) if agora - t0 >= Duration::from_millis(SAIDA as u64 + 20) => Fase::Fim,
            f => f,
        };
    }

    fn pintar(&mut self) {
        let (Some((w, h)), Some(q)) = (self.tam, self.quadro()) else { return };
        let (w, h) = (w as i32, h as i32);
        let stride = w * 4;
        let pool = self.pool.get_or_insert_with(|| {
            SlotPool::new((stride * h) as usize * 2, &self.shm).expect("pool de memória")
        });
        let Ok((buffer, canvas)) =
            pool.create_buffer(w, h, stride, wl_shm::Format::Argb8888)
        else {
            return;
        };
        desenhar(canvas, w as usize, h as usize, q);
        let s = self.layer.wl_surface();
        s.damage_buffer(0, 0, w, h);
        if buffer.attach_to(s).is_ok() {
            self.layer.commit();
        }
    }
}

fn principal(demo: bool) -> Result<(), String> {
    unsafe {
        libc::signal(libc::SIGUSR1, ao_sinal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, ao_sinal as *const () as libc::sighandler_t);
    }
    let conn = Connection::connect_to_env().map_err(|e| format!("sem Wayland: {e}"))?;
    let (globals, mut fila) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = fila.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shell = LayerShell::bind(&globals, &qh).map_err(|_| "o compositor não tem layer-shell".to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;

    let surface = compositor.create_surface(&qh);
    let layer = shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("nula-transicao"), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, 0);
    layer.commit();

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool: None,
        layer,
        tam: None,
        fase: Fase::Entrando(Instant::now()),
        demo,
        avisou: false,
        fechado: false,
    };

    // Espera o primeiro configure pra saber o tamanho da tela.
    while app.tam.is_none() && !app.fechado {
        fila.blocking_dispatch(&mut app).map_err(|e| e.to_string())?;
    }
    app.fase = Fase::Entrando(Instant::now());

    let fd = conn.as_fd().as_raw_fd();
    while app.fase != Fase::Fim && !app.fechado {
        app.avancar();
        let parado = matches!(app.fase, Fase::Segurando(_));
        if !parado || !app.avisou {
            app.pintar();
        }
        fila.dispatch_pending(&mut app).map_err(|e| e.to_string())?;
        let _ = conn.flush();
        // Enquanto segura, acorda de 100 em 100 ms pra ver o sinal; animando, ~60 Hz.
        let espera = if parado { 100 } else { 16 };
        if let Some(g) = conn.prepare_read() {
            let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let n = unsafe { libc::poll(&mut p, 1, espera) };
            if n > 0 {
                let _ = g.read();
            }
        } else {
            std::thread::sleep(Duration::from_millis(espera as u64));
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let r = match args.get(1).map(String::as_str) {
        Some("saida") => principal(false),
        Some("demo") => principal(true),
        Some("quadros") => match args.get(2) {
            Some(p) => gravar_quadros(p).map_err(|e| e.to_string()),
            None => Err("uso: nula-transicao quadros PASTA".into()),
        },
        _ => Err("uso: nula-transicao saida | demo | quadros PASTA".into()),
    };
    if let Err(e) = r {
        eprintln!("nula-transicao: {e}");
        std::process::exit(1);
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.fechado = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        let (w, h) = c.new_size;
        if w > 0 && h > 0 {
            if self.tam != Some((w, h)) {
                self.pool = None;
            }
            self.tam = Some((w, h));
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}

delegate_compositor!(App);
delegate_output!(App);
delegate_layer!(App);
delegate_shm!(App);
delegate_registry!(App);
