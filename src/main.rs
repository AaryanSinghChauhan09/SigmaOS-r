//! SigmaOS-r CLI — R package DESCRIPTION parsing and library queries.
//!
//! Commands:
//!   describe <DESCRIPTION>   Parse and show package metadata
//!   deps <DESCRIPTION>       List dependency fields (Depends/Imports/LinkingTo)
//!   check <DESCRIPTION>      Verify deps against an installed library
//!   installed [--lib DIR]    List installed packages in a library
//!   version <v1> <v2>...     Compare/normalize R version strings

use std::collections::BTreeMap;
use std::process::exit;

use sigmaos_r::{Description, RLibrary, RVersion, parse_deps, version_satisfies};

fn usage() -> ! {
    eprintln!("Usage: sigmaos-r <command> [args]");
    eprintln!("  describe <file>        Show parsed DESCRIPTION fields");
    eprintln!("  deps <file>            List Depends/Imports/LinkingTo entries");
    eprintln!("  check <file> [--lib D] Check deps vs installed library");
    eprintln!("  installed [--lib D]    List installed packages");
    eprintln!("  version <v>...         Parse/normalize version strings");
    exit(2);
}

fn read_description(path: &str) -> Description {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("sigmaos-r: cannot read {path}: {e}");
        exit(1);
    });
    Description::parse(&text).unwrap_or_else(|e| {
        eprintln!("sigmaos-r: {e}");
        exit(1);
    })
}

fn lib_arg(args: &[String]) -> RLibrary {
    if let Some(pos) = args.iter().position(|a| a == "--lib")
        && let Some(dir) = args.get(pos + 1)
    {
        return RLibrary::new(dir);
    }
    RLibrary::default_site()
}

fn print_deps(label: &str, deps: &[(String, String)]) {
    if deps.is_empty() {
        return;
    }
    println!("{label}:");
    for (name, spec) in deps {
        if spec.is_empty() {
            println!("  {name}");
        } else {
            println!("  {name} ({spec})");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }

    match args[0].as_str() {
        "describe" => {
            let d = read_description(args.get(1).map(String::as_str).unwrap_or_else(|| usage()));
            println!("Package: {}", d.package);
            println!("Version: {}", d.version);
            if !d.title.is_empty() {
                println!("Title: {}", d.title);
            }
            if !d.description.is_empty() {
                println!("Description: {}", d.description);
            }
            print_deps("Depends", &d.depends);
            print_deps("Imports", &d.imports);
            print_deps("LinkingTo", &d.linking_to);
        }
        "deps" => {
            let d = read_description(args.get(1).map(String::as_str).unwrap_or_else(|| usage()));
            for field in ["depends", "imports", "linkingto"] {
                if let Some(raw) = d.fields.get(field) {
                    println!("{field}:");
                    for (name, spec) in parse_deps(raw) {
                        println!(
                            "  {name}{}",
                            if spec.is_empty() {
                                String::new()
                            } else {
                                format!(" ({spec})")
                            }
                        );
                    }
                }
            }
        }
        "check" => {
            let d = read_description(args.get(1).map(String::as_str).unwrap_or_else(|| usage()));
            let lib = lib_arg(&args);
            let installed: BTreeMap<String, String> = lib.installed_versions();
            match d.check_dependencies(&installed) {
                Ok(()) => println!("{}: all dependencies satisfied", d.package),
                Err(e) => {
                    eprintln!("sigmaos-r: {e}");
                    exit(1);
                }
            }
        }
        "satisfies" => {
            // sigmaos-r satisfies <installed-ver> <spec>
            let have = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let spec = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let v = RVersion::parse(have).unwrap_or_else(|e| {
                eprintln!("sigmaos-r: {e}");
                exit(1);
            });
            println!(
                "{}",
                if version_satisfies(&v, spec) {
                    "yes"
                } else {
                    "no"
                }
            );
        }
        "installed" => {
            let lib = lib_arg(&args);
            for name in lib.installed() {
                match lib.description(&name) {
                    Ok(d) => println!("{name}\t{}", d.version),
                    Err(_) => println!("{name}\t?"),
                }
            }
        }
        "version" => {
            for v in args.iter().skip(1) {
                match RVersion::parse(v) {
                    Ok(r) => println!("{v} -> {}", r.dotted()),
                    Err(e) => {
                        eprintln!("sigmaos-r: {e}");
                        exit(1);
                    }
                }
            }
        }
        _ => usage(),
    }
}
