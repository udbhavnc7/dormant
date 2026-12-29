use crate::{
    Project, Scan, safe_text, scan,
    store::{Appearance, Config, Store},
};
use anyhow::{Result, bail};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Wrap},
};
use std::{
    io::{self, IsTerminal},
    sync::mpsc::{Receiver, TryRecvError, sync_channel},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    accent: Color,
    text: Color,
    muted: Color,
    warning: Color,
}
fn palette(theme: &str, contrast: bool, no_color: bool) -> Palette {
    if no_color {
        return Palette {
            bg: Color::Reset,
            accent: Color::Reset,
            text: Color::Reset,
            muted: Color::Reset,
            warning: Color::Reset,
        };
    }
    if theme == "yuki" {
        Palette {
            bg: Color::Rgb(12, 20, 32),
            accent: Color::Rgb(212, 232, 242),
            text: Color::Rgb(231, 239, 245),
            muted: if contrast {
                Color::White
            } else {
                Color::Rgb(139, 165, 184)
            },
            warning: Color::Rgb(241, 188, 117),
        }
    } else {
        let (bg, accent) = match theme {
            "momiji" => (Color::Rgb(24, 18, 14), Color::Rgb(234, 154, 76)),
            "bamboo" => (Color::Rgb(10, 22, 17), Color::Rgb(166, 205, 150)),
            "moonlight" => (Color::Rgb(14, 14, 24), Color::Rgb(223, 224, 232)),
            "shrine" => (Color::Rgb(23, 15, 17), Color::Rgb(237, 185, 129)),
            "mountains" => (Color::Rgb(12, 16, 34), Color::Rgb(163, 176, 216)),
            "lanterns" => (Color::Rgb(24, 18, 24), Color::Rgb(244, 187, 112)),
            _ => (Color::Rgb(16, 15, 20), Color::Rgb(242, 181, 200)),
        };
        Palette {
            bg,
            accent,
            text: Color::Rgb(237, 228, 231),
            muted: if contrast {
                Color::White
            } else {
                Color::Rgb(180, 158, 173)
            },
            warning: Color::Rgb(241, 188, 117),
        }
    }
}

