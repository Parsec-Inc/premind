mod app;
mod ui;

use anyhow::Result;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind};
use ratatui::crossterm::execute;

use crate::constants::{BAD, FRAME, IDLE_FRAME};
use crate::update;
use app::App;

/// Abre a interface até o usuário sair; atualizações rodam no terminal normal e reabrem a interface.
pub fn run() -> Result<()> {
    let mut failure = None;
    loop {
        let mut app = App::new();
        if let Some(text) = failure.take() {
            app.say(text, BAD);
        }
        session(&mut app)?;
        let Some(offer) = app.install.take() else { return Ok(()) };
        println!("baixando a {}...", offer.version());
        match update::install(&offer) {
            Ok(()) => update::restart(),
            Err(err) => failure = Some(format!("atualização falhou: {err:#}")),
        }
    }
}

/// Uma abertura da interface, do início ao fim.
fn session(app: &mut App) -> Result<()> {
    let mut terminal = ratatui::init();
    let result = execute!(std::io::stdout(), EnableMouseCapture).map_err(Into::into).and_then(|_| event_loop(&mut terminal, app));
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| ui::draw(frame, app))?;
        if app.quit {
            return Ok(());
        }
        let wait = if app.animating() { FRAME } else { IDLE_FRAME };
        if event::poll(wait)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Mouse(mouse) => app.on_mouse(mouse),
                _ => {}
            }
        }
        app.refresh();
    }
}
