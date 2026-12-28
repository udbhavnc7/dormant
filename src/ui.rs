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
    Scanned(Vec<Scan>),
    Reviewed(Box<std::result::Result<crate::lifecycle::Plan, String>>),
    Finished(
        std::result::Result<crate::lifecycle::Receipt, String>,
        Vec<Project>,
    ),
}
#[derive(Default)]
struct App {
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
    confirmation: String,
    review_scroll: u16,
}
impl App {
    fn start_scan(&mut self) {
        if self.job.is_some() {
            return;
        }
        let projects = self.projects.clone();
        let (tx, rx) = sync_channel(1);
        self.scan_id += 1;
        self.status = format!(
            "Scan {} running · {} registered roots",
            self.scan_id,
            projects.len()
        );
        self.job = Some(rx);
        thread::spawn(move || {
            let reports = projects.iter().map(scan::scan).collect();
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
                        self.celebration = Some(Instant::now());
                        format!(
                            "{} · snapshot {} · {} B freed",
                            r.state, r.snapshot, r.freed_bytes
                        )
                    }
                    Err(e) => e,
                };
                self.log.push(self.status.clone());
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.job = None;
                self.status = "Scan worker stopped; no project changes were made".into();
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
        confirmation: String::new(),
        review_scroll: 0,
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
    app.start_scan();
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
        terminal.draw(|frame| draw(frame, &app, &config.appearance, time))?;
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
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                if app.job.is_some() {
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
                        app.splash = Some(Instant::now());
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
                    KeyCode::Char(c) => {
                        if app.plan.as_ref().is_some_and(|p| p.kind == "reclaim")
                            && app.confirmation.len() < 64
                        {
                            app.confirmation.push(c);
                        }
                    }
                    _ => {}
                }
                continue;
            }
            match key.code {
                KeyCode::Char('q') => {
                    if app.job.is_some() {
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
                KeyCode::Enter | KeyCode::Char('i') => app.page = 0,
                KeyCode::Char('s') => app.start_review(store, "sleep"),
                KeyCode::Char('w') => app.start_review(store, "wake"),
                KeyCode::Char('e') => app.start_review(store, "rehearse"),
                KeyCode::Char('d') => app.start_review(store, "reclaim"),
                _ => {}
            }
        }
    }
    Ok(())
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
                format!("    /    {}    ·    DEVELOPMENT", a.theme),
                Style::default().fg(p.muted),
            ),
        ])),
        layout[0],
    );
    let wide = area.width >= 110 && area.height >= 36;
    let show_art = a.art && (wide || app.ambient);
    let body = if app.ambient {
        layout[1]
    } else if show_art {
        Layout::horizontal([Constraint::Percentage(46), Constraint::Percentage(54)])
            .split(layout[1])[1]
    } else {
        layout[1]
    };
    if show_art {
        let art = if app.ambient {
            layout[1]
        } else {
            Layout::horizontal([Constraint::Percentage(46), Constraint::Percentage(54)])
                .split(layout[1])[0]
        };
        use crate::scenes::Scene;
        let sleeping = !app.projects.is_empty()
            && app
                .projects
                .iter()
                .all(|p| ["sleeping", "rehearsed", "regenerable"].contains(&p.state.as_str()));
        let celebration = app
            .celebration
            .map(|at| at.elapsed().as_secs_f64())
            .filter(|age| *age < 2.0)
            .unwrap_or(0.0);
        crate::scenes::ThemeScene(a).draw(
            art,
            time,
            a.seed,
            crate::scenes::Signals {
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
                Span::raw(
                    "themes   / search   r scan   s review   a ambient   p pause   ? help   q quit",
                ),
            ]),
        ]),
        layout[2],
    );
    if app.picker {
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
            Line::raw("b replay splash · o motion off · / search"),
            Line::raw("Running jobs continue behind this picker."),
        ]);
        frame.render_widget(
            Paragraph::new(lines).block(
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
                "{} REVIEW\n\n{}\n\nSource: {}\nQuarantine: {}\n\nSelected: {}\nSpace freed now: 0 B\nProtected: source · Git · lockfiles · secrets · other directories\n\n{}\n\nEnter confirms this reviewed rename · Esc cancels · t themes",
                plan.kind.to_uppercase(),
                name,
                safe_text(&plan.source.display().to_string()),
                safe_text(&plan.quarantine.display().to_string()),
                human(plan.snapshot.bytes),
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
        let modal = center(area, 65, 21);
        frame.render_widget(Clear, modal);
        frame.render_widget(Paragraph::new("KEYS\n\nj / k, ↑ / ↓    choose project\nTab / Shift+Tab  inspect · storage · activity\n/                filter projects\nr                read-only scan\ns / w            review sleep / wake\nt                preview and save appearance\na                full-screen ambient scene\np                freeze decoration\nEsc              return / clear search\nq / Ctrl+C       safe exit / cancel job\n\nAdd projects: dormant add <path>\nRecovery: dormant recover\nMutations require review and platform support.").block(Block::bordered().padding(ratatui::widgets::Padding::uniform(1)).style(Style::default().bg(p.bg).fg(p.text))),modal);
    }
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
        frame.render_widget(Paragraph::new("A quiet place for finished projects.\n\nAdd a project to begin:\n\n  dormant add ./travel-demo\n\nOnly the root you choose is registered.\nNo automatic discovery. No background cleanup.").wrap(Wrap{trim:false}),chunks[2]);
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
            text.push_str("BLOCKED\n");
            for b in &report.blockers {
                text.push_str(&format!("• {}\n", safe_text(b)));
            }
            text.push_str("\nWARNINGS\n");
            for w in &report.warnings {
                text.push_str(&format!("• {}\n", safe_text(w)));
            }
            text.push_str("\nPROTECTED\nSource · lockfile · secrets · Git · all other paths\n\ns sleep · w wake · e rehearse · d reclaim review");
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
    fn scenes_are_deterministic_and_clipped() {
        for (w, h) in [(136, 42), (80, 24), (56, 20)] {
            for theme in ["sakura", "yuki"] {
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
}
