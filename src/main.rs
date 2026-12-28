use anyhow::Result;
use clap::{Parser, Subcommand};
use dormant::{
    scan,
    store::{Config, Store},
    ui,
};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};

#[derive(Parser)]
#[command(version, about = "Let a project rest. Keep the work that matters.")]
struct Cli {
    #[arg(long, global=true, value_parser=["sakura", "yuki"])]
    theme: Option<String>,
    #[arg(long, global = true)]
    no_splash: bool,
    #[arg(long, global = true)]
    reduced_motion: bool,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    Add {
        path: PathBuf,
    },
    Scan,
    Inspect {
        project: String,
    },
    Audit,
    Sleep {
        project: String,
        #[arg(long)]
        dry_run: bool,
    },
    Wake {
        project: String,
    },
    History {
        project: Option<String>,
    },
    Recover,
    Theme {
        #[command(subcommand)]
        action: ThemeAction,
    },
    Ambient,
}
#[derive(Subcommand)]
enum ThemeAction {
    List,
    Set {
        #[arg(value_parser=["sakura", "yuki"])]
        id: String,
    },
    Preview {
        #[arg(value_parser=["sakura", "yuki"])]
        id: String,
    },
}

fn main() {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({"schema":1,"error":{"reason":"operation_failed","message":e.to_string(),"suggested_action":"Inspect the project and resolve the reported issue"}})
                );
            } else {
                eprintln!("DORMANT: {}", dormant::safe_text(&format!("{e:#}")));
            }
            std::process::exit(1);
        }
    }
}
fn emit(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
fn run(cli: Cli) -> Result<i32> {
    let mut config = Config::load()?;
    if let Some(theme) = cli.theme {
        config.appearance.theme = theme;
    }
    if cli.reduced_motion {
        config.appearance.motion = "reduced".into();
    }
    let store = Store::open()?;
    match cli.command {
        Some(Cmd::Add { path }) => {
            let p = store.add(&path)?;
            emit(&serde_json::json!({"schema":1,"project":p}))?;
        }
        Some(Cmd::Scan | Cmd::Audit) => {
            let scans: Vec<_> = store.projects()?.iter().map(scan::scan).collect();
            emit(&serde_json::json!({"schema":1,"projects":scans}))?;
        }
        Some(Cmd::Inspect { project }) => emit(&scan::scan(&store.resolve(&project)?))?,
        Some(Cmd::Sleep { project, dry_run }) => {
            let report = scan::scan(&store.resolve(&project)?);
            if dry_run {
                emit(&report)?;
            } else if io::stdout().is_terminal() && io::stdin().is_terminal() && !cli.json {
                ui::run(&store, &mut config, false, Some(project), true)?;
            } else {
                emit(
                    &serde_json::json!({"schema":1,"error":{"reason":"review_required","suggested_action":"Open dormant interactively to review safety blockers"}}),
                )?;
                return Ok(3);
            }
        }
        Some(Cmd::Wake { project }) => {
            let p = store.resolve(&project)?;
            emit(
                &serde_json::json!({"schema":1,"project":p.id,"error":{"reason":"no_restorable_snapshot","suggested_action":"No files have been quarantined by this development build"}}),
            )?;
            return Ok(3);
        }
        Some(Cmd::History { project }) => {
            let id = project
                .map(|p| store.resolve(&p).map(|p| p.id))
                .transpose()?;
            emit(&serde_json::json!({"schema":1,"operations":store.history(id.as_deref())?}))?;
        }
        Some(Cmd::Recover) => emit(
            &serde_json::json!({"schema":1,"status":"no_pending_operations","note":"This build does not mutate project content"}),
        )?,
        Some(Cmd::Theme {
            action: ThemeAction::List,
        }) => emit(
            &serde_json::json!({"schema":1,"themes":[{"id":"sakura","name":"Cherry dusk"},{"id":"yuki","name":"Snow on silver"}]}),
        )?,
        Some(Cmd::Theme {
            action: ThemeAction::Set { id },
        }) => {
            config.appearance.theme = id;
            config.save()?;
            emit(
                &serde_json::json!({"schema":1,"theme":config.appearance.theme,"status":"Saved"}),
            )?;
        }
        Some(Cmd::Theme {
            action: ThemeAction::Preview { id },
        }) => {
            config.appearance.theme = id;
            ui::run(&store, &mut config, true, None, false)?;
        }
        Some(Cmd::Ambient) => ui::run(&store, &mut config, true, None, false)?,
        None if io::stdout().is_terminal() && io::stdin().is_terminal() && !cli.json => {
            ui::run(&store, &mut config, false, None, false)?
        }
        None => {
            use clap::CommandFactory;
            Cli::command().print_help()?;
            println!();
        }
    }
    Ok(0)
}
