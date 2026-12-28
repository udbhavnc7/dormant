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
    bark: Color,
    accent: Color,
    text: Color,
    muted: Color,
    warning: Color,
}
fn palette(theme: &str, contrast: bool) -> Palette {
    if std::env::var_os("NO_COLOR").is_some() {
        return Palette {
            bg: Color::Reset,
            bark: Color::Reset,
            accent: Color::Reset,
            text: Color::Reset,
            muted: Color::Reset,
            warning: Color::Reset,
        };
    }
    if theme == "yuki" {
        Palette {
            bg: Color::Rgb(12, 20, 32),
            bark: Color::Rgb(128, 157, 178),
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
        Palette {
            bg: Color::Rgb(16, 15, 20),
            bark: Color::Rgb(152, 123, 120),
            accent: Color::Rgb(242, 181, 200),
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
    if area.width < 3 || area.height < 3 {
        return;
    }
    let p = palette(&appearance.theme, appearance.high_contrast);
    let t = if appearance.motion == "full" {
        time
    } else {
        0.0
    };
    let w = area.width.saturating_sub(2) as f64;
    let h = area.height.saturating_sub(2) as f64;
    let ascii = appearance.glyphs == "ascii";
    fn put(buffer: &mut Buffer, area: Rect, x: f64, y: f64, glyph: &str, color: Color) {
        let x = x.round() as i32;
        let y = y.round() as i32;
        if x >= 0 && y >= 0 && x < area.width.saturating_sub(1) as i32 && y < area.height as i32 {
            buffer[(area.x + x as u16, area.y + y as u16)]
                .set_symbol(glyph)
                .set_fg(color);
        }
    }
    struct Branch {
        x: f64,
        y: f64,
        length: f64,
        angle: f64,
        depth: u8,
        seed: u64,
    }
    #[allow(clippy::too_many_arguments)]
    fn branch(
        b: Branch,
        w: f64,
        h: f64,
        t: f64,
        ascii: bool,
        p: Palette,
        area: Rect,
        buffer: &mut Buffer,
        tips: &mut Vec<(f64, f64)>,
    ) {
        let bend = (t * 0.35 + b.seed as f64 * 0.2).sin() * 0.035 * (7 - b.depth) as f64;
        let a = b.angle + bend;
        let end_x = b.x + a.cos() * b.length;
        let end_y = b.y + a.sin() * b.length * 0.53;
        let steps = (b.length * 2.0).ceil() as usize;
        for i in 0..=steps {
            let k = i as f64 / steps.max(1) as f64;
            let x = b.x + (end_x - b.x) * k + (k * std::f64::consts::PI).sin() * 0.4;
            let y = b.y + (end_y - b.y) * k;
            put(
                buffer,
                area,
                x,
                y,
                if ascii {
                    if a.cos().abs() < 0.25 {
                        "|"
                    } else if a.cos() > 0.0 {
                        "/"
                    } else {
                        "\\"
                    }
                } else {
                    "⠒"
                },
                p.bark,
            );
            if b.depth >= 5 {
                put(
                    buffer,
                    area,
                    x + 0.5,
                    y,
                    if ascii { "|" } else { "⢸" },
                    p.bark,
                );
            }
        }
        if b.depth == 0 {
            tips.push((end_x, end_y));
            for i in 0..7 {
                let phase = (b.seed.wrapping_mul(31).wrapping_add(i * 17) % 100) as f64 / 100.0;
                put(
                    buffer,
                    area,
                    end_x + (phase * 19.0).sin() * 2.0,
                    end_y + (phase * 13.0).cos(),
                    if ascii { "*" } else { "⠿" },
                    p.accent,
                );
            }
        } else {
            let ratio = 0.62 + (b.seed % 13) as f64 * 0.01;
            for (i, delta) in [-0.48, 0.43].into_iter().enumerate() {
                branch(
                    Branch {
                        x: end_x,
                        y: end_y,
                        length: b.length * ratio,
                        angle: a + delta,
                        depth: b.depth - 1,
                        seed: b.seed.wrapping_mul(17).wrapping_add(i as u64 + 3),
                    },
                    w,
                    h,
                    t,
                    ascii,
                    p,
                    area,
                    buffer,
                    tips,
                );
            }
        }
        let _ = (w, h);
    }
    let mut tips = Vec::new();
    branch(
        Branch {
            x: w * 0.37,
            y: h * 0.86,
            length: w * 0.27,
            angle: -1.72,
            depth: 6,
            seed: appearance.seed,
        },
        w,
        h,
        t,
        ascii,
        p,
        area,
        buffer,
        &mut tips,
    );
    for i in 0..w as usize {
        let x = i as f64;
        let y = h * 0.9 + (x / w * std::f64::consts::PI * 2.0).sin() * 0.45;
        put(buffer, area, x, y, if ascii { "_" } else { "⠤" }, p.bark);
    }
    if appearance.motion == "full" && !tips.is_empty() {
        for n in 0..22 {
            let start = tips[(n * 7) % tips.len()];
            let age = (t * 0.23 + n as f64 * 0.37) % 1.0;
            let x = start.0 + age * w * 0.16 + (t * 0.7 + n as f64).sin() * age * 2.0;
            let y = start.1 + age * h * 0.6;
            if y < h * 0.91 {
                put(
                    buffer,
                    area,
                    x,
                    y,
                    if ascii {
                        "."
                    } else if appearance.theme == "yuki" {
                        "·"
                    } else {
                        ["⠁", "⠂", "⠄", "⠈"][(t * 2.0 + n as f64) as usize % 4]
                    },
                    p.accent,
                );
            }
        }
    }
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
    }
}
enum WorkerEvent {
    Scanned(Vec<Scan>),
    Reviewed(std::result::Result<crate::lifecycle::Plan, String>),
    Finished(
        std::result::Result<crate::lifecycle::Receipt, String>,
        Vec<Project>,
    ),
}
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
        self.status = format!("Preparing {kind} review; no files will move before confirmation");
        thread::spawn(move || {
            let result = Store::at(home)
                .and_then(|s| crate::lifecycle::review(&s, &id, &kind))
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(WorkerEvent::Reviewed(result));
        });
    }
    fn start_operation(&mut self, store: &Store) {
        let Some(plan) = self.plan.take() else {
            return;
        };
        let home = store.home.clone();
        let cancel = self.cancellation.clone();
        cancel.store(false, std::sync::atomic::Ordering::Relaxed);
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
                match result {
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
                    Ok(r) => format!(
                        "{} · snapshot {} · {} B freed",
                        r.state, r.snapshot, r.freed_bytes
                    ),
                    Err(e) => e,
                };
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
    };
    enable_raw_mode()?;
    let _guard = Guard;
    execute!(io::stdout(), EnterAlternateScreen)?;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
        previous(info);
    }));
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    app.start_scan();
    let start = Instant::now();
    loop {
        app.poll();
        if app.exiting && app.job.is_none() {
            break;
        }
        let time = if app.paused {
            0.0
        } else {
            start.elapsed().as_secs_f64()
        };
        terminal.draw(|frame| draw(frame, &app, &config.appearance, time))?;
        let delay = if config.appearance.motion == "full" && !app.paused {
            Duration::from_millis(42)
        } else {
            Duration::from_millis(150)
        };
        if !event::poll(delay)? {
            continue;
        }
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                if app.job.is_some() {
                    app.exiting = true;
                    app.cancellation
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    app.status = "Finishing safe cleanup before exit…".into();
                    continue;
                } else {
                    break;
                }
            }
            if app.picker {
                match key.code {
                    KeyCode::Esc => {
                        config.appearance = app.prior.clone();
                        app.picker = false;
                    }
                    KeyCode::Enter => {
                        app.picker = false;
                        app.status = match config.save() {
                            Ok(()) => "✓ Saved".into(),
                            Err(e) => format!("Session only · {e}"),
                        };
                    }
                    KeyCode::Up | KeyCode::Down | KeyCode::Char('j' | 'k') => {
                        config.appearance.theme = if config.appearance.theme == "sakura" {
                            "yuki"
                        } else {
                            "sakura"
                        }
                        .into();
                    }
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
                        if app.job.is_none() && app.plan.is_some() {
                            app.start_operation(store);
                        } else if app.review_error.is_some() {
                            app.review = false;
                        }
                    }
                    KeyCode::Char('t') => {
                        app.prior = config.appearance.clone();
                        app.picker = true;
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
                KeyCode::Char('p') => app.paused = !app.paused,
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
                _ => {}
            }
        }
    }
    Ok(())
}