// Scene is pure: same viewport, seed, timestamp and appearance produce the same cells.
pub fn draw_scene(area: Rect, time: f64, appearance: &Appearance, buffer: &mut Buffer) {
    use crate::scenes::Scene;
    crate::scenes::ThemeScene(appearance).draw(
        area,
        time,
        appearance.seed,
        crate::scenes::Signals::default(),
        buffer,
    );
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            crossterm::cursor::Show,
            event::DisableFocusChange
        );
    }
}
enum WorkerEvent {
    Added(std::result::Result<Project, String>),
    Information(std::result::Result<String, String>),
    Scanned(Vec<Scan>),
    Reviewed(Box<std::result::Result<crate::lifecycle::Plan, String>>),
    Finished(
        std::result::Result<crate::lifecycle::Receipt, String>,
        Vec<Project>,
    ),
}
#[derive(Default)]
struct App {
    command_palette: bool,
    command_query: String,
    command_index: usize,
    adding: bool,
    add_path: String,
    info: Option<String>,
    return_picker: bool,
    mutating: bool,
    cancelled: bool,
    exit_recovery: bool,
    projects: Vec<Project>,
    reports: Vec<Scan>,
    selected: usize,
    page: usize,
    picker: bool,
    prior: Appearance,
    search: String,
    searching: bool,
    review: bool,
    help: bool,
    ambient: bool,
    paused: bool,
    status: String,
    job: Option<Receiver<WorkerEvent>>,
    scan_id: u64,
    plan: Option<crate::lifecycle::Plan>,
    review_error: Option<String>,
    cancellation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    exiting: bool,
    theme_query: String,
    theme_input: bool,
    saved_theme: String,
    splash: Option<Instant>,
    pause_time: f64,
    focused: bool,
    log: Vec<String>,
    celebration: Option<Instant>,
    last_sleep: bool,
    confirmation: String,
    review_scroll: u16,
}
impl App {
    fn start_add(&mut self, store: &Store) {
        if self.job.is_some() {
            self.status = "Wait for the current job before adding a root".into();
            return;
        }
        let home = store.home.clone();
        let path = std::path::PathBuf::from(self.add_path.trim().trim_matches('"'));
        let (tx, rx) = sync_channel(1);
        self.job = Some(rx);
        self.adding = false;
        self.status = "Registering the explicit project root…".into();
        thread::spawn(move || {
            let result = Store::at(home)
                .and_then(|s| s.add(&path))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(WorkerEvent::Added(result));
        });
    }
    fn start_info(&mut self, store: &Store, kind: &str) {
        if self.job.is_some() {
            self.status = "Wait for the current job before opening details".into();
            return;
        }
        let Some(index) = self.focused() else {
            return;
        };
        let root = self.projects[index].root.clone();
        let home = store.home.clone();
        let kind = kind.to_string();
        let (tx, rx) = sync_channel(1);
        self.job = Some(rx);
        self.status = "Loading read-only details…".into();
        thread::spawn(move || {
            let result = (|| -> Result<String> {
                if kind == "git" {
                    Ok(format!(
                        "GIT DETAILS\n{}\n{}",
                        safe_text(&root.display().to_string()),
                        serde_json::to_string_pretty(&crate::git::inspect(&root))?
                    ))
                } else {
                    Ok(serde_json::to_string_pretty(
                        &Store::at(home)?.history(None)?,
                    )?)
                }
            })()
            .map_err(|e| e.to_string());
            let _ = tx.send(WorkerEvent::Information(result));
        });
    }
    fn start_scan(&mut self) {
        if self.job.is_some() {
            return;
        }
        let projects = self.projects.clone();
        crate::npm::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
        self.mutating = false;
        let (tx, rx) = sync_channel(1);
        self.scan_id += 1;
        self.status = format!(
            "Scan {} running · {} registered roots",
            self.scan_id,
            projects.len()
        );
        self.job = Some(rx);
        thread::spawn(move || {
            let reports = projects
                .iter()
                .take_while(|_| !crate::npm::CANCEL.load(std::sync::atomic::Ordering::Relaxed))
                .map(scan::scan)
                .collect();
            let _ = tx.send(WorkerEvent::Scanned(reports));
        });
    }
    fn start_review(&mut self, store: &Store, kind: &str) {
        if self.job.is_some() {
            self.status = "Wait for the current job to finish before reviewing an operation".into();
            return;
        }
        let Some(i) = self.focused() else {
            return;
        };
        let id = self.projects[i].id.clone();
        let home = store.home.clone();
        let kind = kind.to_string();
        let (tx, rx) = sync_channel(1);
        self.job = Some(rx);
        self.review = true;
        self.plan = None;
        self.review_error = None;
        self.confirmation.clear();
        self.review_scroll = 0;
        self.status = format!("Preparing {kind} review; no files will move before confirmation");
        thread::spawn(move || {
            let result = Store::at(home)
                .and_then(|s| crate::lifecycle::review(&s, &id, &kind))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(WorkerEvent::Reviewed(Box::new(result)));
        });
    }
    fn start_operation(&mut self, store: &Store) {
        let Some(plan) = self.plan.take() else {
            return;
        };
        let home = store.home.clone();
        self.mutating = true;
        let cancel = self.cancellation.clone();
        cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        crate::npm::CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = sync_channel(1);
        self.job = Some(rx);
        self.review = false;
        self.status = format!(
            "{} running · {} · source and quarantine identities are pinned",
            plan.kind, plan.snapshot.id
        );
        thread::spawn(move || {
            let opened = Store::at(home);
            let (result, projects) = match opened {
                Ok(s) => {
                    let result = crate::lifecycle::execute_with_checkpoint(&s, &plan, |_| {
                        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                            anyhow::bail!("Cancellation requested at a safe checkpoint");
                        } else {
                            Ok(())
                        }
                    })
                    .map_err(|e| format!("{e:#}"));
                    (result, s.projects().unwrap_or_default())
                }
                Err(e) => (Err(e.to_string()), vec![]),
            };
            let _ = tx.send(WorkerEvent::Finished(result, projects));
        });
    }
    fn poll(&mut self) {
        let result = self.job.as_ref().map(|rx| rx.try_recv());
        match result {
            Some(Ok(WorkerEvent::Added(result))) => {
                self.job = None;
                match result {
                    Ok(p) => {
                        if !self.projects.iter().any(|old| old.id == p.id) {
                            self.projects.push(p);
                        }
                        self.selected = self.projects.len().saturating_sub(1);
                        self.info = Some("PROJECT ADDED\n\nNo project files have moved.\n\n1. Enter closes this message.\n2. Enter again opens actions.\n3. Choose Put dependencies to sleep to put node_modules aside.\n4. Choose Restore dependencies to bring it back.\n\nTo save disk space, first Check reinstall works, then Free disk space. Sleep itself frees 0 B.\n\nPractice project? Its synthetic dependency supports sleep/restore only. Run node index.js in its folder to verify the result.".into());
                        self.start_scan();
                    }
                    Err(e) => {
                        self.info = Some(format!(
                            "COULD NOT ADD PROJECT\n\n{e}\n\nChoose the folder containing package.json and package-lock.json. Only single-package npm projects are supported.\n\nEnter returns; n tries again."
                        ));
                        self.status = "Project was not added; see details".into();
                    }
                }
            }
            Some(Ok(WorkerEvent::Information(result))) => {
                self.job = None;
                self.info = Some(match result {
                    Ok(text) => text,
                    Err(e) => e,
                });
                self.review_scroll = 0;
                self.status = "Read-only details ready".into();
            }
            Some(Ok(WorkerEvent::Scanned(reports))) => {
                self.reports = reports;
                self.job = None;
                self.status = format!("Scan {} complete · no project files changed", self.scan_id);
            }
            Some(Ok(WorkerEvent::Reviewed(result))) => {
                self.job = None;
                match *result {
                    Ok(plan) => {
                        self.plan = Some(plan);
                        self.status = "Review ready · Enter confirms · Esc cancels".into();
                    }
                    Err(e) => {
                        self.review_error = Some(e);
                        self.status = "Safety refusal · no files changed".into();
                    }
                }
            }
            Some(Ok(WorkerEvent::Finished(result, projects))) => {
                self.job = None;
                if !projects.is_empty() {
                    self.projects = projects;
                }
                self.status = match result {
                    Ok(r) => {
                        self.exit_recovery = self.projects.iter().any(|p| {
                            ["needs-recovery", "moving", "restoring", "reclaiming"]
                                .contains(&p.state.as_str())
                        });
                        if ["awake", "sleeping"].contains(&r.state.as_str()) {
                            self.celebration = Some(Instant::now());
                            self.last_sleep = r.state == "sleeping";
                        }
                        self.info = Some(format!(
                            "ACTION COMPLETE: {}\n\n{}\n\nRecorded freed bytes: {}\n\nEnter returns to your projects. Enter again opens actions. See Activity for the recorded outcome.",
                            r.state.to_uppercase(),
                            match r.state.as_str() {
                                "sleeping" =>
                                    "Dependencies are stored privately. Choose Restore dependencies to undo. No space has been freed by sleeping.",
                                "awake" =>
                                    "Dependencies are back. Run your project's normal start command to check it works.",
                                _ =>
                                    "Review the operation history for the resulting snapshot state.",
                            },
                            r.freed_bytes
                        ));
                        format!(
                            "{} · snapshot {} · {} B freed",
                            r.state, r.snapshot, r.freed_bytes
                        )
                    }
                    Err(e) => {
                        if e.contains("Recovery required") {
                            self.exit_recovery = true;
                        }
                        e
                    }
                };
                self.log.push(self.status.clone());
                if self.log.len() > 200 {
                    self.log.remove(0);
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.job = None;
                self.exit_recovery |= self.mutating;
                self.status =
                    "Worker stopped unexpectedly; inspect activity and dormant recover".into();
            }
            _ => {}
        }
    }
    fn visible(&self) -> Vec<usize> {
        self.projects
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.root
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&self.search.to_lowercase())
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn focused(&self) -> Option<usize> {
        self.visible().get(self.selected).copied()
    }
}

