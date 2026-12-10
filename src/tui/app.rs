use std::sync::mpsc::Receiver;
use std::time::Instant;

use jiff::{Timestamp, Zoned};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use ratatui::widgets::TableState;

use crate::constants::{BAD, DEFAULT_NAG, OK, REFRESH_EVERY, STATUS_FOR};
use crate::daemon;
use crate::store::{self, Reminder};
use crate::update::{self, Offer};
use crate::utils::in_background;
use crate::when;

/// Rótulos dos campos do modal de adicionar.
pub const ADD_FIELDS: [&str; 3] = ["texto", "quando", "reavisar a cada"];

pub struct Status {
    pub text: String,
    pub color: Color,
    at: Instant,
}

pub enum Modal {
    Help,
    Add { fields: [String; ADD_FIELDS.len()], focus: usize },
    Ack { phrase: String },
    Delete,
    Update(Offer),
}

pub struct App {
    pub reminders: Vec<Reminder>,
    pub table: TableState,
    pub modal: Option<Modal>,
    pub status: Option<Status>,
    pub daemon: Option<u32>,
    pub quit: bool,
    pub clock: Instant,
    /// Área das linhas da lista, para o clique.
    pub rows_area: Rect,
    /// Versão nova publicada, quando houver.
    pub update: Option<Offer>,
    /// Atualizou e precisa reabrir com o binário novo.
    pub restart: bool,
    update_check: Option<Receiver<anyhow::Result<Option<Offer>>>>,
    update_job: Option<Receiver<anyhow::Result<()>>>,
    loaded_at: Instant,
}

impl App {
    pub fn new() -> Self {
        let mut app = Self::with(Vec::new());
        app.reload();
        if update::enabled() {
            app.update_check = Some(in_background(update::check));
        }
        app
    }

    /// Estado inicial com os lembretes dados, sem ler o disco.
    pub fn with(reminders: Vec<Reminder>) -> Self {
        Self {
            reminders,
            table: TableState::default().with_selected(Some(0)),
            modal: None,
            status: None,
            daemon: None,
            quit: false,
            clock: Instant::now(),
            rows_area: Rect::default(),
            update: None,
            restart: false,
            update_check: None,
            update_job: None,
            loaded_at: Instant::now(),
        }
    }

    /// Algum lembrete está tocando?
    pub fn animating(&self) -> bool {
        let now = Timestamp::now();
        self.reminders.iter().any(|r| r.ringing(now))
    }

    /// Relê o disco de tempos em tempos e apaga a mensagem velha.
    pub fn refresh(&mut self) {
        if self.loaded_at.elapsed() >= REFRESH_EVERY {
            self.reload();
        }
        if let Some(Ok(result)) = self.update_check.as_ref().map(Receiver::try_recv) {
            self.update_check = None;
            // Falha na busca não incomoda: a TUI só mostra quando há versão nova.
            self.update = result.ok().flatten();
        }
        if let Some(Ok(result)) = self.update_job.as_ref().map(Receiver::try_recv) {
            self.update_job = None;
            match result {
                Ok(()) => {
                    self.restart = true;
                    self.quit = true;
                }
                Err(err) => self.say(format!("atualização falhou: {err:#}"), BAD),
            }
        }
        if self.status.as_ref().is_some_and(|s| s.at.elapsed() >= STATUS_FOR) {
            self.status = None;
        }
    }

    fn reload(&mut self) {
        self.loaded_at = Instant::now();
        self.daemon = daemon::running();
        match store::load() {
            Ok(mut reminders) => {
                reminders.sort_by_key(|r| r.due);
                self.reminders = reminders;
                let last = self.reminders.len().saturating_sub(1);
                self.table.select(Some(self.table.selected().unwrap_or(0).min(last)));
            }
            Err(err) => self.say(format!("{err:#}"), BAD),
        }
    }

    fn say(&mut self, text: String, color: Color) {
        self.status = Some(Status { text, color, at: Instant::now() });
    }

    /// Mostra o resultado na barra de status; devolve se deu certo.
    fn report(&mut self, result: anyhow::Result<String>) -> bool {
        let ok = result.is_ok();
        match result {
            Ok(text) => self.say(text, OK),
            Err(err) => self.say(format!("{err:#}"), BAD),
        }
        self.reload();
        ok
    }

    pub fn selected(&self) -> Option<&Reminder> {
        self.reminders.get(self.table.selected()?)
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.modal.take() {
            Some(modal) => self.modal_key(modal, key),
            None => self.list_key(key),
        }
    }

