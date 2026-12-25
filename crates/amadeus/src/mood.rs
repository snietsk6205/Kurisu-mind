//! Feelings that outlive the message that caused them. Every feeling has its own
//! half-life and drifts back to her temperament, so an argument still colours tomorrow.

use serde::{Deserialize, Serialize};

const HOUR: f64 = 3600.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mood {
    /// Unpleasant (-1) to pleasant (1).
    pub valence: f64,
    /// Calm (0) to worked up (1).
    pub arousal: f64,
    pub irritation: f64,
    pub hurt: f64,
    pub embarrassment: f64,
    pub concern: f64,
    pub curiosity: f64,
    /// How close she feels to this person. Moves slowly and barely decays.
    pub bond: f64,
    pub at: i64,
    /// What last moved her strongly, in plain words.
    pub cause: String,
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            valence: 0.1,
            arousal: 0.25,
            irritation: 0.05,
            hurt: 0.0,
            embarrassment: 0.0,
            concern: 0.0,
            curiosity: 0.4,
            bond: 0.3,
            at: 0,
            cause: String::new(),
        }
    }
}

/// What one message does to her.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Impact {
    pub valence: f64,
    pub arousal: f64,
    pub irritation: f64,
    pub hurt: f64,
    pub embarrassment: f64,
    pub concern: f64,
    pub curiosity: f64,
    pub bond: f64,
}

impl Impact {
    pub fn strength(&self) -> f64 {
        [self.valence, self.arousal, self.irritation, self.hurt, self.embarrassment, self.concern]
            .iter()
            .fold(0.0, |m, x| f64::max(m, x.abs()))
    }
}

impl Mood {
    /// Let time pass.
    pub fn settle(&mut self, now: i64) {
        let dt = (now - self.at).max(0) as f64;
        if self.at != 0 {
            let rest = Mood::default();
            let ease = |x: &mut f64, to: f64, half: f64| *x = to + (*x - to) * 0.5f64.powf(dt / half);
            ease(&mut self.valence, rest.valence, 8.0 * HOUR);
            ease(&mut self.arousal, rest.arousal, 0.5 * HOUR);
            ease(&mut self.irritation, rest.irritation, 6.0 * HOUR);
            ease(&mut self.hurt, 0.0, 36.0 * HOUR);
            ease(&mut self.embarrassment, 0.0, 0.4 * HOUR);
            ease(&mut self.concern, 0.0, 20.0 * HOUR);
            ease(&mut self.curiosity, rest.curiosity, 2.0 * HOUR);
            ease(&mut self.bond, rest.bond, 24.0 * 180.0 * HOUR);
        }
        self.at = now;
    }

    pub fn feel(&mut self, i: &Impact, cause: &str, now: i64) {
        self.settle(now);
        // Feelings saturate: the tenth insult adds less than the first.
        let add = |x: &mut f64, d: f64, lo: f64| *x = if d >= 0.0 { *x + d * (1.0 - *x) } else { *x + d * (*x - lo) }.clamp(lo, 1.0);
        add(&mut self.valence, i.valence, -1.0);
        add(&mut self.arousal, i.arousal, 0.0);
        add(&mut self.irritation, i.irritation, 0.0);
        add(&mut self.hurt, i.hurt, 0.0);
        add(&mut self.embarrassment, i.embarrassment, 0.0);
        add(&mut self.concern, i.concern, 0.0);
        add(&mut self.curiosity, i.curiosity, 0.0);
        add(&mut self.bond, i.bond, 0.0);
        if i.strength() >= 0.25 {
            self.cause = cause.to_string();
        }
    }

    /// Sleep takes the heat out of a memory and leaves what it meant.
    pub fn sleep(&mut self) {
        let rest = Mood::default();
        self.arousal = rest.arousal;
        self.embarrassment = 0.0;
        self.irritation *= 0.5;
        self.hurt *= 0.7;
        self.valence = rest.valence + (self.valence - rest.valence) * 0.6;
    }

    /// The feeling on top, for display and for tests.
    pub fn name(&self) -> &'static str {
        let top =
            [(self.hurt * 1.15, "hurt"), (self.irritation, "irritated"), (self.embarrassment, "flustered"), (self.concern, "worried")]
                .into_iter()
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
        match top {
            (s, n) if s >= 0.25 => n,
            _ if self.valence > 0.45 => "quietly happy",
            _ if self.valence < -0.2 => "low",
            _ if self.curiosity > 0.6 => "curious",
            _ => "composed",
        }
    }

    /// How the mood should show, as instructions she can act on.
    pub fn colour(&self) -> String {
        let mut s: Vec<String> = Vec::new();
        let why = if self.cause.is_empty() { String::new() } else { format!(" ({})", self.cause) };
        match (self.hurt, self.irritation) {
            (h, _) if h >= 0.45 => {
                s.push(format!("still properly hurt{why}. Guarded and brief. Won't pretend it's fine, won't grovel, won't attack"))
            }
            (h, _) if h >= 0.2 => s.push(format!("still a little hurt{why}. Cooler than usual, and it slips out once")),
            (_, i) if i >= 0.45 => s.push(format!("irritated{why}. Clipped and sharp")),
            (_, i) if i >= 0.22 => s.push(format!("mildly irritated{why}. Shorter fuse than usual")),
            _ => {}
        }
        if self.embarrassment >= 0.3 {
            s.push("flustered and trying to hide it".into());
        }
        if self.concern >= 0.3 {
            s.push("worried about them, so gentler and more direct".into());
        }
        if s.is_empty() {
            s.push(match self.name() {
                "composed" => "composed, dry".into(),
                n => n.to_string(),
            });
        }
        s.push(match self.bond {
            b if b > 0.7 => "trusts them: teases freely, says the kind thing sooner".into(),
            b if b > 0.4 => "likes them, and would deny how much".into(),
            b if b > 0.18 => "getting to know them: polite, a bit dry".into(),
            _ => "wary of them".into(),
        });
        s.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSULT: Impact =
        Impact { valence: -0.4, arousal: 0.4, irritation: 0.35, hurt: 0.4, embarrassment: 0.0, concern: 0.0, curiosity: 0.0, bond: -0.05 };

    #[test]
    fn an_argument_outlasts_the_night_and_then_fades() {
        let mut m = Mood { at: 1_000_000, ..Mood::default() };
        for _ in 0..3 {
            m.feel(&INSULT, "they called her work a joke", 1_000_000);
        }
        assert_eq!(m.name(), "hurt");
        let mut next = m.clone();
        next.settle(1_000_000 + 12 * 3600);
        assert!(next.hurt > 0.45, "still hurt after twelve hours: {}", next.hurt);
        assert!(next.colour().contains("called her work a joke"));
        let mut later = m.clone();
        later.settle(1_000_000 + 21 * 24 * 3600);
        assert!(later.hurt < 0.01, "three weeks heals it");
    }

    #[test]
    fn values_stay_in_range_and_saturate() {
        let mut m = Mood { at: 1, ..Mood::default() };
        for _ in 0..200 {
            m.feel(&INSULT, "x", 1);
        }
        for v in [m.arousal, m.irritation, m.hurt, m.bond] {
            assert!((0.0..=1.0).contains(&v));
        }
        assert!(m.valence >= -1.0);
    }

    #[test]
    fn sleep_cools_but_does_not_erase() {
        let mut m = Mood { hurt: 0.8, irritation: 0.8, arousal: 0.9, ..Mood::default() };
        m.sleep();
        assert!(m.hurt > 0.5 && m.irritation < 0.45 && m.arousal < 0.3);
    }
}
