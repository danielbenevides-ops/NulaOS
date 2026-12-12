//! nula-runit: um binário só (multicall) com o runit e os utilitários em C do void-runit, em Rust.
mod chpst;
mod common;
mod init;
mod runsv;
mod runsvdir;
mod sv;
mod svlogd;
mod voidtools;

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    if args.is_empty() {
        args.push("nula-runit".into());
    }
    let full = args[0].clone();
    let mut name = common::basename(&full).to_string();
    // "nula-runit <programa> args..."
    if name == "nula-runit" {
        if args.len() < 2 {
            common::eprint(&["usage: nula-runit runit|runit-init|runsvdir|runsv|sv|svlogd|utmpset|chpst|runsvchdir|halt|poweroff|reboot|pause|vlogger|envdir|envuidgid|pgrphack|setuidgid|setlock|softlimit [args...]"]);
            common::exit(100);
        }
        args.remove(0);
        name = common::basename(&args[0]).to_string();
    }
    match name.as_str() {
        "runsv" => runsv::main(args),
        "sv" => sv::main(args),
        "runsvdir" => runsvdir::main(args),
        "runit" => init::runit(args),
        "runit-init" | "init" => init::runit_init(args),
        "runsvchdir" => init::runsvchdir(args),
        "chpst" | "envdir" | "envuidgid" | "pgrphack" | "setuidgid" | "setlock" | "softlimit" => chpst::main(args),
        "svlogd" => svlogd::svlogd(args),
        "utmpset" => svlogd::utmpset(args),
        "pause" => voidtools::pause(args),
        "vlogger" | "logger" | "run" => voidtools::vlogger(args),
        n if n.starts_with("halt") || n.starts_with("reboot") || n.starts_with("poweroff") => voidtools::halt(args),
        _ => {
            // /etc/init.d/<serviço> -> sv no modo LSB
            if full.contains("/init.d/") {
                sv::main(args)
            } else {
                common::eprint(&["nula-runit: unknown program: ", &name]);
                common::exit(100)
            }
        }
    }
}
