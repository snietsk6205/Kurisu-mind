//! The terminal app. The mind runs on its own thread, so typing, scrolling and the pulse
//! at the top never wait for the model.

use crate::mind::{Event as Ev, Mind};
use crate::mood::Mood;
use crate::store::Message;
use crate::think::Thought;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const HER: Color = Color::Rgb(238, 150, 110);
const YOU: Color = Color::Rgb(130, 175, 215);
const INK: Color = Color::Rgb(226, 222, 214);
const DIM: Color = Color::Rgb(128, 124, 134);
const LINE: Color = Color::Rgb(72, 70, 82);
const GOOD: Color = Color::Rgb(140, 195, 150);
const BAD: Color = Color::Rgb(220, 105, 110);

enum Cmd {
    Say(String),
    Sleep,
    Facts,
    Name(String),
}

enum Out {
    Ev(Ev),
    Note(String),
    Idle,
    Error(String),
    Counts(i64, i64, i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Who {
    You,
    Her,
    Note,
}

pub struct App {
    log: Vec<(Who, String)>,
    input: Vec<char>,
    cursor: usize,
    sent: Vec<String>,
    recall_at: usize,
    pub mood: Mood,
    thought: Option<Thought>,
    /// Replies she's trying out.
    drafts: Vec<String>,
    show_mind: bool,
    stage: Option<&'static str>,
    speaking: bool,
    /// Text that passed the guard and is still being typed out.
    pending: std::collections::VecDeque<char>,
    scroll: u16,
    counts: (i64, i64, i64),
    model: String,
    born: Instant,
}

impl App {
    pub fn new(model: String, mood: Mood, past: Vec<Message>, counts: (i64, i64, i64)) -> Self {
        let mut log: Vec<_> = past.into_iter().map(|m| (if m.hers { Who::Her } else { Who::You }, m.text)).collect();
        if log.is_empty() {
            log.push((Who::Note, "Say something. She'll remember it. /help shows the rest.".into()));
        }
        Self {
            log,
            input: vec![],
            cursor: 0,
            sent: vec![],
            recall_at: 0,
            mood,
            thought: None,
            drafts: Vec::new(),
            show_mind: false,
            stage: None,
            speaking: false,
            pending: Default::default(),
            scroll: 0,
            counts,
            model,
            born: Instant::now(),
        }
    }

    fn note(&mut self, s: impl Into<String>) {
        self.log.push((Who::Note, s.into()));
        self.scroll = 0;
    }

    fn take(&mut self, o: Out) {
        match o {
            Out::Ev(Ev::Stage(s)) => self.stage = Some(s),
            Out::Ev(Ev::Thought(t)) => {
                self.thought = Some(*t);
                self.drafts.clear();
            }
            Out::Ev(Ev::Draft(d)) => self.drafts.push(d),
            Out::Ev(Ev::Mood(m)) => self.mood = *m,
            Out::Ev(Ev::Say(s)) => {
                if !self.speaking {
                    self.flush();
                    self.log.push((Who::Her, String::new()));
                    self.speaking = true;
                } else {
                    self.pending.push_back(' ');
                }
                self.pending.extend(s.chars());
            }
            Out::Ev(Ev::Done(_)) => {
                self.speaking = false;
                self.stage = Some("filing that away");
            }
            Out::Note(s) => {
                self.flush();
                self.note(s);
            }
            Out::Idle => self.stage = None,
            Out::Error(e) => {
                self.stage = None;
                self.speaking = false;
                self.note(format!("Something broke: {e}"));
            }
            Out::Counts(a, b, c) => self.counts = (a, b, c),
        }
    }

    /// Type out what's waiting, faster when there's a lot of it.
    fn tick(&mut self) {
        let n = 1 + self.pending.len() / 30;
        for _ in 0..n {
            if let (Some(c), Some(l)) = (self.pending.pop_front(), self.log.iter_mut().rev().find(|l| l.0 == Who::Her)) {
                l.1.push(c);
            }
        }
    }

    fn flush(&mut self) {
        while !self.pending.is_empty() {
            self.tick();
        }
    }

    /// Returns false to quit.
    fn enter(&mut self, tx: &Sender<Cmd>) -> bool {
        let text: String = self.input.drain(..).collect::<String>().trim().to_string();
        self.cursor = 0;
        self.scroll = 0;
        if text.is_empty() {
            return true;
        }
        self.sent.push(text.clone());
        self.recall_at = self.sent.len();
        let (cmd, rest) = text.split_once(' ').unwrap_or((&text, ""));
        match cmd {
            "/quit" | "/q" | "/exit" => return false,
            "/mind" => self.show_mind = !self.show_mind,
            "/sleep" => {
                self.stage = Some("falling asleep");
                tx.send(Cmd::Sleep).ok();
            }
            "/facts" => {
                tx.send(Cmd::Facts).ok();
            }
            "/name" if !rest.trim().is_empty() => {
                tx.send(Cmd::Name(rest.trim().to_string())).ok();
            }
            c if c.starts_with('/') => self.note(
                "/mind  watch her think\n/facts  what she knows about you\n/sleep  sort today into long-term memory\n/name Sam  what she should call you\n/quit  leave (she remembers)\n\nPage Up and Page Down scroll. Up arrow brings back what you typed.",
            ),
            _ => {
                self.flush();
                self.log.push((Who::You, text.clone()));
                self.stage = Some("reading");
                tx.send(Cmd::Say(text)).ok();
            }
        }
        true
    }

    fn key(&mut self, code: KeyCode, ctrl: bool, tx: &Sender<Cmd>) -> bool {
        match code {
            KeyCode::Char('c' | 'd') if ctrl => return false,
            KeyCode::Char('u') if ctrl => {
                self.input.drain(..self.cursor);
                self.cursor = 0;
            }
            KeyCode::Char('w') if ctrl => {
                let mut i = self.cursor;
                while i > 0 && self.input[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && self.input[i - 1] != ' ' {
                    i -= 1;
                }
                self.input.drain(i..self.cursor);
                self.cursor = i;
            }
            KeyCode::Char(c) if !ctrl => {
                self.input.insert(self.cursor, c);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.input.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.input.len() => {
                self.input.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.input.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.input.len(),
            KeyCode::Up | KeyCode::Down if !self.sent.is_empty() => {
                self.recall_at =
                    if code == KeyCode::Up { self.recall_at.saturating_sub(1) } else { (self.recall_at + 1).min(self.sent.len()) };
                self.input = self.sent.get(self.recall_at).map(|s| s.chars().collect()).unwrap_or_default();
                self.cursor = self.input.len();
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_add(8),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(8),
            KeyCode::Tab => self.show_mind = !self.show_mind,
            KeyCode::Enter => return self.enter(tx),
            _ => {}
        }
        true
    }

    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let inner_w = area.width.saturating_sub(6).max(1) as usize;
        let (input_lines, cx, cy) = wrap_input(&self.input, self.cursor, inner_w);
        let input_h = (input_lines.len() as u16).clamp(1, 6) + 2;
        let [head, body, foot, hint] =
            Layout::vertical([Constraint::Length(2), Constraint::Min(3), Constraint::Length(input_h), Constraint::Length(1)]).areas(area);
        self.header(f, head);
        // The mind sits beside the chat if there's room, and above it if there isn't.
        let (chat, mind) = match self.show_mind {
            true if area.width >= 90 => {
                let [a, b] = Layout::horizontal([Constraint::Min(40), Constraint::Length(44)]).areas(body);
                (a, Some(b))
            }
            true => {
                let [b, a] = Layout::vertical([Constraint::Percentage(55), Constraint::Min(3)]).areas(body);
                (a, Some(b))
            }
            false => (body, None),
        };
        self.chat(f, chat);
        if let Some(m) = mind {
            self.mind(f, m);
        }
        let skip = (cy + 1).saturating_sub(input_h - 2);
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(if self.stage.is_some() { LINE } else { YOU }))
            .padding(Padding::horizontal(1));
        let text: Vec<Line> = if self.input.is_empty() {
            vec![Line::styled("Write to her", Style::new().fg(DIM))]
        } else {
            input_lines.into_iter().map(|l| Line::styled(l, Style::new().fg(INK))).collect()
        };
        f.render_widget(Paragraph::new(text).scroll((skip, 0)).block(block), foot);
        f.set_cursor_position((foot.x + 2 + cx, foot.y + 1 + cy - skip));
        let left = match self.stage {
            Some(s) => format!("  {} {s}", ["·", "∙", "•", "∙"][(self.born.elapsed().as_millis() / 200 % 4) as usize]),
            None => "  enter sends   tab her mind   /help".into(),
        };
        f.render_widget(Paragraph::new(Line::styled(left, Style::new().fg(DIM))), hint);
    }

    fn header(&self, f: &mut Frame, a: Rect) {
        let left = vec![
            Span::styled("  amadeus", Style::new().fg(HER).bold()),
            Span::styled(format!("  {}", self.mood.name()), Style::new().fg(INK)),
        ];
        let used: usize = left.iter().map(|s| s.content.width()).sum();
        let right = format!("{} facts  {} episodes  {}  ", self.counts.1, self.counts.2, self.model);
        let right = if (a.width as usize) < used + right.width() + 14 { String::new() } else { right };
        let room = (a.width as usize).saturating_sub(used + right.width() + 4);
        // Her pulse. Calm is slow and flat, upset is fast and tall.
        let t = self.born.elapsed().as_secs_f64() * (0.6 + 2.4 * self.mood.arousal);
        let bars = ["▁", "▂", "▃", "▄", "▅", "▆", "▇"];
        let pulse: String = (0..room.min(48))
            .map(|i| {
                let x = t - i as f64 * 0.22;
                let beat = (x.sin() * 0.5 + 0.5).powi(6) + 0.25 * ((x * 2.7).sin() * 0.5 + 0.5).powi(4);
                bars[((beat * (0.35 + self.mood.arousal) * 6.0) as usize).min(6)]
            })
            .collect();
        let tone = if self.mood.hurt.max(self.mood.irritation) > 0.3 {
            BAD
        } else if self.mood.valence > 0.4 {
            GOOD
        } else {
            HER
        };
        let mut line = left;
        line.push(Span::raw("  "));
        line.push(Span::styled(pulse, Style::new().fg(tone).dim()));
        let pad = (a.width as usize).saturating_sub(line.iter().map(|s| s.content.width()).sum::<usize>() + right.width());
        line.push(Span::raw(" ".repeat(pad)));
        line.push(Span::styled(right, Style::new().fg(DIM)));
        f.render_widget(Paragraph::new(vec![Line::from(line), Line::styled("─".repeat(a.width as usize), Style::new().fg(LINE))]), a);
    }

    fn chat(&mut self, f: &mut Frame, a: Rect) {
        let width = (a.width.saturating_sub(4)).clamp(10, 92) as usize;
        let mut lines: Vec<Line> = Vec::new();
        let mut last = None;
        for (who, text) in &self.log {
            let (name, colour, style) = match who {
                Who::Her => ("Kurisu", HER, Style::new().fg(INK)),
                Who::You => ("you", YOU, Style::new().fg(INK)),
                Who::Note => ("", DIM, Style::new().fg(DIM).italic()),
            };
            if last != Some(*who) || *who == Who::Note {
                lines.push(Line::default());
                if !name.is_empty() {
                    lines.push(Line::styled(format!("  {name}"), Style::new().fg(colour).bold()));
                }
            }
            for l in text.split('\n').flat_map(|p| wrap(p, width)) {
                lines.push(Line::from(vec![Span::styled("  ", Style::new().fg(colour)), Span::styled(l, style)]));
            }
            last = Some(*who);
        }
        let over = (lines.len() as u16).saturating_sub(a.height);
        self.scroll = self.scroll.min(over);
        f.render_widget(Paragraph::new(lines).scroll((over - self.scroll, 0)), a);
    }

    fn mind(&self, f: &mut Frame, a: Rect) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(LINE))
            .title(Span::styled(" her mind ", Style::new().fg(HER)))
            .padding(Padding::horizontal(1));
        let w = a.width.saturating_sub(4) as usize;
        let m = &self.mood;
        let mut l: Vec<Line> = Vec::new();
        for (n, v, c) in [
            ("pleased", (m.valence + 1.0) / 2.0, GOOD),
            ("worked up", m.arousal, HER),
            ("irritated", m.irritation, BAD),
            ("hurt", m.hurt, BAD),
            ("flustered", m.embarrassment, HER),
            ("worried", m.concern, YOU),
            ("trust", m.bond, GOOD),
        ] {
            let room = w.saturating_sub(12);
            let full = (v.clamp(0.0, 1.0) * room as f64).round() as usize;
            l.push(Line::from(vec![
                Span::styled(format!("{n:<11}"), Style::new().fg(DIM)),
                Span::styled("━".repeat(full), Style::new().fg(c)),
                Span::styled("─".repeat(room - full), Style::new().fg(LINE)),
            ]));
        }
        if !m.cause.is_empty() {
            l.push(Line::styled(format!("because: {}", m.cause), Style::new().fg(DIM).italic()));
        }
        if let Some(t) = &self.thought {
            let mut part = |head: &str, body: &str, c: Color| {
                if !body.is_empty() {
                    l.push(Line::default());
                    l.push(Line::styled(head.to_string(), Style::new().fg(c)));
                    l.push(Line::styled(body.to_string(), Style::new().fg(INK)));
                }
            };
            part("this is", &t.kind.replace('_', " "), DIM);
            part("it makes me feel", &t.feeling, HER);
            part("I remember", &t.remembered.join("\n"), YOU);
            part(
                "do I really know?",
                match t.knows {
                    Some(true) => "yes",
                    Some(false) => "no, and I'll say so",
                    None => "",
                },
                YOU,
            );
            part("I notice", &t.detail, YOU);
            part("I think", &t.thought, HER);
            part("worked out", t.sum.as_deref().unwrap_or(""), GOOD);
            part("I won't say", &t.hold_back, BAD);
            let l: Vec<_> = self.drafts.iter().map(|d| format!("- {d}")).collect();
            part("typing, deleting, typing", &l.join("\n"), DIM);
        } else {
            l.push(Line::default());
            l.push(Line::styled("Say something and watch.", Style::new().fg(DIM)));
        }
        f.render_widget(Paragraph::new(l).wrap(Wrap { trim: true }).block(block), a);
    }
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in s.split(' ') {
        let mut word = word.to_string();
        let used = out.last().unwrap().width();
        if used > 0 && used + 1 + word.width() > width {
            out.push(String::new());
        } else if used > 0 {
            out.last_mut().unwrap().push(' ');
        }
        while word.width() > width {
            let mut n = 0;
            let cut = word
                .char_indices()
                .find(|(_, c)| {
                    n += c.width().unwrap_or(0);
                    n > width
                })
                .map_or(word.len(), |(i, _)| i.max(1));
            let rest = word.split_off(cut);
            out.last_mut().unwrap().push_str(&word);
            out.push(String::new());
            word = rest;
        }
        out.last_mut().unwrap().push_str(&word);
    }
    out
}

/// Wrap by character so the cursor position is exact.
fn wrap_input(input: &[char], cursor: usize, width: usize) -> (Vec<String>, u16, u16) {
    let (mut lines, mut x, mut at) = (vec![String::new()], 0, (0, 0));
    for (i, c) in input.iter().enumerate() {
        let w = c.width().unwrap_or(0);
        if x + w > width {
            lines.push(String::new());
            x = 0;
        }
        if i == cursor {
            at = (x as u16, lines.len() as u16 - 1);
        }
        lines.last_mut().unwrap().push(*c);
        x += w;
    }
    if cursor == input.len() {
        at = (x as u16, lines.len() as u16 - 1);
    }
    (lines, at.0, at.1)
}

fn work(mut mind: Mind, auto_sleep: bool, rx: Receiver<Cmd>, tx: Sender<Out>) {
    let nap = |mind: &mut Mind, tx: &Sender<Out>| -> Result<()> {
        let r = mind.sleep(&mut |_| {
            tx.send(Out::Ev(Ev::Stage("asleep, sorting memories"))).ok();
        })?;
        tx.send(Out::Note(format!("She slept: {r}.")))?;
        tx.send(Out::Ev(Ev::Mood(Box::new(mind.mood()?))))?;
        Ok(())
    };
    let counts = |mind: &Mind, tx: &Sender<Out>| {
        if let Ok((a, b, c)) = mind.store.counts() {
            tx.send(Out::Counts(a, b, c)).ok();
        }
        tx.send(Out::Idle).ok();
    };
    let start = |mind: &mut Mind| -> Result<()> {
        mind.digest()?;
        if auto_sleep && mind.needs_sleep()? {
            nap(mind, &tx)?;
        }
        Ok(())
    };
    if let Err(e) = start(&mut mind) {
        tx.send(Out::Error(format!("{e:#}"))).ok();
    }
    counts(&mind, &tx);
    for cmd in rx {
        let r = match cmd {
            Cmd::Say(s) => mind
                .turn(&s, &mut |e| {
                    tx.send(Out::Ev(e)).ok();
                })
                .and_then(|_| mind.digest().map(|_| ())),
            Cmd::Sleep => mind.digest().and_then(|_| nap(&mut mind, &tx)),
            Cmd::Name(n) => mind.store.set_meta("name", &n).map(|_| {
                tx.send(Out::Note(format!("She'll call you {n}."))).ok();
            }),
            Cmd::Facts => mind.store.facts().map(|all| {
                let l: Vec<String> = all
                    .iter()
                    .filter(|f| f.superseded_by.is_none())
                    .map(|f| {
                        let old: Vec<String> = crate::recall::history(&all, f.id)
                            .into_iter()
                            .map(|(t, at)| format!("   before {}: {t}", crate::mind::date(at)))
                            .collect();
                        [vec![format!("· {}", f.text)], old].concat().join("\n")
                    })
                    .collect();
                tx.send(Out::Note(if l.is_empty() { "She doesn't know anything about you yet.".into() } else { l.join("\n") })).ok();
            }),
        };
        if let Err(e) = r {
            tx.send(Out::Error(format!("{e:#}"))).ok();
        }
        counts(&mind, &tx);
    }
}

pub fn run(mind: Mind, model: String, auto_sleep: bool) -> Result<()> {
    let mut app = App::new(model, mind.mood()?, mind.store.recent(40)?, mind.store.counts()?);
    app.thought = mind.store.last_thought()?.and_then(|s| serde_json::from_str(&s).ok());
    app.stage = Some("waking up");
    let (tx, cmds) = channel();
    let (out, rx) = channel();
    std::thread::spawn(move || work(mind, auto_sleep, cmds, out));
    let mut term = ratatui::init();
    crossterm::execute!(std::io::stdout(), event::EnableMouseCapture, event::EnableBracketedPaste).ok();
    let r = (|| -> Result<()> {
        loop {
            while let Ok(o) = rx.try_recv() {
                app.take(o);
            }
            app.tick();
            term.draw(|f| app.draw(f))?;
            if event::poll(Duration::from_millis(33))? {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if !app.key(k.code, k.modifiers.contains(KeyModifiers::CONTROL), &tx) {
                            return Ok(());
                        }
                    }
                    Event::Paste(s) => s.chars().map(|c| if c.is_control() { ' ' } else { c }).for_each(|c| {
                        app.key(KeyCode::Char(c), false, &tx);
                    }),
                    Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => app.scroll = app.scroll.saturating_add(3),
                    Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => app.scroll = app.scroll.saturating_sub(3),
                    _ => {}
                }
            }
        }
    })();
    crossterm::execute!(std::io::stdout(), event::DisableMouseCapture, event::DisableBracketedPaste).ok();
    ratatui::restore();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        t.backend().to_string()
    }

    fn app() -> App {
        App::new("test".into(), Mood::default(), vec![], (0, 3, 1))
    }

    #[test]
    fn a_reply_streams_in_and_the_mind_shows() {
        let mut a = app();
        let (tx, rx) = channel();
        "hello".chars().for_each(|c| {
            a.key(KeyCode::Char(c), false, &tx);
        });
        a.key(KeyCode::Enter, false, &tx);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Say(s)) if s == "hello"));
        a.take(Out::Ev(Ev::Thought(Box::new(Thought { hold_back: "I missed them".into(), ..Thought::default() }))));
        a.take(Out::Ev(Ev::Say("You're late.".into())));
        a.tick();
        assert!(!screen(&mut a, 110, 40).contains("You're late."), "it types, it doesn't pop in");
        a.flush();
        "/mind".chars().for_each(|c| {
            a.key(KeyCode::Char(c), false, &tx);
        });
        a.key(KeyCode::Enter, false, &tx);
        let s = screen(&mut a, 110, 40);
        assert!(s.contains("You're late.") && s.contains("I missed them") && s.contains("her mind"), "{s}");
    }

    #[test]
    fn survives_tiny_and_odd_screens() {
        let mut a = app();
        a.show_mind = true;
        a.log.push((Who::Her, format!("{} ok", "x".repeat(300))));
        a.input = "日本語テキスト and a long line that has to wrap somewhere".chars().collect();
        a.cursor = a.input.len();
        for (w, h) in [(1, 1), (8, 4), (20, 8), (80, 24), (200, 60)] {
            screen(&mut a, w, h);
        }
    }

    #[test]
    fn wrapping_keeps_every_word() {
        let t = "one two three four five";
        assert_eq!(wrap(t, 9).join(" "), t);
        assert!(wrap(t, 9).iter().all(|l| l.width() <= 9));
    }
}
