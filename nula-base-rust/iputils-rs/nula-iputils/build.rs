// Argumentos de link do nula-iputils (valem pro build.sh e pro template do xbps-src):
// -z separate-code: cada segmento começa numa página nova (sem isso o rust-lld começa o código
//   no meio de uma página e o processo ocupa 4 KB a mais que o C);
// -T frio.ld: código e textos do arping e do clockdiff em segmentos separados (ver frio.ld).
fn main() {
    let d = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=frio.ld");
    println!("cargo:rustc-link-arg-bins=-Wl,-z,separate-code");
    println!("cargo:rustc-link-arg-bins=-Wl,-T,{d}/frio.ld");
}