fn draw(frame: &mut ratatui::Frame, app: &App, a: &Appearance, time: f64) {
    let area = frame.area();
    let p = palette(&a.theme, a.high_contrast);
    frame.render_widget(
        Block::default().style(Style::default().bg(p.bg).fg(p.text)),
        area,
    );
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
        draw_scene(art, time, a, frame.buffer_mut());
        let caption = Rect::new(art.x, art.y + art.height.saturating_sub(2), art.width, 2);
        frame.render_widget(
            Paragraph::new(if a.theme == "yuki" {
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
        let modal = center(area, 62, 19);
        frame.render_widget(Clear, modal);
        let saved = &app.prior.theme;
        let lines = vec![
            Line::styled(
                "APPEARANCE",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Line::raw(""),
            Line::raw(format!(
                "{}  Sakura     Cherry dusk {}",
                if a.theme == "sakura" { "›" } else { " " },
                if saved == "sakura" { "· Saved" } else { "" }
            )),
            Line::raw(format!(
                "{}  Yuki       Snow on silver {}",
                if a.theme == "yuki" { "›" } else { " " },
                if saved == "yuki" { "· Saved" } else { "" }
            )),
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
            Line::raw("Your running scan continues behind this picker."),
        ];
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
            Paragraph::new(text).wrap(Wrap { trim: false }).block(
                Block::bordered()
                    .padding(ratatui::widgets::Padding::uniform(1))
                    .style(Style::default().bg(p.bg).fg(p.warning)),
            ),
            modal,
        );
    } else if app.help {
        let modal = center(area, 65, 21);
        frame.render_widget(Clear, modal);
        frame.render_widget(Paragraph::new("KEYS\n\nj / k, ↑ / ↓    choose project\nTab / Shift+Tab  inspect · storage · activity\n/                filter projects\nr                read-only scan\ns / w            open unavailable-action review\nt                preview and save appearance\na                full-screen ambient scene\np                freeze decoration\nEsc              return / clear search\nq / Ctrl+C       exit\n\nAdd projects from the CLI: dormant add <path>\nScans run off the render thread.\nProject content is never modified by this build.").block(Block::bordered().padding(ratatui::widgets::Padding::uniform(1)).style(Style::default().bg(p.bg).fg(p.text))),modal);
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
        frame.render_widget(Paragraph::new("STORAGE\n\nSleep moves generated files to quarantine.\nIt frees zero bytes.\n\nReclaim requires a successful restoration rehearsal.\nReclaim is unavailable in this build.\n\nAllocated size: unknown\nShared caches: excluded\nNo project files have been moved or removed.").wrap(Wrap{trim:false}),chunks[2]);
        return;
    }
    if app.page == 2 {
        frame.render_widget(Paragraph::new(format!("ACTIVITY\n\n{}\n\nNo mutations have been performed.\n\nRead-only scans do not create lifecycle receipts.\nUse dormant history for durable operation records.",app.status)).wrap(Wrap{trim:false}),chunks[2]);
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
            text.push_str("\nPROTECTED\nSource · lockfile · secrets · Git · all other paths\n\ns  review unavailable sleep action");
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
