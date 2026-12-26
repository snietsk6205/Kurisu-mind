//! The terminal app: a full screen that is mostly signal. The mind, her voice and her ears
//! run on their own threads, so typing and the picture never wait for a model.

use crate::ears::{self, Ears};
use crate::mind::{Event as Ev, Mind};
use crate::mood::Mood;
use crate::signal::{self, BAD, DIM, GOOD, HER, INK, LINE, YOU};
use crate::sound::{self, Mouth};
use crate::store::Message;
use crate::think::Thought;
use crate::{critique, life};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// How long the boot sequence and a shift of the world line take, in seconds.
const BOOT: f64 = 4.2;
const SHIFT: f64 = 1.8;
const RING: f64 = 30.0;

enum Cmd {
    Say(String),
    Sleep,
    Facts,
    Notebook,
    Name(String),
    Paper(String),
    Voice(bool),
    Answer(bool),
    CutOff,
}

enum Out {
    Ev(Ev),
    Note(String),
    Idle,
    Error(String),
    Counts(i64, i64, i64),
    /// What she says out loud, under the English.
    Aloud(String),
    Line(f64),
    Ring,
    Heard(Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Who {
    You,
    Her,
    Note,
    Aloud,
}

/// One movement of her hands on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    Put(char),
    Delete,
    Pause,
}

/// What the start-up found, shown while the picture comes in. Every line of it is real.
pub struct Facts {
    pub model: String,
    pub line: crate::persona::Line,
    pub checks: Vec<String>,
}

/// Settings the app needs while it runs.
#[derive(Clone)]
pub struct Options {
    pub auto_sleep: bool,
    pub calls: bool,
    pub voice: Option<String>,
    pub threads: usize,
    pub language: Option<String>,
    pub ears: std::path::PathBuf,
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
    stage: Option<String>,
    speaking: bool,
    /// What her hands still have to do.
    pending: VecDeque<Key>,
    scroll: u16,
    counts: (i64, i64, i64),
    facts: Facts,
    born: Instant,
    booting: bool,
    number: f64,
    shifted: Option<Instant>,
    ringing: Option<Instant>,
    mouth: Option<Mouth>,
    wave: Vec<f32>,
    listening: Arc<AtomicBool>,
    language: Option<String>,
    ears: std::path::PathBuf,
}

impl App {
    pub fn new(facts: Facts, mood: Mood, past: Vec<Message>, counts: (i64, i64, i64)) -> Self {
        let mut log: Vec<_> = past.into_iter().map(|m| (if m.hers { Who::Her } else { Who::You }, m.text)).collect();
        if log.is_empty() {
            log.push((Who::Note, "She doesn't know you. /help shows what you can do.".into()));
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
            facts,
            born: Instant::now(),
            booting: false,
            number: 0.0,
            shifted: None,
            ringing: None,
            mouth: None,
            wave: vec![],
            listening: Arc::default(),
            language: None,
            ears: ears::file("small"),
        }
    }

    fn note(&mut self, s: impl Into<String>) {
        self.log.push((Who::Note, s.into()));
        self.scroll = 0;
    }

