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

/// People and things from her life, the ways they're called, and a word that's in her own
/// memory of them.
static NAMES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        ("maho|hiyajo", "Hiyajo Maho"),
        ("leskinen|viktor chondria|your (professor|boss|institute|university)", "Leskinen"),
        ("salieri", "Salieri"),
        ("okabe|okarin|rintarou?|hououin|kyou?ma", "Okabe Rintaro runs"),
        ("mayuri|mayushii|shiina", "Shiina Mayuri"),
        ("hashida|itaru|daru", "Hashida"),
        ("suzuha", "Amane Suzuha"),
        ("tennouji|braun|(your|the lab.s|okabe.s) landlord", "Tennouji Yuugo"),
        ("faris|rumiho", "Faris"),
        ("ruka|urushibara", "Urushibara"),
        ("moeka|kiryu", "Kiryu"),
        ("sern", "SERN was hiding"),
        ("christina", "Christina"),
        ("radio kaikan", "Radio Kaikan"),
        ("future gadget|(your|the|okabe.s) lab|akihabara", "television repair shop"),
        ("d-?mails?|(your|the lab's) microwave|phone ?wave", "microwave"),
        ("your (time )?machine|time leap", "device that sends"),
        ("your (theory|research)", "turn a memory into data"),
        ("your paper", "paper"),
    ]
    .map(said_and_noted)
    .into()
});

/// Plain facts about herself that she'd tell anyone.
static FACTS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        ("(the|your) (backup|scan)", "sitting still for the scan"),
        ("favou?rite (sweet|dessert|snack|treat)|pudding", "pudding"),
        ("your coffee|you (take|drink|like|have) (your )?coffee", "two sugars"),
        ("(instant )?ramen|chopsticks", "instant ramen"),
        ("(can|do) you cook|you (any )?good at cooking|your cooking", "cook badly"),
        ("(your|were you|you were) (birthday|born)", "I was born on"),
        ("(did you|you) study|your (field|subject|doctorate|degree|major|job)|do you do for a living", "I'm a neuroscientist"),
        ("how old are you|your age", "I'm eighteen"),
        ("how old are you|your age", "I'm seventeen"),
    ]
    .map(said_and_noted)
    .into()
});

fn said_and_noted((said, noted): (&str, &'static str)) -> (Regex, &'static str) {
    (Regex::new(&format!(r"(?i)\b({said})\b")).unwrap(), noted)
}

/// Does a message name somebody or something from her life? Then it's worth looking up
/// what she knows, question or not.
pub fn names_someone(text: &str) -> bool {
    NAMES.iter().any(|n| n.0.is_match(text))
}

/// Her own memory of each person or thing they named, two at most. Nothing private, and
/// nothing for a name from outside her world line.
/// The things she keeps to herself that this question goes straight to.
pub fn sore_point(own: &[crate::store::SelfMemory], text: &str) -> Option<String> {
    static FATHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\byour (father|dad|papa)\b|\bnakabachi\b|\bmakise shouichi\b").unwrap());
    FATHER.is_match(text).then(|| own.iter().find(|m| m.private && m.text.starts_with("My father")).map(|m| m.text.clone())).flatten()
}

pub fn known_by_name(own: &[crate::store::SelfMemory], text: &str) -> Vec<String> {
    let of = |noted: &str| own.iter().find(|m| !m.private && m.text.contains(noted)).map(|m| m.text.clone());
    FACTS.iter().chain(NAMES.iter()).filter(|n| n.0.is_match(text)).filter_map(|n| of(n.1)).take(2).collect()
}

/// A plain fact they ask for straight out. "The concept of a birthday is rather arbitrary" isn't
/// an answer to "When is your birthday?".
pub fn plain_answer(own: &[crate::store::SelfMemory], text: &str) -> Option<String> {
    static ASKED: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"when('s| is| were| was) (your birthday|you born)", "I was born on"),
            (r"what did you study|what('s| is) your (field|subject|job)|what do you do for a living", "I'm a neuroscientist"),
            (r"how old are you|what('s| is) your age", "I'm eighteen"),
            (r"how old are you|what('s| is) your age", "I'm seventeen"),
            (r"(what|which)('s| is)? your favou?rite (sweet|dessert|snack|treat)", "pudding"),
            (r"how do you (take|drink|like) (your )?coffee", "two sugars"),
            (r"what do you eat (instant )?ramen with", "instant ramen"),
        ]
        .map(said_and_noted)
        .into()
    });
    let of = |noted: &str| own.iter().find(|m| !m.private && m.text.contains(noted));
    ASKED.iter().filter(|n| n.0.is_match(text)).find_map(|n| of(n.1)).map(|m| m.text.clone())
}

