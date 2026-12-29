use std::io::{self, Write};

use anyhow::Context;
use clap::Parser;

use prunix::analyzer;
use prunix::cli::{Cli, parse_selection};
use prunix::config::Config;
use prunix::executor;
use prunix::output;
use prunix::safety::SafetyPolicy;
use prunix::scanner;

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("ERROR: {err:#}");
            std::process::exit(2);
        }
    }
}

fn run() -> anyhow::Result<i32> {
    let cli = Cli::parse();
    let config = Config::from_cli(cli)?;

    let policy = SafetyPolicy::new(config.root.clone(), config.home.clone());
    let scan = scanner::scan(&config);
    let candidates = analyzer::analyze(scan.discovered, config.min_size_mb);
    let displayed = output::displayed_candidates(&candidates, config.limit);
    let container_report = config
        .category
        .includes_container()
        .then(scanner::container::report);

    if config.json {
        let report =
            output::json_report(&config, &candidates, displayed, container_report.as_ref())?;
        println!("{report}");
    } else {
        output::table::print_header(env!("CARGO_PKG_VERSION"), &config);
        for line in &scan.logs {
            println!("{line}");
        }
        if displayed.is_empty() {
            println!();
            println!("No directory candidates found.");
        } else {
            output::table::print_candidates(displayed, candidates.len());
        }
        if let Some(report) = &container_report {
            output::table::print_container_report(report);
        }
    }

    if !config.execute {
        if !config.json {
            println!();
            println!("DRY-RUN complete. Nothing was deleted.");
            println!("Use --execute to enable cleanup.");
        }
        return Ok(0);
    }

    if displayed.is_empty()
        && !config.category.includes_system()
        && !config.category.includes_container()
    {
        return Ok(0);
    }

    let selected = if displayed.is_empty() {
        Vec::new()
    } else if config.assume_yes {
        (0..displayed.len()).collect::<Vec<_>>()
    } else {
        if !config.json {
            println!();
        }
        let answer = prompt_line(
            "Select directories [all / 1-5,8 / Enter=cancel]: ",
            config.json,
        )?;
        match parse_selection(&answer, displayed.len()) {
            Ok(Some(selection)) => selection,
            Ok(None) => {
                emit_line(config.json, "Cancelled.");
                return Ok(0);
            }
            Err(message) => anyhow::bail!(message),
        }
    };

    if !config.assume_yes {
        if config.json {
            eprintln!("Selected directories: {}", selected.len());
            eprintln!("System and container maintenance will also run if included.");
        } else {
            println!();
            println!("Selected directories: {}", selected.len());
            println!("System and container maintenance will also run if included.");
            println!();
        }

        let confirm = prompt_line("Confirm execution? [y/N]: ", config.json)?;
        if !matches!(confirm.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            emit_line(config.json, "Cancelled.");
            return Ok(0);
        }
    }

    let mut failed = false;

    if !selected.is_empty() {
        let summary = executor::execute_candidates(displayed, &selected, &policy);
        output::table::print_execution_results(&summary, config.json);
        if summary.failed > 0 {
            failed = true;
        }
    }

    if config.category.includes_system() {
        let steps = executor::system::run_maintenance();
        output::table::print_maintenance("SYSTEM", &steps, config.json);
    }

    if config.category.includes_container() {
        let steps = executor::container::run_maintenance();
        output::table::print_maintenance("CONTAINER", &steps, config.json);
        emit_line(config.json, "Persistent volumes were not touched.");
    }

    emit_line(config.json, "");
    emit_line(config.json, "Linux Development Cleaner finished.");

    Ok(if failed { 1 } else { 0 })
}

fn prompt_line(prompt: &str, json_mode: bool) -> anyhow::Result<String> {
    if json_mode {
        eprint!("{prompt}");
        io::stderr().flush().context("failed to flush stderr")?;
    } else {
        print!("{prompt}");
        io::stdout().flush().context("failed to flush stdout")?;
    }

    let mut line = String::new();
    let read = io::stdin()
        .read_line(&mut line)
        .context("failed to read from stdin")?;
    if read == 0 {
        return Ok(String::new());
    }
    Ok(line.trim_end_matches(['\n', '\r']).to_string())
}

fn emit_line(json_mode: bool, line: &str) {
    if json_mode {
        eprintln!("{line}");
    } else {
        println!("{line}");
    }
}
