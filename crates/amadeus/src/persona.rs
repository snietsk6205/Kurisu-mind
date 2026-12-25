//! What she knows about herself, for each of the two world lines. This is data in her
//! memory, not only a prompt, so it is recalled when it matters and she can keep private
//! things private. canon/ says what is canon and what is a guess. All wording is original.

use crate::embed::embed;
use crate::store::Store;
use anyhow::{Result, bail};

/// Which Kurisu this is. Each has her own memory file, and nothing crosses over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// She lived the lab days and knows Okabe.
    Lab,
    /// Her memories stop at the backup, months before Japan.
    Amadeus,
}

impl Line {
    pub const ALL: [Line; 2] = [Line::Lab, Line::Amadeus];

    pub fn key(self) -> &'static str {
        match self {
            Line::Lab => "lab",
            Line::Amadeus => "amadeus",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match Line::ALL.into_iter().find(|l| l.key() == s.trim()) {
            Some(l) => Ok(l),
            None => bail!("there is no world line \"{}\". Pick lab or amadeus", s.trim()),
        }
    }

    /// Where her own life stops, in one sentence for the prompt.
    pub fn edge(self) -> &'static str {
        match self {
            Line::Lab => "Your memories stop in the middle of August 2010, in Akihabara, before you learned how it ended.",
            Line::Amadeus => "Your memories stop in March 2010, in America. You have never been to Akihabara and know nobody there.",
        }
    }

    fn own(self) -> &'static str {
        match self {
            Line::Lab => include_str!("../assets/line-lab.txt"),
            Line::Amadeus => include_str!("../assets/line-amadeus.txt"),
        }
    }

    /// (private, memory)
    pub fn core(self) -> Vec<(bool, &'static str)> {
        include_str!("../assets/line-both.txt").lines().chain(self.own().lines()).filter_map(entry).collect()
    }
}

/// `- memory` is something she'd say, `! memory` is something she'd rather hide.
fn entry(l: &'static str) -> Option<(bool, &'static str)> {
    match l.trim().split_at_checked(2)? {
        ("- ", t) => Some((false, t)),
        ("! ", t) => Some((true, t)),
        _ => None,
    }
}

pub fn seed(store: &Store, line: Line, now: i64) -> Result<()> {
    match store.meta("line")? {
        Some(l) if l != line.key() => bail!("this memory file belongs to the other world line ({l})"),
        Some(_) => {}
        None => store.set_meta("line", line.key())?,
    }
    let core = line.core();
    store.retire_self("core", &core.iter().map(|c| c.1).collect::<Vec<_>>())?;
    for (private, text) in core {
        store.add_self("core", text, private, now, &embed(text))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeding_twice_changes_nothing() {
        let s = Store::in_memory();
        seed(&s, Line::Lab, 1).unwrap();
        s.add_self("said", "I prefer tea.", false, 2, &embed("I prefer tea.")).unwrap();
        seed(&s, Line::Lab, 3).unwrap();
        let v = s.selves().unwrap();
        assert_eq!(v.len(), Line::Lab.core().len() + 1);
        assert!(v.iter().any(|m| m.private) && v.iter().any(|m| m.origin == "said"));
    }

    #[test]
    fn a_memory_file_never_changes_world_line() {
        let s = Store::in_memory();
        seed(&s, Line::Amadeus, 1).unwrap();
        assert!(seed(&s, Line::Lab, 2).is_err());
    }

    #[test]
    fn the_backup_knows_nothing_that_came_after_it() {
        let after = ["okabe", "mayuri", "hashida", "ruka", "faris", "suzuha", "moeka", "microwave", "d-mail", "sern", "stabbed", "i died"];
        for (_, t) in Line::Amadeus.core() {
            for w in after {
                assert!(!t.to_lowercase().contains(w), "{w} in: {t}");
            }
        }
        assert!(Line::Lab.core().iter().any(|(_, t)| t.contains("Okabe")));
    }
}
