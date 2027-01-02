#![forbid(unsafe_code)]

use sigmaos_sysctl::conf::{load_merged, parse_conf, proc_path, read_proc, write_proc};
use sigmaos_sysctl::SysctlManager;
use std::path::PathBuf;
use std::process;

fn config_path() -> PathBuf {
    dirs::state_dir()
        .map(|p| p.join("sigmaos/sysctl.json"))
        .unwrap_or_else(|| PathBuf::from("/var/lib/sigmaos/sysctl.json"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: {} <command> [args]", args[0]);
        eprintln!("Commands:");
        eprintln!("  get <name>              Get parameter value");
        eprintln!("  set <name> <value>      Set parameter value");
        eprintln!("  list [prefix]           List parameters");
        eprintln!("  remove <name>           Remove parameter");
        eprintln!("  path                    Show config path");
        eprintln!("  proc-get <name>         Read live /proc/sys value");
        eprintln!("  proc-set <name> <val>   Write live /proc/sys value");
        eprintln!("  conf-parse <file>       Parse a sysctl.conf-format file");
        eprintln!("  conf-list [dir]         Merged sysctl.d + /etc/sysctl.conf view");
        eprintln!("  apply [dir]             Apply merged config to /proc/sys");
        process::exit(1);
    }

    let mut manager = SysctlManager::new(config_path())?;

    match args[1].as_str() {
        "get" => {
            if args.len() < 3 {
                eprintln!("Usage: {} get <name>", args[0]);
                process::exit(1);
            }
            match manager.get(&args[2]) {
                Some(v) => println!("{}", v),
                None => {
                    eprintln!("Parameter not found: {}", args[2]);
                    process::exit(1);
                }
            }
        }
        "set" => {
            if args.len() < 4 {
                eprintln!("Usage: {} set <name> <value>", args[0]);
                process::exit(1);
            }
            manager.set(&args[2], &args[3])?;
            manager.save()?;
            println!("{} = {}", args[2], args[3]);
        }
        "list" => {
            let prefix = args.get(2).map(|s| s.as_str());
            for p in manager.list(prefix) {
                println!(
                    "{} = {} ({:?}{})",
                    p.name,
                    p.value,
                    p.param_type,
                    if p.persistent { "" } else { ", transient" }
                );
            }
        }
        "remove" => {
            if args.len() < 3 {
                eprintln!("Usage: {} remove <name>", args[0]);
                process::exit(1);
            }
            if manager.remove(&args[2]) {
                manager.save()?;
                println!("Removed {}", args[2]);
            } else {
                eprintln!("Parameter not found: {}", args[2]);
                process::exit(1);
            }
        }
        "path" => println!("{}", config_path().display()),
        "proc-get" => {
            if args.len() < 3 {
                eprintln!("Usage: {} proc-get <name>", args[0]);
                process::exit(1);
            }
            match read_proc(&args[2]) {
                Ok(v) => println!("{}", v),
                Err(e) => {
                    eprintln!("{}: {e}", args[2]);
                    process::exit(1);
                }
            }
        }
        "proc-set" => {
            if args.len() < 4 {
                eprintln!("Usage: {} proc-set <name> <value>", args[0]);
                process::exit(1);
            }
            if let Err(e) = write_proc(&args[2], &args[3]) {
                eprintln!("{}: {e}", args[2]);
                process::exit(1);
            }
            println!("{} = {}", args[2], args[3]);
        }
        "conf-parse" => {
            if args.len() < 3 {
                eprintln!("Usage: {} conf-parse <file>", args[0]);
                process::exit(1);
            }
            let text = std::fs::read_to_string(&args[2])?;
            for (k, v) in parse_conf(&text)? {
                println!("{k} = {v}");
            }
        }
        "conf-list" => {
            let dir = args.get(2).map(String::as_str).unwrap_or("/etc/sysctl.d");
            let merged = load_merged(
                std::path::Path::new(dir),
                std::path::Path::new("/etc/sysctl.conf"),
            )?;
            for (k, v) in merged {
                println!("{k} = {v}");
            }
        }
        "apply" => {
            let dir = args.get(2).map(String::as_str).unwrap_or("/etc/sysctl.d");
            let merged = load_merged(
                std::path::Path::new(dir),
                std::path::Path::new("/etc/sysctl.conf"),
            )?;
            let mut ok = 0;
            let mut failed = 0;
            for (k, v) in &merged {
                match write_proc(k, v) {
                    Ok(()) => {
                        println!("{k} = {v}");
                        ok += 1;
                    }
                    Err(e) => {
                        eprintln!("{k}: {e} (path {})", proc_path(k).display());
                        failed += 1;
                    }
                }
            }
            eprintln!("applied {ok}, failed {failed}");
            if failed > 0 {
                process::exit(1);
            }
        }
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            process::exit(1);
        }
    }
    Ok(())
}
