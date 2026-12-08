#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-autostart — XDG autostart inspector CLI.
//!
//! Usage:
//!   sigmaos-autostart list [desktop]    # effective entries
//!   sigmaos-autostart all               # all entries incl. filtered
//!
//! Env XDG_CURRENT_DESKTOP, XDG_CONFIG_HOME, XDG_CONFIG_DIRS honored.

use desktop_startup as lib;
use std::path::PathBuf;
use std::process::ExitCode;

fn dirs() -> (PathBuf, Vec<PathBuf>) {
    let home = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"));
    let ch = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".config"));
    let cd: Vec<PathBuf> = std::env::var("XDG_CONFIG_DIRS")
        .unwrap_or_else(|_| "/etc/xdg".into())
        .split(':')
        .map(PathBuf::from)
        .collect();
    lib::autostart_dirs(&ch, &cd)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-autostart <list|all> [desktop]");
        return ExitCode::from(2);
    }
    let desktop = args.get(2).cloned().unwrap_or_else(lib::current_desktop);
    let (user_dir, sys_dirs) = dirs();
    let user = lib::scan_dir(&user_dir, "user");
    let mut system = Vec::new();
    for d in &sys_dirs {
        system.extend(lib::scan_dir(d, "system"));
    }
    match args[1].as_str() {
        "list" => {
            let eff = lib::effective(system.clone(), user.clone(), &desktop);
            println!(
                "desktop: {desktop} — {} entr{}",
                eff.len(),
                if eff.len() == 1 { "y" } else { "ies" }
            );
            for e in &eff {
                println!("  {:<40} {}", e.name, e.exec);
            }
            ExitCode::SUCCESS
        }
        "all" => {
            let all = lib::merge(system, user);
            for e in &all {
                let run = lib::should_run(e, &desktop);
                println!(
                    "{} {:<40} {} {}",
                    if run { "RUN " } else { "skip" },
                    e.name,
                    e.exec,
                    e.source
                );
            }
            println!("{} total", all.len());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-autostart <list|all> [desktop]");
            ExitCode::from(2)
        }
    }
}