    fn take(&mut self, o: Out) {
        match o {
            Out::Ev(Ev::Stage(s)) => self.stage = Some(s.into()),
            Out::Ev(Ev::Thought(t)) => {
                self.thought = Some(*t);
                self.drafts.clear();
            }
            Out::Ev(Ev::Draft(d)) => self.drafts.push(d),
            Out::Ev(Ev::Mood(m)) => self.mood = *m,
            Out::Ev(Ev::Say(s)) => {
                if self.speaking {
                    self.pending.push_back(Key::Put(' '));
                } else {
                    self.flush();
                    self.log.push((Who::Her, String::new()));
                    self.speaking = true;
                    self.rethink(&s);
                }
                self.pending.extend(s.chars().map(Key::Put));
            }
            Out::Ev(Ev::Done(_)) => {
                self.speaking = false;
                self.stage = Some("filing that away".into());
            }
            Out::Ev(Ev::Read) => {
                self.flush();
                self.note("Read.");
            }
            Out::Ev(Ev::Left(_)) => {
                self.flush();
                self.note("Kurisu has left the conversation.");
            }
            Out::Aloud(s) => self.log.push((Who::Aloud, s)),
            Out::Line(x) => {
                if self.number != 0.0 && (x - self.number).abs() > 1e-9 {
                    self.shifted = Some(Instant::now());
                }
                self.number = x;
            }
            Out::Ring => self.ringing = Some(Instant::now()),
            Out::Heard(s) => {
                self.stage = None;
                match s {
                    Some(s) => {
                        self.input = s.chars().collect();
                        self.cursor = self.input.len();
                    }
                    None => self.note("I didn't hear anything."),
                }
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

    /// If she dropped a draft that began differently, or nearly said what she'd never admit,
    /// she starts typing that, stops and deletes it.
    fn rethink(&mut self, sent: &str) {
        let first = |s: &str| s.split_whitespace().next().unwrap_or("").to_lowercase();
        let Some(d) = self.drafts.iter().find(|d| first(d) != first(sent) && d.split_whitespace().count() > 4) else { return };
        let words = 3 + d.len() % 4;
        let start: String = d.split_whitespace().take(words).collect::<Vec<_>>().join(" ");
        self.pending.extend(start.chars().map(Key::Put));
        self.pending.extend([Key::Pause; 16]);
        self.pending.extend(start.chars().map(|_| Key::Delete));
        self.pending.extend([Key::Pause; 8]);
    }

    fn press(&mut self) -> Option<Key> {
        let k = self.pending.pop_front()?;
        if let Some(l) = self.log.iter_mut().rev().find(|l| l.0 == Who::Her) {
            match k {
                Key::Put(c) => l.1.push(c),
                Key::Delete => {
                    l.1.pop();
                }
                Key::Pause => {}
            }
        }
        Some(k)
    }

    /// Type out what's waiting, faster when there's a lot of it.
    fn tick(&mut self) {
        let left = self.pending.iter().filter(|k| matches!(k, Key::Put(_))).count();
        for _ in 0..1 + left / 40 {
            if self.press() == Some(Key::Pause) {
                break;
            }
        }
        if let Some(m) = &self.mouth {
            self.wave = m.wave();
            if let Some(e) = m.trouble.lock().unwrap().take() {
                self.log.push((Who::Note, format!("Her voice stopped working: {e}")));
            }
        }
    }

    fn flush(&mut self) {
        while self.press().is_some() {}
    }

    /// Stop her voice. She notices if she was in the middle of something.
    fn hush(&mut self, tx: &Sender<Cmd>) {
        if self.mouth.as_ref().is_some_and(Mouth::hush) {
            tx.send(Cmd::CutOff).ok();
        }
    }

    /// The microphone, on its own thread. Pressing the key again ends it early.
    fn listen(&mut self, tx: &Sender<Cmd>, out: &Sender<Out>) {
        if self.listening.swap(true, SeqCst) {
            self.listening.store(false, SeqCst);
            return;
        }
        self.hush(tx);
        self.stage = Some("listening. F2 when you're done".into());
        let (on, out, file, lang) = (self.listening.clone(), out.clone(), self.ears.clone(), self.language.clone());
        std::thread::spawn(move || {
            static EARS: Mutex<Option<Ears>> = Mutex::new(None);
            let r = (|| -> Result<Option<String>> {
                let Some(sound) = sound::listen(&|| !on.load(SeqCst))? else { return Ok(None) };
                out.send(Out::Ev(Ev::Stage("writing down what you said"))).ok();
                let mut e = EARS.lock().unwrap();
                if e.is_none() {
                    *e = Some(Ears::open(&file, 4)?);
                }
                Ok(Some(e.as_mut().unwrap().write_down(&sound, lang.as_deref())?).filter(|s| !s.is_empty()))
            })();
            on.store(false, SeqCst);
            out.send(r.map_or_else(|e| Out::Error(format!("{e:#}")), Out::Heard)).ok();
        });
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
                self.stage = Some("falling asleep".into());
                tx.send(Cmd::Sleep).ok();
            }
            "/facts" => {
                tx.send(Cmd::Facts).ok();
            }
            "/notebook" => {
                tx.send(Cmd::Notebook).ok();
            }
            "/diary" => {
                let ask = "Show me your diary.";
                self.log.push((Who::You, ask.into()));
                self.stage = Some("reading".into());
                tx.send(Cmd::Say(ask.into())).ok();
            }
            "/voice" => {
                tx.send(Cmd::Voice(rest.trim() != "off")).ok();
            }
            "/read" if !rest.trim().is_empty() => {
                self.log.push((Who::You, format!("Read this: {}", rest.trim())));
                self.stage = Some("reading".into());
                tx.send(Cmd::Paper(rest.trim().to_string())).ok();
            }
            "/name" if !rest.trim().is_empty() => {
                tx.send(Cmd::Name(rest.trim().to_string())).ok();
            }
            c if c.starts_with('/') => self.note(
                "F2  talk to her out loud, also while she's talking\nEsc  stop her voice\nTab  watch her think\n/read paper.pdf  let her take a paper or a proof apart\n/notebook  what she's been working on\n/facts  what she knows about you\n/voice off  no sound (/voice on)\n/sleep  sort today into long-term memory\n/name Sam  what she should call you\n/quit  leave (she remembers)\n\nPage Up and Page Down scroll. Up arrow brings back what you typed.",
            ),
            _ => {
                // They read faster than she talks. That's no interruption, so only Esc and the microphone are.
                if let Some(m) = &self.mouth {
                    m.hush();
                }
                self.flush();
                self.log.push((Who::You, text.clone()));
                self.stage = Some("reading".into());
                tx.send(Cmd::Say(text)).ok();
            }
        }
        true
    }

    fn key(&mut self, code: KeyCode, ctrl: bool, tx: &Sender<Cmd>) -> bool {
        if self.booting {
            self.booting = false;
            return !(ctrl && matches!(code, KeyCode::Char('c' | 'd')));
        }
        if self.ringing.is_some() && !ctrl {
            let yes = matches!(code, KeyCode::Enter | KeyCode::Char('y' | ' '));
            if yes || matches!(code, KeyCode::Esc | KeyCode::Char('n')) {
                self.ringing = None;
                self.stage = yes.then(|| "picking up".into());
                tx.send(Cmd::Answer(yes)).ok();
            }
            return true;
        }
        match code {
            KeyCode::Esc => self.hush(tx),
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

    fn frame(&self) -> u64 {
        (self.born.elapsed().as_millis() / 66) as u64
    }

    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let t = self.born.elapsed().as_secs_f64();
        if self.booting {
            if t < BOOT {
                return self.boot(f, area, t / BOOT);
            }
            self.booting = false;
        }
        let inner_w = area.width.saturating_sub(6).max(1) as usize;
        let (input_lines, cx, cy) = wrap_input(&self.input, self.cursor, inner_w);
        let input_h = (input_lines.len() as u16).clamp(1, 6) + 2;
        let head_h = if area.height >= 34 {
            11
        } else if area.height >= 22 {
            7
        } else {
            2
        };
        let [head, body, foot, hint] =
            Layout::vertical([Constraint::Length(head_h), Constraint::Min(3), Constraint::Length(input_h), Constraint::Length(1)])
                .areas(area);
        self.picture(f, head, t);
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
        let left = match &self.stage {
            Some(s) => format!("  {} {s}", ["·", "∙", "•", "∙"][(t * 5.0) as usize % 4]),
            None => "  enter sends   F2 speak   tab her mind   /help".into(),
        };
        f.render_widget(Paragraph::new(Line::styled(left, Style::new().fg(DIM))), hint);
        if let Some(r) = self.ringing {
            self.ring(f, area, r.elapsed().as_secs_f64());
        }
    }

    /// The signal she arrives on: static, her voice, and which world this is.
    fn picture(&self, f: &mut Frame, a: Rect, t: f64) {
        let shift = self.shifted.map_or(0.0, |s| (1.0 - s.elapsed().as_secs_f64() / SHIFT).max(0.0));
        let upset = self.mood.hurt.max(self.mood.irritation);
        let tone = signal::tone(&self.mood);
        let frame = self.frame();
        if a.height < 5 {
            let l = Line::from(vec![
                Span::styled("  amadeus", Style::new().fg(HER).bold()),
                Span::styled(format!("  {}  ", self.mood.name()), Style::new().fg(INK)),
                Span::styled(format!("{:.6}", self.number), Style::new().fg(tone)),
            ]);
            f.render_widget(Paragraph::new(vec![l, Line::styled("─".repeat(a.width as usize), Style::new().fg(LINE))]), a);
            return;
        }
        signal::noise(f.buffer_mut(), a, frame / 2, 0.012 + 0.05 * upset + 0.5 * shift, tone);
        let w = Rect { y: a.y + 1, height: a.height - 2, ..a };
        signal::wave(f.buffer_mut(), w, t, &self.wave, &self.mood);
        let put = |f: &mut Frame, x: u16, y: u16, s: &str, st: Style| {
            if x < a.right() && y < a.bottom() {
                let room = (a.right() - x).min(s.width() as u16);
                f.render_widget(Paragraph::new(s.to_string()).style(st), Rect::new(x, y, room, 1));
            }
        };
        put(f, a.x + 2, a.y, "AMADEUS", Style::new().fg(HER).bold());
        put(f, a.x + 11, a.y, self.mood.name(), Style::new().fg(INK));
        let rows = signal::number(self.number, frame, shift);
        let wide = rows[0].width() as u16;
        if a.width > wide + 34 {
            let x = a.right() - wide - 2;
            for (i, r) in rows.iter().enumerate() {
                put(f, x, a.y + 1 + i as u16, r, Style::new().fg(signal::mix(tone, INK, 0.3)));
            }
            put(f, x, a.y, "world line", Style::new().fg(DIM));
        }
        let small = format!("{} facts   {} episodes   {}", self.counts.1, self.counts.2, self.facts.model);
        put(f, a.x + 2, a.bottom() - 1, &small, Style::new().fg(DIM));
    }

    fn boot(&self, f: &mut Frame, a: Rect, t: f64) {
        let frame = self.frame();
        signal::noise(f.buffer_mut(), a, frame, 0.5 * (1.0 - t).powi(2) + 0.01, HER);
        let title = signal::emerge("A  M  A  D  E  U  S", (t * 2.4).min(1.0), frame);
        let mid = a.height / 2;
        let row = |f: &mut Frame, y: u16, s: &str, st: Style| {
            if y < a.height {
                f.render_widget(Paragraph::new(s.to_string()).style(st).alignment(Alignment::Center), Rect::new(a.x, a.y + y, a.width, 1));
            }
        };
        row(f, mid.saturating_sub(4), &title, Style::new().fg(HER).bold());
        for (i, c) in self.facts.checks.iter().enumerate() {
            let own = (t - 0.25 - 0.09 * i as f64) * 4.0;
            if own > 0.0 {
                row(f, mid.saturating_sub(1) + i as u16, &signal::emerge(c, own.min(1.0), frame), Style::new().fg(DIM));
            }
        }
        if t > 0.7 && a.height > 14 {
            for (i, r) in signal::number(self.number, frame, (1.0 - t) * 3.0).iter().enumerate() {
                row(f, mid + self.facts.checks.len() as u16 + i as u16, r, Style::new().fg(INK));
            }
        }
    }

    fn ring(&mut self, f: &mut Frame, a: Rect, t: f64) {
        let (w, h) = (46.min(a.width), 9.min(a.height));
        let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
        f.render_widget(Clear, r);
        let on = (t * 2.0) as u64 % 3 != 2;
        let block = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(if on { HER } else { LINE }));
        signal::noise(f.buffer_mut(), r, self.frame(), if on { 0.12 } else { 0.03 }, HER);
        let text = vec![
            Line::default(),
            Line::styled("incoming call", Style::new().fg(DIM)),
            Line::styled("Kurisu", Style::new().fg(HER).bold()),
            Line::default(),
            Line::styled("enter  answer      esc  decline", Style::new().fg(INK)),
        ];
        f.render_widget(Paragraph::new(text).alignment(Alignment::Center).block(block), r);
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
                Who::Aloud => ("", LINE, Style::new().fg(signal::mix(HER, LINE, 0.45))),
            };
            if (last != Some(*who) && *who != Who::Aloud) || *who == Who::Note {
                lines.push(Line::default());
                if !name.is_empty() {
                    lines.push(Line::styled(format!("  {name}"), Style::new().fg(colour).bold()));
                }
            }
            for l in text.split('\n').flat_map(|p| wrap(p, width)) {
                lines.push(Line::from(vec![Span::styled("  ", Style::new().fg(colour)), Span::styled(l, style)]));
            }
            last = Some(if *who == Who::Aloud { Who::Her } else { *who });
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

struct Worker {
    mind: Mind,
    o: Options,
    tx: Sender<Out>,
    mouth: Option<Mouth>,
}

impl Worker {
    fn send(&self, o: Out) {
        self.tx.send(o).ok();
    }

    fn nap(&mut self) -> Result<()> {
        let tx = self.tx.clone();
        let r = self.mind.sleep(&mut |_| {
            tx.send(Out::Ev(Ev::Stage("asleep, sorting memories"))).ok();
        })?;
        self.send(Out::Note(format!("She slept: {r}.")));
        self.send(Out::Ev(Ev::Mood(Box::new(self.mind.mood()?))));
        Ok(())
    }

    fn settle(&self) {
        if let Ok((a, b, c)) = self.mind.store.counts() {
            self.send(Out::Counts(a, b, c));
        }
        if let Ok(x) = life::world_line(&self.mind.store, self.mind.line) {
            self.send(Out::Line(x));
        }
        self.send(Out::Idle);
    }

    /// What they wrote while she was still waking up goes into `early`.
    fn start(&mut self, rx: &Receiver<Cmd>, early: &mut Vec<Cmd>) -> Result<()> {
        let tx = self.tx.clone();
        self.mind.digest()?;
        if self.o.auto_sleep && self.mind.needs_sleep()? {
            self.nap()?;
        }
        self.mind.wake(&mut |s| {
            let s = if s == "reading" { "she's finishing a paper" } else { "she's finishing a page in her notebook" };
            tx.send(Out::Ev(Ev::Stage(s))).ok();
            early.extend(rx.try_iter());
            early.is_empty()
        })
    }

    /// Say a reply out loud in Japanese, and show the line under the English.
    fn aloud(&self, reply: &str) -> Result<()> {
        let Some(m) = self.mouth.as_ref().filter(|_| !reply.is_empty()) else { return Ok(()) };
        if let Some((text, how)) = self.mind.aloud(reply)? {
            m.say(sound::Line { text: text.clone(), how: how.into() });
            self.send(Out::Aloud(text));
        }
        Ok(())
    }

    fn on(tx: &Sender<Out>) -> impl FnMut(Ev) + use<> {
        let tx = tx.clone();
        move |e| {
            tx.send(Out::Ev(e)).ok();
        }
    }

    fn obey(&mut self, cmd: Cmd) -> Result<()> {
        match cmd {
            Cmd::Say(s) => {
                let r = self.mind.turn(&s, &mut Self::on(&self.tx))?;
                self.aloud(&r)?;
                self.mind.digest()?;
            }
            Cmd::CutOff => self.mind.cut_off()?,
            Cmd::Sleep => {
                self.mind.digest()?;
                self.nap()?;
            }
            Cmd::Answer(true) => {
                let r = self.mind.call(&mut Self::on(&self.tx))?;
                self.aloud(&r)?;
            }
            Cmd::Answer(false) => self.mind.declined()?,
            Cmd::Voice(on) => {
                if let Some(m) = &self.mouth {
                    m.hush();
                }
                self.mouth = self.mouth.take().filter(|_| on);
                let all = if on && self.mouth.is_none() {
                    "Start Amadeus again to turn her voice on."
                } else if on {
                    "Her voice is on."
                } else {
                    "Her voice is off."
                };
                self.send(Out::Note(all.into()));
            }
            Cmd::Paper(p) => {
                let text = critique::read(&p)?;
                let title = p.rsplit('/').next().unwrap_or(&p).to_string();
                let tx = self.tx.clone();
                let r = self.mind.critique(&title, &text, &mut |_| {
                    tx.send(Out::Ev(Ev::Stage("reading it properly"))).ok();
                })?;
                self.send(Out::Ev(Ev::Say(r.clone())));
                self.send(Out::Ev(Ev::Done(r)));
            }
            Cmd::Name(n) => {
                self.mind.store.set_meta("name", &n)?;
                self.send(Out::Note(format!("She'll call you {n}.")));
            }
            Cmd::Notebook => {
                let mut l = Vec::new();
                for v in self.mind.store.views()?.iter().filter(|v| v.replaced_by.is_none()) {
                    l.push(format!("{}: {}", v.topic, v.text));
                }
                for i in self.mind.store.items(60)?.iter().filter(|i| i.kind == "note").rev().take(5) {
                    let from = if i.source.is_empty() { String::new() } else { format!("\n   after reading {}", i.source) };
                    l.push(format!("\n{}, {}\n{}{from}", crate::mind::date(i.at), i.title, i.text));
                }
                self.send(Out::Note(l.join("\n")));
            }
            Cmd::Facts => {
                let all = self.mind.store.facts()?;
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
                self.send(Out::Note(if l.is_empty() { "She doesn't know anything about you yet.".into() } else { l.join("\n") }));
            }
        }
        Ok(())
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        let mut early = Vec::new();
        if let Err(e) = self.start(&rx, &mut early) {
            self.send(Out::Error(format!("{e:#}")));
        }
        self.settle();
        for cmd in early {
            if let Err(e) = self.obey(cmd) {
                self.send(Out::Error(format!("{e:#}")));
            }
            self.settle();
        }
        let mut last = Instant::now();
        let mut rang = false;
        loop {
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(cmd) => {
                    last = Instant::now();
                    if let Err(e) = self.obey(cmd) {
                        self.send(Out::Error(format!("{e:#}")));
                    }
                    self.settle();
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.mind.beat(false).ok();
                    let quiet = last.elapsed() > Duration::from_secs(12 * 60);
                    if self.o.calls && quiet && !rang && Mind::wants_to_call(&self.mind.store, self.mind.now()).unwrap_or(false) {
                        rang = true;
                        notify("Kurisu is calling", "Open Amadeus to answer.");
                        self.send(Out::Ring);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.mind.beat(true).ok();
    }
}

pub fn notify(title: &str, text: &str) {
    std::process::Command::new("notify-send").args(["-a", "Amadeus", title, text]).spawn().map(|mut c| c.wait().ok()).ok();
}

pub fn run(mind: Mind, facts: Facts, o: Options, ring: bool) -> Result<()> {
    let mut app = App::new(facts, mind.mood()?, mind.store.recent(40)?, mind.store.counts()?);
    app.thought = mind.store.last_thought()?.and_then(|s| serde_json::from_str(&s).ok());
    app.number = life::world_line(&mind.store, mind.line)?;
    app.stage = Some("waking up".into());
    app.booting = true;
    app.language = o.language.clone();
    app.ears = o.ears.clone();
    app.mouth = o.voice.clone().map(|v| Mouth::new(v, o.threads));
    if ring {
        app.ringing = Some(Instant::now());
    }
    let (tx, cmds) = channel();
    let (out, rx) = channel();
    let w = Worker { mind, o, tx: out.clone(), mouth: app.mouth.clone() };
    let worker = std::thread::spawn(move || w.run(cmds));
    let mut term = ratatui::init();
    crossterm::execute!(std::io::stdout(), event::EnableMouseCapture, event::EnableBracketedPaste).ok();
    let r = (|| -> Result<()> {
        loop {
            while let Ok(o) = rx.try_recv() {
                app.take(o);
            }
            app.tick();
            if app.ringing.is_some_and(|r| r.elapsed().as_secs_f64() > RING) {
                app.ringing = None;
                app.note("Missed call.");
                tx.send(Cmd::Answer(false)).ok();
            }
            term.draw(|f| app.draw(f))?;
            if event::poll(Duration::from_millis(33))? {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if k.code == KeyCode::F(2) {
                            app.listen(&tx, &out);
                        } else if !app.key(k.code, k.modifiers.contains(KeyModifiers::CONTROL), &tx) {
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
    if let Some(m) = &app.mouth {
        m.hush();
    }
    drop(tx);
    // Let her finish saving. A reply still being written is given up after a moment.
    let since = Instant::now();
    while !worker.is_finished() && since.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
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
        let facts = Facts { model: "test".into(), line: crate::persona::Line::Amadeus, checks: vec!["memory intact".into()] };
        App::new(facts, Mood::default(), vec![], (0, 3, 1))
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
    fn she_starts_one_reply_and_sends_another() {
        let mut a = app();
        let d = "Maybe you should have asked me";
        a.take(Out::Ev(Ev::Draft(d.into())));
        a.take(Out::Ev(Ev::Say("No.".into())));
        let mut seen = String::new();
        while !a.pending.is_empty() {
            a.press();
            seen = [seen, a.log.last().unwrap().1.clone()].into_iter().max_by_key(String::len).unwrap();
        }
        assert!(seen.starts_with("Maybe you should"), "{seen}");
        assert_eq!(a.log.last().unwrap().1, "No.", "only the real reply stays");
    }

    #[test]
    fn a_call_can_be_answered_or_declined() {
        for (k, want) in [(KeyCode::Enter, true), (KeyCode::Esc, false)] {
            let mut a = app();
            let (tx, rx) = channel();
            a.take(Out::Ring);
            assert!(screen(&mut a, 100, 30).contains("incoming call"));
            a.key(k, false, &tx);
            assert!(matches!(rx.try_recv(), Ok(Cmd::Answer(x)) if x == want) && a.ringing.is_none());
        }
    }

    #[test]
    fn it_boots_with_what_it_really_found() {
        let mut a = app();
        a.booting = true;
        a.born = Instant::now() - Duration::from_millis(3900);
        assert!(screen(&mut a, 100, 30).contains("memory intact"));
        let (tx, _rx) = channel();
        a.key(KeyCode::Char('x'), false, &tx);
        assert!(!a.booting && a.input.is_empty(), "a key skips it and isn't typed");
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
