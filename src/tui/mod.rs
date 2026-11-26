pub mod app;
pub mod events;
pub mod modals;
pub mod palette;
pub mod theme;
pub mod ui;
pub mod worker;

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::api::MerakiClient;
use crate::cli::output::open_in_editor;
use crate::config::AppConfig;
use crate::error::Result;
use crate::tui::app::{ActiveModal, PendingEditorTarget, TuiApp};
use crate::tui::events::handle_event;
use crate::tui::ui::render;
use crate::tui::worker::{spawn_worker, WorkerCmd};

struct TerminalGuard {
    mouse: bool,
}

impl TerminalGuard {
    fn enter(mouse: bool) -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        if mouse {
            execute!(stdout, EnableMouseCapture)?;
        }
        Ok(Self { mouse })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        if self.mouse {
            let _ = execute!(stdout, DisableMouseCapture);
        }
        let _ = execute!(stdout, LeaveAlternateScreen);
    }
}

fn suspend_for_editor(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    mouse: bool,
    initial: &str,
) -> Result<String> {
    let _ = disable_raw_mode();
    if mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    let _ = execute!(io::stdout(), LeaveAlternateScreen);

    let res = open_in_editor(initial);

    let _ = enable_raw_mode();
    let _ = execute!(io::stdout(), EnterAlternateScreen);
    if mouse {
        let _ = execute!(io::stdout(), EnableMouseCapture);
    }
    let _ = terminal.clear();
    res
}

pub async fn run_tui(
    client: MerakiClient,
    config: AppConfig,
    config_path: PathBuf,
) -> Result<()> {
    let mouse = config.ui.mouse;
    let orig_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
        orig_hook(info);
    }));

    let _guard = TerminalGuard::enter(mouse)?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let logged_in = client.is_logged_in();
    let backend_name = client.store().backend_name().to_string();
    let mut app = TuiApp::new(config.clone(), config_path.clone(), backend_name, logged_in);

    let (cmd_tx, mut ev_rx) = spawn_worker(client, config, config_path);
    if logged_in {
        let _ = cmd_tx.send(WorkerCmd::LoadSnapshot);
        let _ = cmd_tx.send(WorkerCmd::RefreshAll);
    }

    while !app.should_quit {
        while let Ok(ev) = ev_rx.try_recv() {
            app.handle_worker_event(ev);
        }

        if let Some(target) = app.pending_editor.take() {
            let initial = match (&app.modal, target) {
                (Some(ActiveModal::TurnIn { body, .. }), PendingEditorTarget::TurnInBody) => {
                    body.clone()
                }
                (Some(ActiveModal::Compose { body, .. }), PendingEditorTarget::ComposeBody) => {
                    body.clone()
                }
                _ => String::new(),
            };
            match suspend_for_editor(&mut terminal, mouse, &initial) {
                Ok(updated) => match (&mut app.modal, target) {
                    (Some(ActiveModal::TurnIn { body, .. }), PendingEditorTarget::TurnInBody) => {
                        *body = updated;
                    }
                    (Some(ActiveModal::Compose { body, .. }), PendingEditorTarget::ComposeBody) => {
                        *body = updated;
                    }
                    _ => {}
                },
                Err(e) => app.set_toast(format!("Editor error: {e}"), true),
            }
        }

        terminal.draw(|f| render(f, &mut app))?;

        if event::poll(Duration::from_millis(33))? {
            let ev = event::read()?;
            handle_event(&mut app, ev, &cmd_tx);
        }
        app.tick();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::types::{Assignment, ClassInfo, FullDataset};
    use crate::tui::app::Tab;
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    use ratatui::backend::TestBackend;

    #[test]
    fn tui_renders_and_handles_mouse_and_palette() {
        let mut app = TuiApp::new(
            AppConfig::default(),
            PathBuf::from("config.toml"),
            "keyring".into(),
            true,
        );
        app.dataset = Some(FullDataset {
            own_user_id: "u-1".into(),
            own_student_name: "Joshua W.".into(),
            classes: vec![ClassInfo {
                id: "c-1".into(),
                name: "AP Calculus BC".into(),
                teacher_name: Some("Harry Y.".into()),
                ..Default::default()
            }],
            assignments: vec![Assignment {
                id: "a-1".into(),
                title: "Problem Set 4".into(),
                class_id: "c-1".into(),
                due_date: Some("2099-10-02".into()),
                submission_mode: Some("online".into()),
                ..Default::default()
            }],
            ..Default::default()
        });

        let backend = TestBackend::new(120, 34);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| render(f, &mut app)).unwrap();

        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();

        // Click "Assignments" tab in sidebar via recorded rect
        let assign_rect = app.rects.tab_rects[2].1;
        handle_event(
            &mut app,
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: assign_rect.x + 1,
                row: assign_rect.y,
                modifiers: KeyModifiers::NONE,
            }),
            &tx,
        );
        assert_eq!(app.tab, Tab::Assignments);
        terminal.draw(|f| render(f, &mut app)).unwrap();

        // Open Command Palette via Ctrl+P and render
        handle_event(
            &mut app,
            Event::Key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL)),
            &tx,
        );
        assert!(matches!(app.modal, Some(ActiveModal::Palette { .. })));
        terminal.draw(|f| render(f, &mut app)).unwrap();
    }
}
