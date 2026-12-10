use jiff::Timestamp;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Row, Table, Wrap};

use super::app::{ADD_FIELDS, App, Modal};
use crate::constants::{
    ACCENT, APP_NAME, BAD, HELP, HELP_WIDTH, LABEL_WIDTH, MODAL_WIDTH, MUTED, OK, PHRASE_WIDTH, PULSE_PERIOD, RED_HIGH, RED_LOW, REPEAT_WIDTH, SELECTED_BG, STATE_WIDTH,
    WARN, WHEN_WIDTH,
};

/// Desenha a tela inteira.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let full = frame.area();
    let [header, body, footer] = Layout::vertical([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).areas(full);
    draw_header(frame, header, app);
    draw_list(frame, body, app);
    draw_footer(frame, footer, app);
    if app.modal.is_some() {
        frame.buffer_mut().set_style(full, Style::new().add_modifier(Modifier::DIM));
        draw_modal(frame, full, app);
    }
}

fn pane_block(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Span::styled(format!(" {title} "), Style::new().fg(ACCENT).bold()))
        .border_style(Style::new().fg(ACCENT))
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let now = Timestamp::now();
    let ringing = app.reminders.iter().filter(|r| r.ringing(now)).count();
    let daemon = match app.daemon {
        Some(_) => Span::styled("● daemon ativo", Style::new().fg(OK)),
        None => Span::styled("○ daemon parado · B inicia", Style::new().fg(WARN)),
    };
    let mut spans = vec![Span::styled(format!(" {APP_NAME} "), Style::new().fg(ACCENT).bold()), Span::raw(" "), daemon];
    if let Some(offer) = &app.update {
        spans.push(Span::styled(format!("  ↑ {} disponível · U atualiza", offer.version()), Style::new().fg(ACCENT)));
    }
    if ringing > 0 {
        spans.push(Span::styled(format!("  ● {ringing} tocando"), Style::new().fg(pulse(app)).bold()));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Vermelho que pulsa enquanto algo toca.
fn pulse(app: &App) -> Color {
    let phase = (app.clock.elapsed().as_millis() % PULSE_PERIOD.as_millis()) as f64 / PULSE_PERIOD.as_millis() as f64;
    let wave = (1.0 - (phase * std::f64::consts::TAU).cos()) / 2.0;
    let mix = |low: u8, high: u8| (low as f64 + (high as f64 - low as f64) * wave) as u8;
    Color::Rgb(mix(RED_LOW.0, RED_HIGH.0), mix(RED_LOW.1, RED_HIGH.1), mix(RED_LOW.2, RED_HIGH.2))
}

fn draw_list(frame: &mut Frame, area: Rect, app: &mut App) {
    let block = pane_block("lembretes");
    let inner = block.inner(area);
    if app.reminders.is_empty() {
        let text = Line::from(Span::styled("nenhum lembrete · a adiciona", Style::new().fg(MUTED)));
        frame.render_widget(Paragraph::new(text).block(block), area);
        return;
    }
    let now = Timestamp::now();
    let alert = pulse(app);
    app.rows_area = Rect { y: inner.y + 1, height: inner.height.saturating_sub(1), ..inner };
    let rows = app.reminders.iter().map(|r| {
        let (mark, mark_color, when_color) = if r.ringing(now) { ("●", alert, BAD) } else { ("○", MUTED, Color::Reset) };
        Row::new(vec![
            Span::styled(format!(" {mark}"), Style::new().fg(mark_color)),
            Span::styled(r.countdown(now), Style::new().fg(when_color)),
            Span::styled(r.repeat_label(), Style::new().fg(MUTED)),
            Span::styled(r.phrase.clone(), Style::new().fg(ACCENT)),
            Span::raw(format!("{} · {}", r.clock(), r.text)),
        ])
    });
    let widths = [
        Constraint::Length(STATE_WIDTH),
        Constraint::Length(WHEN_WIDTH),
        Constraint::Length(REPEAT_WIDTH),
        Constraint::Length(PHRASE_WIDTH),
        Constraint::Min(0),
    ];
    let header = Row::new(["", "quando", "repete", "senha", "texto"]).style(Style::new().fg(MUTED).bold());
    let table = Table::new(rows, widths).header(header).block(block).row_highlight_style(Style::new().bg(SELECTED_BG));
    frame.render_stateful_widget(table, area, &mut app.table);
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App) {
    let line = match &app.status {
        Some(status) => {
            Line::from(Span::styled(format!(" {}", status.text), Style::new().fg(status.color)))
        }
        None => Line::from(Span::styled(
            " Enter confirma · a adiciona · d apaga · B daemon · ? ajuda · q sai",
            Style::new().fg(MUTED),
        )),
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_modal(frame: &mut Frame, full: Rect, app: &App) {
    let Some(modal) = &app.modal else { return };
    let (title, lines, hint): (&str, Vec<Line>, &str) = match modal {
        Modal::Help => ("ajuda", HELP.iter().map(|text| Line::from(*text)).collect(), "qualquer tecla fecha"),
        Modal::Add { fields, focus } => {
            let mut lines: Vec<Line> = ADD_FIELDS
                .iter()
                .zip(fields)
                .enumerate()
                .map(|(index, (label, value))| input_line(label, value, index == *focus))
                .collect();
            lines.push(Line::default());
            lines.push(Line::styled("ex.: 14:30 · amanha 9:00 · 24/12 10:00 · in 20m · each 1d 9:00", Style::new().fg(MUTED)));
            ("novo lembrete", lines, "Tab troca · Enter salva · Esc cancela")
        }
        Modal::Ack { phrase } => {
            let text = app.selected().map_or(String::new(), |r| r.text.clone());
            let lines = vec![Line::from(Span::styled(text, Style::new().bold())), Line::from(""), input_line("senha", phrase, true)];
            ("confirmar lembrete", lines, "Enter confirma · Esc cancela")
        }
        Modal::Update(offer) => {
            let lines = vec![Line::from(format!("Atualizar de {} para {}? A premind reabre sozinha.", crate::update::current(), offer.version()))];
            ("atualizar?", lines, "sim (s) · não (n)")
        }
        Modal::Delete => {
            let text = app.selected().map_or(String::new(), |r| r.text.clone());
            let lines = vec![Line::from(vec![Span::raw("Apagar "), Span::styled(format!("\"{text}\""), Style::new().bold()), Span::raw("?")])];
            ("apagar?", lines, "sim (s) · não (n)")
        }
    };
    let width = if matches!(modal, Modal::Help) { HELP_WIDTH } else { MODAL_WIDTH };
    let area = centered(full, width, lines.len() as u16 + 4);
    frame.render_widget(Clear, area);
    let block = pane_block(title);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [text, _, bar] = Layout::vertical([Constraint::Min(0), Constraint::Length(1), Constraint::Length(1)]).areas(inner);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), text);
    frame.render_widget(Paragraph::new(Span::styled(hint, Style::new().fg(MUTED))), bar);
}

fn input_line(label: &str, value: &str, focused: bool) -> Line<'static> {
    let color = if focused { ACCENT } else { MUTED };
    let cursor = if focused { "▏" } else { "" };
    Line::from(vec![
        Span::styled(format!("{label:>LABEL_WIDTH$}: "), Style::new().fg(color).bold()),
        Span::raw(value.to_string()),
        Span::styled(cursor, Style::new().fg(ACCENT)),
    ])
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height)
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    use super::*;
    use crate::store::Reminder;

    fn screen(app: &mut App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(110, 24)).expect("terminal de teste");
        terminal.draw(|frame| draw(frame, app)).expect("desenho");
        terminal.backend().buffer().content().iter().map(|cell| cell.symbol()).collect()
    }

    fn app() -> App {
        let reminder = Reminder {
            text: "fazer deploy da api".into(),
            phrase: "batata peixe".into(),
            due: Timestamp::now() - SignedDuration::from_mins(5),
            every: Some(SignedDuration::from_hours(3)),
            nag: SignedDuration::from_mins(1),
            last_nag: None,
            notification: None,
        };
        App::with(vec![reminder])
    }

    #[test]
    fn lists_ringing_reminder_with_phrase() {
        let text = screen(&mut app());
        assert!(text.contains("tocando há 5m"));
        assert!(text.contains("batata peixe"));
        assert!(text.contains("a cada 3h"));
        assert!(text.contains("1 tocando"));
    }

    #[test]
    fn delete_asks_and_n_cancels() {
        let mut app = app();
        app.on_key(KeyEvent::from(KeyCode::Char('d')));
        assert!(screen(&mut app).contains("Apagar \"fazer deploy da api\"?"));
        app.on_key(KeyEvent::from(KeyCode::Char('n')));
        assert!(app.modal.is_none());
        assert_eq!(app.reminders.len(), 1);
    }

    #[test]
    fn add_modal_edits_fields() {
        let mut app = app();
        app.on_key(KeyEvent::from(KeyCode::Char('a')));
        for ch in "oi".chars() {
            app.on_key(KeyEvent::from(KeyCode::Char(ch)));
        }
        app.on_key(KeyEvent::from(KeyCode::Tab));
        app.on_key(KeyEvent::from(KeyCode::Char('9')));
        let Some(Modal::Add { fields, focus }) = &app.modal else { panic!("modal de adicionar fechou") };
        assert_eq!(fields, &["oi".to_string(), "9".into(), "1m".into()]);
        assert_eq!(*focus, 1);
    }
}