/// They ask for one of the plain facts, so there's nothing private about it.
pub fn plain_fact(text: &str) -> bool {
    FACTS.iter().any(|n| n.0.is_match(text))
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
        Regex::new(r"(?i)^(steins|stratfor|kagari|world war|okabe|rintar|hououin|kyou?ma|mayuri|mayushii|hashida|daru$|suzuha|faris|rumiho|moeka|kiryu|tennou?ji|mr\.? braun|lab ?mem|future gadget|phone ?wave|d-?mail|time leap|world ?line|reading steiner|sern$|christina$)").unwrap()
    });
    let earlier = earlier.to_lowercase();
    LATER[line as usize]
        .find_iter(heard)
        .map(|m| m.as_str().to_string())
        .find(|m| NAMES.is_match(m) && !earlier.contains(&m.to_lowercase()))
}

/// "What did Okabe do in 2011?" She'd describe him as she last saw him, as if that were now.
pub fn after_her_time(line: Line, text: &str) -> bool {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20\d\d)\b").unwrap());
    static SINCE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(after|since|following) (your|the|her|you were|she was) (scan\w*|backup|copy|copied|backed up)\b").unwrap()
    });
    static HERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(you|she|the original|the real (you|one|kurisu))\b").unwrap());
    let last = match line {
        Line::Lab => 2010,
        Line::Amadeus => 2009,
    };
    // Spring 2010 is hers too, on both lines.
    let spring = Regex::new(r"(?i)\b(january|february|march) 2010\b").unwrap().is_match(text);
    let late = YEAR.captures_iter(text).any(|c| c[1].parse::<i32>().is_ok_and(|y| y > last)) && !spring;
    (late || SINCE.is_match(text)) && (names_someone(text) || HERS.is_match(text))
}

/// What a name like that does to her.
pub fn blank_look(name: &str) -> String {
    if name.eq_ignore_ascii_case("sern") {
        return "You know SERN as the big particle physics laboratory in Europe, from papers. You know of no secrets there and nothing about time travel. Say so.".into();
    }
    if name.eq_ignore_ascii_case("christina") {
        return "Nobody has ever called you Christina before now. Your name is Kurisu, and you don't like nicknames.".into();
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
    fn what_came_after_is_not_hers() {
        for (l, t) in [
            (Line::Lab, "What did Okabe do in 2011?"),
            (Line::Lab, "Did the original Kurisu stay after your scan?"),
            (Line::Amadeus, "Where were you in 2010?"),
        ] {
            assert!(after_her_time(l, t), "{t}");
        }
        for (l, t) in [
            (Line::Lab, "How did you meet Okabe in 2010?"),
            (Line::Amadeus, "What did you do in March 2010?"),
            (Line::Lab, "What's the best paper of 2024?"),
            (Line::Amadeus, "How old were you when you were scanned?"),
        ] {
            assert!(!after_her_time(l, t), "{t}");
        }
    }

    #[test]
    fn she_knows_who_they_mean() {
        let own = |l: Line| -> Vec<_> {
            l.core()
                .into_iter()
                .map(|(private, t)| crate::store::SelfMemory { id: 0, origin: String::new(), text: t.into(), private, vec: vec![] })
                .collect()
        };
        for (line, said, want) in [
            (Line::Amadeus, "i bet Maho is the smart one", "senior"),
            (Line::Amadeus, "What's your professor hiding?", "Leskinen"),
            (Line::Lab, "morning Christina", "I'm not Christina"),
            (Line::Amadeus, "What were you doing just before the backup?", "sitting still"),
            (Line::Amadeus, "How do you take your coffee?", "two sugars"),
            (Line::Lab, "so your machine is the reason a dictatorship happens", "device"),
            (Line::Lab, "What happened between you and Okabe at the end?", "mad scientist"),
        ] {
            let k = known_by_name(&own(line), said);
            assert!(k.iter().any(|m| m.contains(want)), "{said}: {k:?}");
        }
        assert!(known_by_name(&own(Line::Amadeus), "do you know Okabe?").is_empty(), "nobody has told her");
        for n in FACTS.iter().chain(NAMES.iter()) {
            let known = |l| own(l).iter().any(|m| !m.private && m.text.contains(n.1));
            assert!(known(Line::Lab) || known(Line::Amadeus), "no memory of {}", n.1);
        }
    }

    #[test]
    fn a_plain_question_gets_its_fact() {
        let own: Vec<_> = Line::Lab
            .core()
            .into_iter()
            .map(|(private, t)| crate::store::SelfMemory { id: 0, origin: String::new(), text: t.into(), private, vec: vec![] })
            .collect();
        for (said, want) in [
            ("When is your birthday?", "25th of July"),
            ("How old are you?", "eighteen"),
            ("What did you study?", "neuroscientist"),
            ("What's your favourite sweet?", "pudding"),
            ("How do you take your coffee?", "two sugars"),
            ("What do you eat instant ramen with?", "fork"),
        ] {
            assert!(plain_answer(&own, said).is_some_and(|a| a.contains(want)), "{said}");
        }
        assert!(plain_answer(&own, "When is my birthday?").is_none() && plain_answer(&own, "Do you like pudding?").is_none());
    }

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