pub fn run(
    store: &Store,
    config: &mut Config,
    ambient: bool,
    project: Option<String>,
    review: bool,
) -> Result<()> {
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        bail!("Interactive display needs a terminal; use scan --json");
    }
    let projects = store.projects()?;
    config.appearance.no_color = std::env::var_os("NO_COLOR").is_some();
    let terminal = std::env::var("TERM").unwrap_or_default();
    let color = std::env::var("COLORTERM").unwrap_or_default();
    config.appearance.color_depth = if color.contains("truecolor")
        || color.contains("24bit")
        || std::env::var_os("WT_SESSION").is_some()
    {
        24
    } else if terminal.contains("256color") {
        256
    } else {
        16
    };
    let splash_file = store.home.join("splash-complete");
    let play_splash = !ambient
        && config.appearance.motion == "full"
        && config.appearance.splash != "never"
        && (config.appearance.splash == "always" || !splash_file.exists());
    let selected = project
        .and_then(|s| store.resolve(&s).ok())
        .and_then(|p| projects.iter().position(|x| x.id == p.id))
        .unwrap_or(0);
    let mut app = App {
        projects,
        reports: vec![],
        selected,
        page: 0,
        picker: false,
        prior: config.appearance.clone(),
        search: String::new(),
        searching: false,
        review,
        help: false,
        ambient,
        paused: false,
        status: config.warning.clone().unwrap_or_else(|| "Ready".into()),
        job: None,
        scan_id: 0,
        plan: None,
        review_error: None,
        cancellation: Default::default(),
        exiting: false,
        theme_query: String::new(),
        theme_input: false,
        saved_theme: config.saved_theme(),
        splash: play_splash.then(Instant::now),
        pause_time: 0.0,
        focused: true,
        log: vec![],
        celebration: None,
        last_sleep: false,
        confirmation: String::new(),
        review_scroll: 0,
        command_palette: false,
        command_query: String::new(),
        command_index: 0,
        adding: false,
        add_path: String::new(),
        info: None,
        return_picker: false,
        mutating: false,
        cancelled: false,
        exit_recovery: false,
    };
    enable_raw_mode()?;
    let _guard = Guard;
    execute!(io::stdout(), EnterAlternateScreen, event::EnableFocusChange)?;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            crossterm::cursor::Show,
            event::DisableFocusChange
        );
        previous(info);
    }));
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    if !ambient {
        app.start_scan();
    } else {
        app.status = "Ambient preview · q exit · t themes".into();
    }
    let start = Instant::now();
    loop {
        app.poll();
        if app.splash.is_some_and(|s| s.elapsed().as_secs_f64() >= 2.2) {
            app.splash = None;
            let _ = std::fs::write(&splash_file, b"1");
        }
        if app.exiting && app.job.is_none() {
            break;
        }
        let time = if app.paused || !app.focused {
            app.pause_time
        } else {
            start.elapsed().as_secs_f64()
        };
        terminal.draw(|frame| paint(frame, &app, &config.appearance, time))?;
        let delay = if config.appearance.motion == "full" && !app.paused && app.focused {
            Duration::from_millis(1000 / config.appearance.fps.clamp(1, 24) as u64)
        } else {
            Duration::from_millis(150)
        };
        if !event::poll(delay)? {
            continue;
        }
        let event = event::read()?;
        if matches!(event, Event::FocusLost) {
            app.focused = false;
            app.pause_time = start.elapsed().as_secs_f64();
        }
        if matches!(event, Event::FocusGained) {
            app.focused = true;
        }
        if let Event::Key(key) = event {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if app.splash.take().is_some() {
                let _ = std::fs::write(&splash_file, b"1");
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('p') {
                app.command_palette = true;
                app.command_query.clear();
                app.command_index = 0;
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                if app.job.is_some() {
                    app.cancelled = true;
                    app.exiting = true;
                    app.cancellation
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    crate::npm::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                    app.status = "Finishing safe cleanup before exit…".into();
                    continue;
                } else {
                    break;
                }
            }
            if app.command_palette {
                match key.code {
                    KeyCode::Esc => app.command_palette = false,
                    KeyCode::Backspace => {
                        app.command_query.pop();
                        app.command_index = 0;
                    }
                    KeyCode::Up => app.command_index = app.command_index.saturating_sub(1),
                    KeyCode::Down => {
                        app.command_index = (app.command_index + 1)
                            .min(commands(&app.command_query).len().saturating_sub(1))
                    }
                    KeyCode::Char(c) => {
                        app.command_query.push(c);
                        app.command_index = 0;
                    }
                    KeyCode::Enter => {
                        if let Some(command) = commands(&app.command_query).get(app.command_index) {
                            app.command_palette = false;
                            dispatch(&mut app, store, config, command, time);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if app.return_picker {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('t') => {
                        app.return_picker = false;
                        app.ambient = false;
                        app.picker = true;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        config.appearance.theme =
                            crate::scenes::next(&config.appearance.theme, -1, "")
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        config.appearance.theme =
                            crate::scenes::next(&config.appearance.theme, 1, "")
                    }
                    _ => {}
                }
                continue;
            }
            if app.picker {
                if app.theme_input {
                    match key.code {
                        KeyCode::Esc | KeyCode::Enter => app.theme_input = false,
                        KeyCode::Backspace => {
                            app.theme_query.pop();
                        }
                        KeyCode::Char(c) => app.theme_query.push(c),
                        _ => {}
                    }
                    continue;
                }
                match key.code {
                    KeyCode::Esc => {
                        config.appearance = app.prior.clone();
                        app.picker = false;
                    }
                    KeyCode::Enter => {
                        app.picker = false;
                        app.status = match config.save() {
                            Ok(()) => {
                                app.saved_theme = config.appearance.theme.clone();
                                "✓ Saved".into()
                            }
                            Err(e) => format!("Session only · {e}"),
                        };
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        config.appearance.theme =
                            crate::scenes::next(&config.appearance.theme, -1, &app.theme_query)
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        config.appearance.theme =
                            crate::scenes::next(&config.appearance.theme, 1, &app.theme_query)
                    }
                    KeyCode::Char('/') => app.theme_input = true,
                    KeyCode::Char('b') => {
                        if config.appearance.motion != "off" {
                            app.splash = Some(Instant::now());
                        }
                    }
                    KeyCode::Char('v') => {
                        app.picker = false;
                        app.ambient = true;
                        app.return_picker = true;
                    }
                    KeyCode::Char('o') => config.appearance.motion = "off".into(),
                    KeyCode::Char('r') => {
                        config.appearance.motion = if config.appearance.motion == "full" {
                            "reduced"
                        } else {
                            "full"
                        }
                        .into()
                    }
                    KeyCode::Char('x') => {
                        config.appearance.glyphs = if config.appearance.glyphs == "ascii" {
                            "auto"
                        } else {
                            "ascii"
                        }
                        .into()
                    }
                    KeyCode::Char('h') => {
                        config.appearance.high_contrast = !config.appearance.high_contrast
                    }
                    KeyCode::Char('a') => config.appearance.art = !config.appearance.art,
                    _ => {}
                }
                continue;
            }
            if app.adding {
                match key.code {
                    KeyCode::Esc => app.adding = false,
                    KeyCode::Backspace => {
                        app.add_path.pop();
                    }
                    KeyCode::Enter => app.start_add(store),
                    KeyCode::Char(c) => app.add_path.push(c),
                    _ => {}
                }
                continue;
            }
            if app.info.is_some() {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => app.info = None,
                    KeyCode::Up => app.review_scroll = app.review_scroll.saturating_sub(1),
                    KeyCode::Down => app.review_scroll = app.review_scroll.saturating_add(1),
                    KeyCode::Char('t') => {
                        app.prior = config.appearance.clone();
                        app.picker = true;
                    }
                    _ => {}
                }
                continue;
            }
            if app.searching {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter => app.searching = false,
                    KeyCode::Backspace => {
                        app.search.pop();
                        app.selected = 0;
                    }
                    KeyCode::Char(c) => {
                        app.search.push(c);
                        app.selected = 0;
                    }
                    _ => {}
                }
                continue;
            }
            if app.help {
                app.help = false;
                continue;
            }
            if app.review {
                match key.code {
                    KeyCode::Esc => {
                        app.review = false;
                        app.plan = None;
                    }
                    KeyCode::Enter => {
                        if app.job.is_none()
                            && app.plan.as_ref().is_some_and(|p| {
                                p.kind != "reclaim" || app.confirmation == p.project.id
                            })
                        {
                            app.start_operation(store);
                        } else if app.review_error.is_some() {
                            app.review = false;
                        }
                    }
                    KeyCode::Char('t') => {
                        app.prior = config.appearance.clone();
                        app.picker = true;
                    }
                    KeyCode::Down => app.review_scroll = app.review_scroll.saturating_add(1),
                    KeyCode::Up => app.review_scroll = app.review_scroll.saturating_sub(1),
                    KeyCode::Backspace => {
                        app.confirmation.pop();
                    }
                    KeyCode::Char(c)
                        if app.plan.as_ref().is_some_and(|p| p.kind == "reclaim")
                            && app.confirmation.len() < 64 =>
                    {
                        app.confirmation.push(c);
                    }
                    _ => {}
                }
                continue;
            }
            match key.code {
                KeyCode::Char('q') => {
                    if app.job.is_some() {
                        app.cancelled = true;
                        app.exiting = true;
                        app.cancellation
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        crate::npm::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
                        app.status = "Finishing safe cleanup before exit…".into();
                    } else {
                        break;
                    }
                }
                KeyCode::Esc => {
                    app.ambient = false;
                    app.search.clear();
                    app.selected = 0;
                }
                KeyCode::Char('t') => {
                    app.prior = config.appearance.clone();
                    app.picker = true;
                }
                KeyCode::Char('a') => app.ambient = !app.ambient,
                KeyCode::Char('p') => {
                    if !app.paused {
                        app.pause_time = start.elapsed().as_secs_f64();
                    }
                    app.paused = !app.paused;
                }
                KeyCode::Char('?') => app.help = true,
                KeyCode::Char('/') => app.searching = true,
                KeyCode::Char('r') => app.start_scan(),
                KeyCode::Down | KeyCode::Char('j') => {
                    app.selected = (app.selected + 1).min(app.visible().len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => app.selected = app.selected.saturating_sub(1),
                KeyCode::Tab => app.page = (app.page + 1) % 3,
                KeyCode::BackTab => app.page = (app.page + 2) % 3,
                KeyCode::Enter => {
                    app.command_palette = true;
                    app.command_query.clear();
                    app.command_index = match app.focused().map(|i| app.projects[i].state.as_str())
                    {
                        None => 1,
                        Some("awake") => 2,
                        Some("sleeping") => 3,
                        _ => 6,
                    };
                }
                KeyCode::Char('i') => app.page = 0,
                KeyCode::Char('s') => app.start_review(store, "sleep"),
                KeyCode::Char('w') => app.start_review(store, "wake"),
                KeyCode::Char('e') => app.start_review(store, "rehearse"),
                KeyCode::Char('d') => app.start_review(store, "reclaim"),
                KeyCode::Char('g') => app.start_info(store, "git"),
                KeyCode::Char('n') => {
                    app.adding = true;
                    app.add_path.clear();
                }
                _ => {}
            }
        }
    }
    if app.exit_recovery {
        bail!("Recovery required: run dormant recover before another mutation");
    }
    if app.cancelled {
        bail!("Cancelled cleanly at a safe checkpoint");
    }
    Ok(())
}
const COMMANDS: [&str; 15] = [
    "Projects",
    "Add project",
    "Put dependencies to sleep",
    "Restore dependencies",
    "Check reinstall works",
    "Free disk space (delete snapshot)",
    "Repair interrupted operation",
    "Storage",
    "Activity",
    "Settings / themes",
    "Git details",
    "Ambient",
    "Pause motion",
    "Help",
    "Try a practice project",
];
fn commands(query: &str) -> Vec<&'static str> {
    COMMANDS
        .iter()
        .filter(|c| c.to_lowercase().contains(&query.to_lowercase()))
        .copied()
        .collect()
}
fn dispatch(app: &mut App, store: &Store, config: &mut Config, command: &str, time: f64) {
    if command != "Settings / themes" {
        app.review = false;
        app.info = None;
        app.adding = false;
        if app.picker {
            config.appearance = app.prior.clone();
            app.picker = false;
        }
    }
    match command {
        "Try a practice project" => {
            if app.job.is_some() {
                app.status = "Wait for the current job to finish".into();
            } else {
                match crate::onboarding::practice_root(&store.home) {
                    Ok(path) => {
                        app.add_path = path.display().to_string();
                        app.start_add(store);
                    }
                    Err(e) => app.status = format!("Could not create practice project: {e}"),
                }
            }
        }
        "Projects" => app.page = 0,
        "Add project" => {
            app.adding = true;
            app.add_path.clear();
        }
        "Put dependencies to sleep" => app.start_review(store, "sleep"),
        "Restore dependencies" => app.start_review(store, "wake"),
        "Check reinstall works" => app.start_review(store, "rehearse"),
        "Free disk space (delete snapshot)" => app.start_review(store, "reclaim"),
        "Repair interrupted operation" => app.start_review(store, "recover"),
        "Storage" => app.page = 1,
        "Activity" => {
            app.page = 2;
            app.start_info(store, "history");
        }
        "Settings / themes" => {
            app.prior = config.appearance.clone();
            app.picker = true;
        }
        "Git details" => app.start_info(store, "git"),
        "Ambient" => app.ambient = !app.ambient,
        "Pause motion" => {
            app.pause_time = time;
            app.paused = !app.paused;
        }
        "Help" => app.help = true,
        _ => {}
    }
}

fn draw(frame: &mut ratatui::Frame, app: &App, a: &Appearance, time: f64) {
    let area = frame.area();
    let p = palette(&a.theme, a.high_contrast, a.no_color);
    frame.render_widget(
        Block::default().style(Style::default().bg(p.bg).fg(p.text)),
        area,
    );
    if let Some(started) = app.splash {
        use crate::scenes::Scene;
        let elapsed = started.elapsed().as_secs_f64();
        crate::scenes::ThemeScene(a).draw(
            area,
            elapsed,
            a.seed,
            crate::scenes::Signals {
                growth: (elapsed / 1.7).clamp(0.0, 1.0),
                ..Default::default()
            },
            frame.buffer_mut(),
        );
        if elapsed > 1.5 {
            let name = Rect::new(area.x, area.y + area.height / 2, area.width, 3);
            frame.render_widget(
                Paragraph::new("D O R M A N T\nLet a project rest.")
                    .centered()
                    .style(Style::default().fg(p.text)),
                name,
            );
        }
        return;
    }
    if area.width < 40 || area.height < 12 {
        frame.render_widget(
            Paragraph::new("DORMANT\nEnlarge terminal to 56 × 20.\nq quit · t themes"),
            area,
        );
        return;
    }
    let layout = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(3),
    ])
    .margin(1)
    .split(area);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " ⠿ D O R M A N T",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "    /    {}    ·    v{}",
                    a.theme,
                    env!("CARGO_PKG_VERSION")
                ),
                Style::default().fg(p.muted),
            ),
        ])),
        layout[0],
    );
    let wide = area.width >= 110 && area.height >= 36;
    let show_art = a.art && ((area.width >= 78 && area.height >= 24) || app.ambient);
    let art_share = if wide { 46 } else { 32 };
    let body = if app.ambient {
        layout[1]
    } else if show_art {
        Layout::horizontal([
            Constraint::Percentage(art_share),
            Constraint::Percentage(100 - art_share),
        ])
        .split(layout[1])[1]
    } else {
        layout[1]
    };
    if show_art {
        let art = if app.ambient {
            layout[1]
        } else {
            Layout::horizontal([
                Constraint::Percentage(art_share),
                Constraint::Percentage(100 - art_share),
            ])
            .split(layout[1])[0]
        };
        use crate::scenes::Scene;
        let sleeping = !app.projects.is_empty()
            && app
                .projects
                .iter()
                .all(|p| ["sleeping", "rehearsed", "regenerable"].contains(&p.state.as_str()));
        let celebration = if a.motion == "full" {
            app.celebration
                .map(|at| at.elapsed().as_secs_f64())
                .filter(|age| *age < 2.0)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        crate::scenes::ThemeScene(a).draw(
            art,
            time,
            a.seed,
            crate::scenes::Signals {
                sleep_response: app.last_sleep,
                all_sleeping: sleeping,
                celebration,
                ..Default::default()
            },
            frame.buffer_mut(),
        );
        let caption = Rect::new(art.x, art.y + art.height.saturating_sub(2), art.width, 2);
        frame.render_widget(
            Paragraph::new(if sleeping {
                "Everything rests."
            } else if app.projects.is_empty() {
                "Add a project"
            } else if a.theme == "yuki" {
                "Snow on silver. Quiet, by design."
            } else {
                "Let a project rest."
            })
            .style(Style::default().fg(p.muted))
            .centered(),
            caption,
        );
    }
    if !app.ambient {
        draw_content(frame, app, body, p);
    }
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(safe_text(&app.status), Style::default().fg(p.muted)),
            Line::from(vec![
                Span::styled(" t ", Style::default().fg(p.accent)),
                Span::raw("themes   Enter actions   n add   / search   ? help   q quit"),
            ]),
        ]),
        layout[2],
    );
    if app.command_palette {
        let modal = center(area, 64, 21);
        frame.render_widget(Clear, modal);
        let mut lines = vec![
            Line::styled("COMMANDS", Style::default().fg(p.accent)),
            Line::raw(format!("Search: {}_", safe_text(&app.command_query))),
            Line::raw(""),
        ];
        let visible = modal.height.saturating_sub(7) as usize;
        let first = app.command_index.saturating_sub(visible.saturating_sub(1));
        for (i, command) in commands(&app.command_query)
            .iter()
            .enumerate()
            .skip(first)
            .take(visible)
        {
            lines.push(Line::styled(
                format!(
                    "{} {command}",
                    if i == app.command_index { "›" } else { " " }
                ),
                Style::default().fg(if i == app.command_index {
                    p.accent
                } else {
                    p.text
                }),
            ));
        }
        frame.render_widget(
            Paragraph::new(lines).block(
                Block::bordered()
                    .padding(ratatui::widgets::Padding::uniform(1))
                    .style(Style::default().bg(p.bg)),
            ),
            modal,
        );
        frame.render_widget(
            Paragraph::new(safe_text(&app.status)).style(Style::default().bg(p.bg).fg(p.muted)),
            Rect::new(
                modal.x + 1,
                modal.y + modal.height.saturating_sub(2),
                modal.width.saturating_sub(2),
                1,
            ),
        );
    } else if app.picker {
        let modal = center(area, 65, 25);
        frame.render_widget(Clear, modal);
        let mut lines = vec![
            Line::styled(
                "APPEARANCE",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Line::raw(""),
            Line::raw(format!(
                "/ Search: {}{}",
                safe_text(&app.theme_query),
                if app.theme_input { "_" } else { "" }
            )),
        ];
        for (i, id) in crate::scenes::IDS.iter().enumerate() {
            if modal.height < 23 && *id != a.theme {
                continue;
            }
            if format!("{} {}", id, crate::scenes::NAMES[i])
                .to_lowercase()
                .contains(&app.theme_query.to_lowercase())
            {
                lines.push(Line::raw(format!(
                    "{} {:10}  {}  {}",
                    if *id == a.theme { "›" } else { " " },
                    id,
                    crate::scenes::NAMES[i],
                    if *id == app.saved_theme {
                        "✓ Saved"
                    } else {
                        ""
                    }
                )));
            }
        }
        lines.extend(vec![
            Line::raw(""),
            Line::raw(format!("r  Motion          {}", a.motion)),
            Line::raw(format!("x  Glyphs          {}", a.glyphs)),
            Line::raw(format!("h  High contrast   {}", a.high_contrast)),
            Line::raw(format!("a  Artwork         {}", a.art)),
            Line::raw(""),
            Line::styled(
                "↑ ↓ preview · Enter save · Esc cancel",
                Style::default().fg(p.accent),
            ),
            Line::raw("b splash · o motion off · / search · v full preview"),
            Line::raw(safe_text(&app.status)),
        ]);
        frame.render_widget(
            Paragraph::new(lines).block(
                Block::bordered()
                    .padding(ratatui::widgets::Padding::uniform(1))
                    .style(Style::default().bg(p.bg).fg(p.text)),
            ),
            modal,
        );
        frame.render_widget(
            Paragraph::new(safe_text(&app.status)).style(Style::default().bg(p.bg).fg(p.muted)),
            Rect::new(
                modal.x + 1,
                modal.y + modal.height.saturating_sub(2),
                modal.width.saturating_sub(2),
                1,
            ),
        );
    } else if app.adding {
        let modal = center(area, 78, 12);
        frame.render_widget(Clear, modal);
        frame.render_widget(Paragraph::new(format!("ADD A PROJECT\n\nPaste your npm project folder (with package.json). Quotes are OK. No files move when you add it.\n\n{}_\n\nEnter register · Esc cancel · Ctrl+P commands",safe_text(&app.add_path))).wrap(Wrap{trim:false}).block(Block::bordered().padding(ratatui::widgets::Padding::uniform(1)).style(Style::default().bg(p.bg).fg(p.text))),modal);
    } else if let Some(info) = &app.info {
        let modal = center(area, 90, 30);
        frame.render_widget(Clear, modal);
        let lines: Vec<Line> = info.lines().map(|s| Line::raw(safe_text(s))).collect();
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .scroll((app.review_scroll, 0))
                .block(
                    Block::bordered()
                        .padding(ratatui::widgets::Padding::uniform(1))
                        .style(Style::default().bg(p.bg).fg(p.text)),
                ),
            modal,
        );
    } else if app.review {
        let modal = center(area, 76, 22);
        frame.render_widget(Clear, modal);
        let name = app
            .focused()
            .map(|i| safe_text(&app.projects[i].root.display().to_string()))
            .unwrap_or_else(|| "No project selected".into());
        let text = if let Some(plan) = &app.plan {
            format!(
                "{} REVIEW\n\n{}\n\nSource: {}\nQuarantine: {}\n\nSelected: {}\n{}\nProtected: source · Git · lockfiles · secrets · other directories\n\n{}\n\nEnter continues with this reviewed action · Esc cancels · t themes",
                crate::onboarding::action_title(&plan.kind),
                name,
                safe_text(&plan.source.display().to_string()),
                safe_text(&plan.quarantine.display().to_string()),
                human(plan.snapshot.bytes),
                crate::onboarding::action_explanation(&plan.kind),
                plan.warnings.join("\n")
            )
        } else if let Some(error) = &app.review_error {
            format!(
                "SAFETY REFUSAL\n\n{name}\n\n{}\n\nNo project files moved.\nEsc / Enter return · t themes",
                safe_text(error)
            )
        } else {
            format!(
                "PREPARING REVIEW\n\n{name}\n\nNo files will move until the reviewed plan is ready and you confirm with Enter.\n\nEsc cancels the dialog · t themes"
            )
        };
        frame.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: false })
                .scroll((app.review_scroll, 0))
                .block(
                    Block::bordered()
                        .padding(ratatui::widgets::Padding::uniform(1))
                        .style(Style::default().bg(p.bg).fg(p.warning)),
                ),
            modal,
        );
        let footer = Rect::new(
            modal.x + 1,
            modal.y + modal.height.saturating_sub(3),
            modal.width.saturating_sub(2),
            2,
        );
        let keys = if app.plan.as_ref().is_some_and(|p| p.kind == "reclaim") {
            format!(
                "Type {}\n{}  Enter / Esc",
                app.plan.as_ref().unwrap().project.id,
                safe_text(&app.confirmation)
            )
        } else {
            "Enter confirm / return · Up/Down scroll\nEsc cancel · t themes".into()
        };
        frame.render_widget(
            Paragraph::new(keys).style(Style::default().bg(p.bg).fg(p.warning)),
            footer,
        );
    } else if app.help {
        let modal = center(area, 80, 30);
        frame.render_widget(Clear, modal);
        frame.render_widget(Paragraph::new("GET STARTED\n\nEnter opens actions; arrows choose; Enter selects.\n\n1. Press n and paste your npm project folder.\n2. Sleep puts dependencies aside (0 B freed).\n3. Restore puts them back. Run your app to check.\n4. To free space: check reinstall, then delete snapshot.\n\nKEYS\nj / k, ↑ / ↓    choose project\nTab / Shift+Tab  inspect · storage · activity\n/                filter projects\nr                read-only scan\ns / w            review sleep / wake\nt                preview and save appearance\na                full-screen ambient scene\np                freeze decoration\nEsc              return / clear search\nq / Ctrl+C       safe exit / cancel job\n\nAdd projects: dormant add <path>\nRecovery: dormant recover\nMutations require review and platform support.").block(Block::bordered().padding(ratatui::widgets::Padding::uniform(1)).style(Style::default().bg(p.bg).fg(p.text))),modal);
    }
}
fn paint(frame: &mut ratatui::Frame, app: &App, a: &Appearance, time: f64) {
    draw(frame, app, a, time);
    if a.color_depth != 24 || a.no_color {
        for cell in &mut frame.buffer_mut().content {
            let fg = adapt_color(cell.fg, a.color_depth, a.no_color);
            let bg = adapt_color(cell.bg, a.color_depth, a.no_color);
            cell.set_fg(fg).set_bg(bg);
        }
    }
}
fn adapt_color(color: Color, depth: u16, no_color: bool) -> Color {
    if no_color {
        return Color::Reset;
    }
    let Color::Rgb(r, g, b) = color else {
        return color;
    };
    if depth == 256 {
        let cube = |v: u8| ((v as u16 + 25) / 51).min(5) as u8;
        return Color::Indexed(16 + 36 * cube(r) + 6 * cube(g) + cube(b));
    }
    let colors = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    let index = colors
        .iter()
        .enumerate()
        .min_by_key(|(_, (rr, gg, bb))| {
            (r as i32 - rr).pow(2) + (g as i32 - gg).pow(2) + (b as i32 - bb).pow(2)
        })
        .map(|(i, _)| i as u8)
        .unwrap_or(7);
    Color::Indexed(index)
}
/// Exact terminal-cell rendering of a real, read-only fixture review for documentation.
pub fn export_review_svg(plan: &crate::lifecycle::Plan, a: &Appearance) -> Result<String> {
    let app = App {
        projects: vec![plan.project.clone()],
        review: true,
        plan: Some(plan.clone()),
        status: "Disposable fixture review · no operation committed".into(),
        ..Default::default()
    };
    let backend = ratatui::backend::TestBackend::new(136, 42);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|f| paint(f, &app, a, 0.0))?;
    let buffer = terminal.backend().buffer();
    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1240\" height=\"700\" viewBox=\"0 0 1240 700\"><rect width=\"1240\" height=\"700\" fill=\"#100f14\"/><g font-family=\"DejaVu Sans Mono,monospace\" font-size=\"14\">",
    );
    for y in 0..42 {
        for x in 0..136 {
            let cell = &buffer[(x, y)];
            if cell.symbol().trim().is_empty() {
                continue;
            }
            let color = match cell.fg {
                Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
                _ => "#ede4e7".into(),
            };
            svg.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>",
                8 + x as usize * 9,
                20 + y as usize * 16,
                color,
                escape(cell.symbol())
            ));
        }
    }
    svg.push_str("</g></svg>");
    Ok(svg)
}
fn draw_content(frame: &mut ratatui::Frame, app: &App, area: Rect, p: Palette) {
    let chunks = Layout::vertical([
        Constraint::Length(4),
        Constraint::Length(2),
        Constraint::Min(1),
    ])
    .split(area);
    let bytes: u64 = app.reports.iter().filter_map(|s| s.logical_bytes).sum();
    let summary = if app.job.is_some() {
        format!(
            "{} registered    /    scanning…\nNo reviewable total until inspection completes.",
            app.projects.len()
        )
    } else {
        format!(
            "{} registered    /    {} inspected\n{} logical candidate bytes · 0 B reclaimable now",
            app.projects.len(),
            app.reports.len(),
            human(bytes)
        )
    };
    frame.render_widget(
        Paragraph::new(summary).style(Style::default().fg(p.accent)),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(format!(
            "{}   {}   {}",
            if app.page == 0 {
                "[ Projects ]"
            } else {
                "Projects"
            },
            if app.page == 1 {
                "[ Storage ]"
            } else {
                "Storage"
            },
            if app.page == 2 {
                "[ Activity ]"
            } else {
                "Activity"
            }
        ))
        .style(Style::default().fg(p.muted)),
        chunks[1],
    );
    if app.page == 1 {
        frame.render_widget(Paragraph::new("STORAGE\n\nSleep moves generated files to quarantine.\nIt frees zero bytes.\n\nReclaim requires a successful restoration rehearsal and a separate irreversible confirmation.\n\nAllocated size: unknown\nShared caches: excluded\n\nUse dormant inspect <project> for snapshot evidence.").wrap(Wrap{trim:false}),chunks[2]);
        return;
    }
    if app.page == 2 {
        frame.render_widget(
            Paragraph::new(format!(
                "ACTIVITY\n\n{}\n\n{}\n\nUse dormant history for durable operation records.",
                app.status,
                app.log
                    .iter()
                    .rev()
                    .take(12)
                    .map(|s| safe_text(s))
                    .collect::<Vec<_>>()
                    .join("\n")
            ))
            .wrap(Wrap { trim: false }),
            chunks[2],
        );
        return;
    }
    if app.projects.is_empty() {
        frame.render_widget(Paragraph::new("WELCOME TO DORMANT\n\nKeep your code. Manage bulky npm dependencies.\n\nPress Enter to choose an action.\nPress n to paste a project folder path.\nNew here? Choose Try a practice project.\n\nSleep = put node_modules aside (0 B freed).\nRestore = put it back, ready to work.\nFree space = check reinstall, then delete snapshot.").wrap(Wrap{trim:false}),chunks[2]);
        return;
    }
    let rows = Layout::vertical([Constraint::Length(6), Constraint::Min(1)]).split(chunks[2]);
    let indices = app.visible();
    let start = app.selected.saturating_sub(3);
    let mut list = vec![Line::styled(
        format!(
            "{}{}",
            if app.searching {
                "Search › "
            } else {
                "Filter: "
            },
            safe_text(&app.search)
        ),
        Style::default().fg(p.muted),
    )];
    for (position, index) in indices.iter().enumerate().skip(start).take(4) {
        let project = &app.projects[*index];
        let name = project
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        list.push(Line::styled(
            format!(
                "{} {}  ·  {}",
                if position == app.selected { "›" } else { " " },
                safe_text(&name),
                project.state
            ),
            Style::default().fg(if position == app.selected {
                p.accent
            } else {
                p.muted
            }),
        ));
    }
    frame.render_widget(Paragraph::new(list), rows[0]);
    if let Some(index) = app.focused() {
        let project = &app.projects[index];
        let mut text = format!(
            "{}\n{}\n\n",
            safe_text(&project.root.display().to_string()),
            project.id
        );
        if let Some(report) = app.reports.iter().find(|r| r.project.id == project.id) {
            text.push_str(&format!(
                "CANDIDATE  node_modules\nLogical size: {}\nAllocated size: unknown\n\n",
                report
                    .logical_bytes
                    .map(human)
                    .unwrap_or_else(|| "unknown".into())
            ));
            text.push_str(if report.blockers.is_empty() {
                "CHECK PASSED: no scan blockers. Enter opens actions.\n"
            } else {
                "NEEDS ATTENTION: fix these before sleeping.\n"
            });
            for b in &report.blockers {
                text.push_str(&format!("• {}\n", safe_text(b)));
            }
            text.push_str("\nWARNINGS\n");
            for w in &report.warnings {
                text.push_str(&format!("• {}\n", safe_text(w)));
            }
            text.push_str("\nPROTECTED\nSource · lockfile · secrets · Git · all other paths\n\nEnter actions | n add project | ? step-by-step help");
        } else {
            text.push_str("Awaiting read-only inspection…");
        }
        frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), rows[1]);
    }
}
fn center(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}
fn human(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.1} GiB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_run_explains_actions_and_menu_survives_small_terminal() {
        for (w, h) in [(100, 36), (80, 24), (56, 20)] {
            let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            let app = App {
                command_palette: true,
                command_query: "practice".into(),
                ..Default::default()
            };
            terminal
                .draw(|f| paint(f, &app, &Appearance::default(), 0.0))
                .unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(text.contains("Try a practice project"));
        }
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|f| paint(f, &App::default(), &Appearance::default(), 0.0))
            .unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("WELCOME TO DORMANT"));
        assert!(text.contains("Press Enter"));
    }
    #[test]
    fn scenes_are_deterministic_and_clipped() {
        for (w, h) in [(136, 42), (80, 24), (56, 20)] {
            for theme in crate::scenes::IDS {
                let a = Appearance {
                    theme: theme.into(),
                    ..Default::default()
                };
                let rect = Rect::new(0, 0, w, h);
                let mut first = Buffer::empty(rect);
                let mut second = Buffer::empty(rect);
                draw_scene(rect, 3.2, &a, &mut first);
                draw_scene(rect, 3.2, &a, &mut second);
                assert_eq!(first, second);
                for y in 0..h {
                    assert_eq!(first[(w - 1, y)].symbol(), " ");
                }
            }
        }
    }
    #[test]
    fn reduced_motion_is_still() {
        let a = Appearance {
            motion: "reduced".into(),
            ..Default::default()
        };
        let rect = Rect::new(0, 0, 80, 24);
        let mut x = Buffer::empty(rect);
        let mut y = x.clone();
        draw_scene(rect, 0.0, &a, &mut x);
        draw_scene(rect, 400.0, &a, &mut y);
        assert_eq!(x, y);
    }
    #[test]
    fn picker_does_not_replace_running_job_or_focus() {
        let (tx, rx) = sync_channel(1);
        let mut app = App {
            picker: true,
            selected: 3,
            scan_id: 42,
            job: Some(rx),
            ..Default::default()
        };
        tx.send(WorkerEvent::Scanned(vec![])).unwrap();
        app.poll();
        assert!(app.picker);
        assert_eq!(app.selected, 3);
        assert_eq!(app.scan_id, 42);
        assert!(app.status.contains("complete"));
    }
    #[test]
    fn modals_survive_resize_and_stay_above_art() {
        let app = App {
            picker: true,
            review: true,
            status: "Background job completed".into(),
            ..Default::default()
        };
        for (w, h) in [(136, 42), (80, 24), (56, 20)] {
            let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            terminal
                .draw(|f| paint(f, &app, &Appearance::default(), 0.0))
                .unwrap();
            let text = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(text.contains("APPEARANCE"));
            assert!(text.contains("Background job completed"));
        }
        assert!(app.picker && app.review);
    }
    #[test]
    fn no_color_and_ascii_are_respected() {
        let app = App::default();
        let a = Appearance {
            no_color: true,
            glyphs: "ascii".into(),
            ..Default::default()
        };
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| paint(f, &app, &a, 0.0)).unwrap();
        assert!(
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .all(|c| c.fg == Color::Reset && c.bg == Color::Reset)
        );
    }
}
