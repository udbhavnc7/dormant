use anyhow::Result;
use clap::{Parser, Subcommand};
use dormant::{
    lifecycle, scan,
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
    #[arg(long, global=true, value_parser=["sakura", "momiji", "yuki", "bamboo", "moonlight", "shrine", "mountains", "lanterns"])]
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
    /// Create a disposable practice project and open the guided dashboard.
    Demo,
    /// Register an npm project folder (does not move any files).
    Add {
        path: PathBuf,
    },
    /// Check registered projects without changing files.
    Scan,
    Inspect {
        project: String,
    },
    Audit,
    /// Put dependencies aside; frees zero bytes.
    Sleep {
        project: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Restore sleeping dependencies to the project.
    Wake {
        project: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Verify npm can reproduce the saved dependencies.
    Rehearse {
        project: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Permanently delete a snapshot after a successful reinstall check.
    Reclaim {
        project: String,
        #[arg(long)]
        dry_run: bool,
    },
    History {
        project: Option<String>,
    },
    Recover {
        project: Option<String>,
    },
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
        #[arg(value_parser=["sakura", "momiji", "yuki", "bamboo", "moonlight", "shrine", "mountains", "lanterns"])]
        id: String,
    },
    Preview {
        #[arg(value_parser=["sakura", "momiji", "yuki", "bamboo", "moonlight", "shrine", "mountains", "lanterns"])]
        id: String,
    },
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let wants_json = args.iter().any(|a| a == "--json");
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            if wants_json
                && !matches!(
                    e.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                )
            {
                println!(
                    "{}",
                    serde_json::json!({"schema":1,"error":{"reason":"invalid_arguments","message":dormant::safe_text(&e.to_string()),"suggested_action":"Run dormant --help or dormant theme list"}})
                );
                std::process::exit(2);
            }
            e.exit();
        }
    };
    let json = cli.json;
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            let message = e.to_string();
            let code = if message.contains("Recovery required") {
                4
            } else if message.to_lowercase().contains("cancelled") {
                130
            } else if message.contains("Ambiguous") || message.contains("No registered project") {
                2
            } else if message.contains("Safety refusal")
                || message.contains("inspection only")
                || message.contains("Inspection only")
                || message.contains("occupied")
                || message.contains("changed")
                || message.contains("stale")
            {
                3
            } else {
                1
            };
            if json {
                println!(
                    "{}",
                    serde_json::json!({"schema":1,"error":{"reason":if code==4{"recovery_required"}else if code==3{"safety_refusal"}else{"operation_failed"},"message":e.to_string(),"suggested_action":if code==4{"Run dormant recover"}else{"Inspect the project and resolve the reported issue"}}})
                );
            } else {
                eprintln!("DORMANT: {}", dormant::safe_text(&format!("{e:#}")));
            }
            std::process::exit(code);
        }
    }
}
fn emit(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
fn interactive(json: bool) -> bool {
    !json && io::stdin().is_terminal() && io::stdout().is_terminal()
}
fn confirm(word: &str) -> Result<bool> {
    use std::io::Write;
    print!("Type {word} to confirm, or Enter to cancel: ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim() == word)
}
fn refuse() -> Result<i32> {
    emit(
        &serde_json::json!({"schema":1,"error":{"reason":"review_required","suggested_action":"Run dormant interactively; mutations cannot be piped or confirmed with --yes"}}),
    )?;
    Ok(3)
}
fn run(cli: Cli) -> Result<i32> {
    let mut config = Config::load()?;
    if cli.no_splash {
        config.appearance.splash = "never".into();
    }
    if let Some(theme) = cli.theme {
        config.appearance.theme = theme;
    }
    if cli.reduced_motion {
        config.appearance.motion = "reduced".into();
    }
    let store = Store::open()?;
    match cli.command {
        Some(Cmd::Demo) => {
            let root = dormant::onboarding::practice_root(&store.home)?;
            let project = store.add(&root)?;
            if interactive(cli.json) {
                ui::run(&store, &mut config, false, Some(project.id), false)?;
            } else {
                emit(
                    &serde_json::json!({"schema":1,"project":project,"hint":"Synthetic practice data. Try sleep then wake; reinstall checks intentionally refuse this offline fixture."}),
                )?;
            }
        }
        Some(Cmd::Add { path }) => {
            let p = store.add(&path)?;
            emit(&serde_json::json!({"schema":1,"project":p}))?;
        }
        Some(Cmd::Scan) => {
            let scans: Vec<_> = store.projects()?.iter().map(scan::scan).collect();
            emit(&serde_json::json!({"schema":1,"projects":scans}))?;
        }
        Some(Cmd::Audit) => {
            let scans: Vec<_> = store.projects()?.iter().map(scan::scan).collect();
            emit(
                &serde_json::json!({"schema":1,"projects":scans,"snapshots":lifecycle::snapshots(&store)?,"capability":if lifecycle::supported(){"Linux ext4/tmpfs guards; actual filesystem checked during review"}else{"Inspection only"}}),
            )?;
        }
        Some(Cmd::Inspect { project }) => {
            let p = store.resolve(&project)?;
            let snapshot = lifecycle::active(&store, &p.id)?;
            let proof = snapshot
                .as_ref()
                .map(|s| match dormant::npm::receipt(&store, s) {
                    Ok(r) => serde_json::json!({"receipt":r}),
                    Err(e) => serde_json::json!({"status":e.to_string()}),
                });
            emit(
                &serde_json::json!({"schema":1,"inspection":scan::scan(&p),"snapshot":snapshot,"rehearsal":proof}),
            )?;
        }
        Some(Cmd::Sleep { project, dry_run }) => {
            if dry_run {
                if lifecycle::supported() {
                    emit(&lifecycle::review(&store, &project, "sleep")?)?;
                } else {
                    emit(&scan::scan(&store.resolve(&project)?))?;
                }
            } else if interactive(cli.json) {
                let plan = lifecycle::review(&store, &project, "sleep")?;
                emit(&plan)?;
                println!("Space freed now: 0 B. Source, secrets and lockfiles remain protected.");
                if confirm("sleep")? {
                    emit(&lifecycle::execute(&store, &plan)?)?;
                } else {
                    return Ok(130);
                }
            } else {
                return refuse();
            }
        }
        Some(Cmd::Wake { project, dry_run }) => {
            if !dry_run && !interactive(cli.json) {
                return refuse();
            }
            let plan = lifecycle::review(&store, &project, "wake")?;
            emit(&plan)?;
            if !dry_run {
                if confirm("wake")? {
                    emit(&lifecycle::execute(&store, &plan)?)?;
                } else {
                    return Ok(130);
                }
            }
        }
        Some(Cmd::History { project }) => {
            let id = project
                .map(|p| store.resolve(&p).map(|p| p.id))
                .transpose()?;
            emit(&serde_json::json!({"schema":1,"operations":store.history(id.as_deref())?}))?;
        }
        Some(Cmd::Rehearse { project, dry_run }) => {
            if !dry_run && !interactive(cli.json) {
                return refuse();
            }
            let plan = lifecycle::review(&store, &project, "rehearse")?;
            emit(&dormant::npm::requirements(&store, &project)?)?;
            if !dry_run {
                if confirm("rehearse")? {
                    emit(&dormant::npm::rehearse(
                        &store,
                        &project,
                        &plan.snapshot.id,
                    )?)?;
                } else {
                    return Ok(130);
                }
            }
        }
        Some(Cmd::Reclaim { project, dry_run }) => {
            if !dry_run && !interactive(cli.json) {
                return refuse();
            }
            let plan = lifecycle::review(&store, &project, "reclaim")?;
            emit(&dormant::npm::reclaim_review(&store, &project)?)?;
            if !dry_run {
                if confirm(&plan.project.id)? {
                    emit(&dormant::npm::reclaim(&store, &project, &plan.snapshot.id)?)?;
                } else {
                    return Ok(130);
                }
            }
        }
        Some(Cmd::Recover { project: None }) => emit(
            &serde_json::json!({"schema":1,"snapshots":lifecycle::snapshots(&store)?.into_iter().filter(|s|["moving","restoring","reclaiming","needs-recovery"].contains(&s.state.as_str())).collect::<Vec<_>>(),"next":"dormant recover <project>"}),
        )?,
        Some(Cmd::Recover {
            project: Some(project),
        }) => {
            if !interactive(cli.json) {
                return refuse();
            }
            let proposed = lifecycle::recovery(&store, &project, false)?;
            emit(&proposed)?;
            if confirm("recover")? {
                emit(&lifecycle::recovery_exact(
                    &store,
                    &project,
                    &proposed.snapshot,
                )?)?;
            } else {
                return Ok(130);
            }
        }
        Some(Cmd::Theme {
            action: ThemeAction::List,
        }) => emit(
            &serde_json::json!({"schema":1,"themes":dormant::scenes::IDS.iter().zip(dormant::scenes::NAMES).map(|(id,name)|serde_json::json!({"id":id,"name":name})).collect::<Vec<_>>()}),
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
            if cli.json {
                use clap::CommandFactory;
                let command = Cli::command();
                let commands: Vec<_> = command
                    .get_subcommands()
                    .filter(|cmd| cmd.get_name() != "help" && !cmd.is_hide_set())
                    .map(|cmd| cmd.get_name())
                    .collect();
                emit(
                    &serde_json::json!({"schema":1,"commands":commands,"hint":"Run dormant --help"}),
                )?;
                return Ok(0);
            }
            use clap::CommandFactory;
            Cli::command().print_help()?;
            println!();
        }
    }
    Ok(0)
}
