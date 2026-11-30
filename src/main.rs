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
                println!("{} = {} ({:?}{})",
                    p.name, p.value, p.param_type,
                    if p.persistent { "" } else { ", transient" });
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
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            process::exit(1);
        }
    }
    Ok(())
}
