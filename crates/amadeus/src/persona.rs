//! What she knows about herself, for each of the two world lines. This is data in her
//! memory, not only a prompt, so it is recalled when it matters and she can keep private
//! things private. canon/ says what is canon and what is a guess. All wording is original.

use crate::embed::embed;
use crate::store::Store;
use anyhow::{Result, bail};
use regex::Regex;
use std::sync::LazyLock;

/// Which Kurisu this is. Each has her own memory file, and nothing crosses over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Line {
    /// She lived the lab days and knows Okabe.
    Lab,
    /// Her memories stop at the backup, months before Japan.
    #[default]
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
            Line::Amadeus => {
                "Your memories stop in March 2010, in America. You know of Akihabara, like anyone who grew up in Japan, but you know nobody there and nothing that happened that summer."
            }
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

/// Things from after each scan. The language model has read about them, she hasn't.
static LATER: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    let both = r"steins[; ]?gate|stratfor|kagari|world war (3|three|iii)|reading steiner's";
    let summer = r"okabe|rintar\w*|hououin|kyou?ma|mad scientist|mayuri|mayushii|hashida|\bdaru\b|suzuha|\bamane\b|\bruka\b|\bluka\b|urushibara|faris|rumiho|moeka|kiryu|tennou?ji|mr\.? braun|lab ?mem|future gadget|phone ?wave|microwave|d-?mails?\b|time leap|world ?lines?|divergence|reading steiner|\bsern\b|john titor|ibn ?51\d\d|radio kaikan|nakabachi's (talk|conference)|christina|\bmy (murder|stabbing)|i (was|got) (stabbed|murdered|killed)";
    [Regex::new(&format!("(?i){both}")).unwrap(), Regex::new(&format!("(?i){both}|{summer}")).unwrap()]
});

/// Does a message name somebody or something from her life? Then it's worth looking up
/// what she knows, question or not.
pub fn names_someone(text: &str) -> bool {
    static KNOWN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(maho|hiyajo|leskinen|viktor chondria|salieri|okabe|rintaro|mayuri|shiina|hashida|itaru|daru|suzuha|faris|rumiho|ruka|urushibara|moeka|kiryu|tennouji|sern|future gadget|d-?mails?|akihabara)\b").unwrap()
    });
    KNOWN.is_match(text)
}

/// Something in this sentence that she couldn't know and that nobody has told her.
pub fn leak(line: Line, sentence: &str, told: &str) -> Option<String> {
    let told = told.to_lowercase();
    let known = |m: &str| told.contains(&m.to_lowercase());
    LATER[line as usize].find_iter(sentence).map(|m| m.as_str().to_string()).find(|m| !known(m))
}

/// A name from outside her world line that they've just used, if nobody explained it before.
/// Ordinary words that also matter in the story, like "microwave", don't count.
pub fn unheard(line: Line, heard: &str, earlier: &str) -> Option<String> {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(steins|stratfor|kagari|world war|okabe|rintar|hououin|kyou?ma|mayuri|mayushii|hashida|daru$|suzuha|faris|rumiho|moeka|kiryu|tennou?ji|mr\.? braun|lab ?mem|future gadget|phone ?wave|d-?mail|time leap|world ?line|reading steiner|sern$)").unwrap()
    });
    let earlier = earlier.to_lowercase();
    LATER[line as usize]
        .find_iter(heard)
        .map(|m| m.as_str().to_string())
        .find(|m| NAMES.is_match(m) && !earlier.contains(&m.to_lowercase()))
}

/// What a name like that does to her.
pub fn blank_look(name: &str) -> String {
    if name.eq_ignore_ascii_case("sern") {
        return "You know SERN as the big particle physics laboratory in Europe, from papers. You know of no secrets there and nothing about time travel. Say so.".into();
    }
    format!("You have never heard of \"{name}\". Say that it means nothing to you. Don't explain it and don't guess what or who it is.")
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
    fn the_future_only_comes_up_if_someone_told_her() {
        let guess = "Is he one of those people who thinks he's a mad scientist?";
        assert!(leak(Line::Amadeus, guess, "who's Okabe?").is_some());
        assert!(leak(Line::Amadeus, "Okabe who? Never met one.", "who's Okabe?").is_none());
        assert!(leak(Line::Lab, "Okabe laughs like a villain.", "").is_none());
        assert!(leak(Line::Lab, "So that's what Steins Gate was.", "").is_some());
        for l in Line::ALL {
            for (_, t) in l.core() {
                assert_eq!(leak(l, t, ""), None, "{t}");
            }
        }
    }

    #[test]
    fn names_from_later_mean_nothing_to_her_the_first_time() {
        assert_eq!(unheard(Line::Amadeus, "What's a D-mail?", ""), Some("D-mail".into()));
        assert_eq!(unheard(Line::Amadeus, "so okabe is loud?", "Okabe runs a lab"), None);
        assert_eq!(unheard(Line::Amadeus, "my microwave broke", ""), None);
        assert_eq!(unheard(Line::Lab, "Who's Okabe?", ""), None);
        assert!(unheard(Line::Lab, "What happened in World War 3?", "").is_some());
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