    fn list_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            KeyCode::Char('j') | KeyCode::Down => self.table.select_next(),
            KeyCode::Char('k') | KeyCode::Up => self.table.select_previous(),
            KeyCode::Home => self.table.select_first(),
            KeyCode::End => self.table.select_last(),
            KeyCode::Char('a') => {
                self.modal = Some(Modal::Add { fields: [String::new(), String::new(), DEFAULT_NAG.into()], focus: 0 });
            }
            KeyCode::Enter if self.selected().is_some() => self.modal = Some(Modal::Ack { phrase: String::new() }),
            KeyCode::Char('d') | KeyCode::Delete if self.selected().is_some() => self.modal = Some(Modal::Delete),
            KeyCode::Char('B') => self.toggle_daemon(),
            KeyCode::Char('U') if self.update_job.is_none() => self.modal = self.update.clone().map(Modal::Update),
            _ => {}
        }
    }

    fn modal_key(&mut self, modal: Modal, key: KeyEvent) {
        let count = ADD_FIELDS.len();
        self.modal = match (modal, key.code) {
            (_, KeyCode::Esc) | (Modal::Help, _) | (Modal::Delete, KeyCode::Char('n')) => None,
            (Modal::Delete, KeyCode::Char('s')) => {
                self.delete();
                None
            }
            (Modal::Update(_), KeyCode::Char('n')) => None,
            (Modal::Update(offer), KeyCode::Char('s')) => {
                self.say(format!("baixando a {}...", offer.version()), OK);
                self.update_job = Some(in_background(move || update::install(&offer)));
                None
            }
            (Modal::Add { fields, focus }, KeyCode::Tab | KeyCode::Down) => Some(Modal::Add { fields, focus: (focus + 1) % count }),
            (Modal::Add { fields, focus }, KeyCode::BackTab | KeyCode::Up) => {
                Some(Modal::Add { fields, focus: (focus + count - 1) % count })
            }
            (Modal::Add { fields, focus }, KeyCode::Enter) => (!self.add(&fields)).then_some(Modal::Add { fields, focus }),
            (Modal::Add { mut fields, focus }, code) => {
                edit(&mut fields[focus], code);
                Some(Modal::Add { fields, focus })
            }
            (Modal::Ack { phrase }, KeyCode::Enter) => {
                let ok = self.report(store::ack(&phrase));
                (!ok).then_some(Modal::Ack { phrase: String::new() })
            }
            (Modal::Ack { mut phrase }, code) => {
                edit(&mut phrase, code);
                Some(Modal::Ack { phrase })
            }
            (modal, _) => Some(modal),
        };
    }

    /// Cria o lembrete; devolve se deu certo.
    fn add(&mut self, [text, when_text, nag]: &[String; ADD_FIELDS.len()]) -> bool {
        let tokens: Vec<String> = when_text.split_whitespace().map(String::from).collect();
        let result = when::parse(&tokens, &Zoned::now())
            .and_then(|plan| store::add(text, plan, when::duration(nag)?))
            .map(|r| format!("✓ \"{}\" criado · senha: {}", r.text, r.phrase));
        self.report(result)
    }

    fn delete(&mut self) {
        let Some(phrase) = self.selected().map(|r| r.phrase.clone()) else { return };
        self.report(store::remove(&phrase));
    }

    fn toggle_daemon(&mut self) {
        let result = if self.daemon.is_some() {
            daemon::stop().map(|_| "daemon parado".to_string())
        } else {
            daemon::start().map(|_| "daemon ativo".to_string())
        };
        self.report(result);
    }

    pub fn on_mouse(&mut self, mouse: MouseEvent) {
        if self.modal.is_some() {
            return;
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if self.rows_area.contains(Position::new(mouse.column, mouse.row)) => {
                let index = self.table.offset() + (mouse.row - self.rows_area.y) as usize;
                if index < self.reminders.len() {
                    self.table.select(Some(index));
                }
            }
            MouseEventKind::ScrollDown => self.table.select_next(),
            MouseEventKind::ScrollUp => self.table.select_previous(),
            _ => {}
        }
    }
}

/// Edição de uma linha: digita e apaga com Backspace.
fn edit(text: &mut String, code: KeyCode) {
    match code {
        KeyCode::Char(ch) => text.push(ch),
        KeyCode::Backspace => {
            text.pop();
        }
        _ => {}
    }
}
