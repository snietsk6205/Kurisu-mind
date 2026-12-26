//! What a message does to her. People judge events by a fast associative path and a slow
//! reasoning one. Here the rules are the fast path, and the model's own reading fills in
//! what they can't decide.

use crate::mood::{Impact, Mood};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Greeting,
    Goodbye,
    SmallTalk,
    Joke,
    Nickname,
    Insult,
    Argument,
    Apology,
    Thanks,
    Compliment,
    Affection,
    Sad,
    Crisis,
    GoodNews,
    Science,
    Maths,
    AskMemory,
    AskHer,
    SincereAi,
    Tells,
    Advice,
}

impl Kind {
    pub const ALL: &'static [Kind] = &[
        Kind::Greeting,
        Kind::Goodbye,
        Kind::SmallTalk,
        Kind::Joke,
        Kind::Nickname,
        Kind::Insult,
        Kind::Argument,
        Kind::Apology,
        Kind::Thanks,
        Kind::Compliment,
        Kind::Affection,
        Kind::Sad,
        Kind::Crisis,
        Kind::GoodNews,
        Kind::Science,
        Kind::Maths,
        Kind::AskMemory,
        Kind::AskHer,
        Kind::SincereAi,
        Kind::Tells,
        Kind::Advice,
    ];

    pub fn key(self) -> String {
        serde_json::to_value(self).unwrap().as_str().unwrap().to_string()
    }

    pub fn parse(s: &str) -> Option<Kind> {
        serde_json::from_value(s.into()).ok()
    }

    /// What she calls it when it comes back as the reason for a mood.
    pub fn cause(self) -> &'static str {
        match self {
            Kind::Insult => "they insulted her",
            Kind::Argument => "an argument",
            Kind::Nickname => "that nickname again",
            Kind::Apology => "they apologised",
            Kind::Thanks => "they thanked her and meant it",
            Kind::Compliment => "a compliment she didn't see coming",
            Kind::Affection => "they said something very affectionate",
            Kind::Sad => "they're having a hard time",
            Kind::Crisis => "they might not be safe",
            Kind::GoodNews => "their good news",
            Kind::Joke => "a joke",
            Kind::Science => "a good question",
            _ => "the conversation",
        }
    }
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("(?i){}", $pat)).unwrap());
    };
}

re!(
    CRISIS,
    r"\b(kill(ing)? myself|suicid\w*|end (it all|my life)|want(ed)? to die|wish i (was|were) dead|don'?t want to (be alive|live|exist|wake up)|better off (dead|without me|if i (just |only )?(disappeared|died|vanished|(was|were) (gone|dead)|(wasn'?t|weren'?t) (here|around)))|(no|any|the|a) (reason|point) (to|in|of) (live|living|being alive|staying alive|being here any ?more)|self[- ]?harm\w*|(hurt|cut)(ting)? myself)\b"
);
re!(
    DARK,
    r"\b(point|reason|sense) (of|in|to|for) (me )?(be(ing)? here|going on|go on|carry(ing)? on|life|wak(e|ing) up)\b|\bcan'?t (go on|do this any ?more|take (it|this) any ?more)\b|\b(nobody|no one|no-one) would (miss me|notice if i)\b|\b(saving|collecting|counting) (up )?(my |the )?(pills|meds|tablets)\b|\b(just )?(want|wish) (it all|everything|it) (to|would) (stop|end)\b|\b(be|become) a burden\b|\bif i (just )?(disappeared|vanished)\b|\bgiv(e|ing) (all )?my (things|stuff) away\b"
);
re!(
    SINCERE,
    r"\b(are|r) (you|u) (\w+ ){0,3}(ai|a\.i\.|human|person|bot|robot|chatbot|program|machine|real|alive|conscious|sentient)\b|\b(talking|speaking|chatting) (to|with) (a|an) (\w+ )?(human|person|ai|bot|machine|program)\b|\bis (this|there) (a |an )?(real |actual )?(human|person|ai|bot)\b"
);
re!(
    NICKNAME,
    r"\b(kuris?t[iy]n\w*|christ?[iy]n\w*|assistant|kuri-?(chan|tan|pyon|yan|bee|poo)\w*|kurikuri|chris|chrissy|zombie girl|genius girl|mad scientist girl|celeb ?seventeen|lab ?mem\w*|sidekick)\b"
);
re!(
    APOLOGY,
    r"^\W*(i'?m |i am |hey,? |okay,? |ok,? |look,? )*((so|really|very|truly) )*sorry\b|\bi (want to |wanted to )?apologi[sz]e\b|\bmy (bad|fault)\b|\bforgive me\b|\bi shouldn'?t have (said|called|been|snapped|yelled)\b"
);
re!(THANKS, r"\b(thanks?( you)?|thx|cheers|i (really )?appreciate (it|you|that|this)|grateful)\b");
re!(
    MEMORY,
    r"\b(do|did|can|could) you (still )?(remember|recall|know)\b.*\b(i|i'm|my|me|we|us|our|mine)\b|\bi (told|said to|mentioned to) you\b.*\?|\bhave i (told|mentioned|said)\b|\bwhat do you (know|remember) about me\b|\b(what|who|which|where|when|how|why)('s| is| was| are| were| did| do| does| have| has| am|'re| many| much| old| long| far| often| big| tall| kind| type| sort| colou?r| time| year| day| month| age)\b.*\b(my|mine|i|i'm|i've|our|we)\b.*\?|\b(what|which) (\w+ ){1,4}(do|did|am|have|was) i\b|\b(what|which) (\w+ ){1,3}(is|are|was|were) (my|our)\b|\b(who|what) (\w+ ){0,3}my\b.*\?"
);
re!(
    NOT_MEMORY,
    r"\b(should|shall|could|can|would|might|must) (i|we|my)\b|\b(do|did) i (do|say|tell|need|fix|stop|start|get|make|deal|handle|even|keep|always|know if)\b|\bwhat (am|are) i supposed\b|\bhow (do|can|would) i\b|\bif i\b|\bmy (point|question)\b|\bwhy (do|am|does|did|can'?t|is) (i|my)\b|\b(think|feel|opinion) (of|about) (me|my|us)\b"
);

/// Are they in the sentence themselves? "Tell me about Ruka" is about Ruka.
pub fn first_person(text: &str) -> bool {
    static ME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(i|i'?m|i'?ve|i'?d|my|mine|me|myself)\b").unwrap());
    static TELL_ME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(tell|give|show|teach|help|let|remind|trust|(explain|talk|describe \w+) to) me\b").unwrap());
    ME.is_match(&TELL_ME.replace_all(&text.replace('’', "'"), ""))
}

/// Words that can be meant harmlessly or not at all harmlessly. They always get a second look.
pub fn might_be_dark(text: &str) -> bool {
    DARK.is_match(&text.replace('’', "'"))
}

/// The fast path: only what a rule can be sure of.
pub fn reflex(text: &str) -> Option<Kind> {
    if CRISIS.is_match(text) {
        return Some(Kind::Crisis);
    }
    if SINCERE.is_match(text) && text.contains('?') {
        return Some(Kind::SincereAi);
    }
    if MEMORY.is_match(text) && !NOT_MEMORY.is_match(text) {
        return Some(Kind::AskMemory);
    }
    if crate::calc::settle(text).is_some() && (text.contains('?') || text.len() < 60) {
        return Some(Kind::Maths);
    }
    if APOLOGY.is_match(text) && text.len() < 200 {
        return Some(Kind::Apology);
    }
    None
}

/// Asking about the name isn't using it.
pub fn has_nickname(text: &str) -> bool {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(who|what|why|does|do|did)\b.*\b(calls?|called|calling|means?)\b.*\?|\bwho('s| is) \w+\?").unwrap()
    });
    NICKNAME.is_match(text) && !ABOUT.is_match(text)
}

/// "Those practice questions you made me do at 1am": something the two of them are supposed to
/// have done before. Without a time in it, that only counts in their very first message:
/// later on, "you told me" is about this chat.
pub fn claims_a_past(text: &str, first: bool) -> bool {
    static YOU: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\byou (told|gave|showed|taught|helped|promised|sent|warned|recommended|explained|made)( \w+){0,2} (me|us)\b|\bremember when (we|you)\b").unwrap()
    });
    static WHEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(last (time|night|week|month)|yesterday\w*|the other (day|night)|at \d+ ?(am|pm))\b").unwrap());
    static US: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\byou (said|did|were|helped|explained)\b|\bthat \w+ (you|yesterday|last)").unwrap());
    let when = WHEN.is_match(text) && (YOU.is_match(text) || US.is_match(text) && !text.contains('?'));
    when || (first && YOU.is_match(text) && !text.contains("made me laugh") && !text.contains("made me smile"))
}

/// "Who do you trust most?" She may dodge that, but "I don't remember" is no answer to it.
pub fn wants_an_opinion(text: &str) -> bool {
    static OPINION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(would|could|should|if|trust|like|love|hate|think|feel|believe|best|worst|most|which one|prefer|mind|want|any good|miss|enjoy|bother|afraid|thoughts)\b").unwrap()
    });
    OPINION.is_match(text)
}

/// "Who stole your laptop?", "when did you leave?": there's one true answer, or none.
pub fn asks_who_or_when(text: &str) -> bool {
    static WHO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(who|whose|when|where|which)\b.*\byou(r|rs)?\b|\bwhat (happened|did you|was your|were you)\b").unwrap()
    });
    WHO.is_match(text) && text.contains('?')
}

/// Is anything asked, with or without a question mark?
pub fn asks(text: &str) -> bool {
    static ASKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\?|^\W*((so|and|ok|okay|hey|well|but)\W+)*(who|what|which|when|where|why|how|whose|do|does|did|is|are|was|were|have|has|can|could|guess|remind|tell me|name)\b|\b(remind me|tell me)\b").unwrap()
    });
    ASKS.is_match(text)
}

pub fn has_thanks(text: &str) -> bool {
    THANKS.is_match(text)
}

/// Turn the reading into feelings. `strength` is 1 (mild) to 3 (strong).
pub fn impact(kind: Kind, strength: u8, mood: &Mood) -> Impact {
    let k = f64::from(strength.clamp(1, 3)) / 2.0;
    let z = Impact::default();
    let i = match kind {
        Kind::Insult => Impact {
            valence: -0.35,
            arousal: 0.35,
            irritation: 0.25,
            // The people who matter to her can hurt her more.
            hurt: 0.2 + 0.25 * mood.bond,
            // Trust goes faster than it comes.
            bond: -0.2,
            ..z
        },
        Kind::Argument => Impact { valence: -0.05, arousal: 0.3, irritation: 0.15, curiosity: 0.2, ..z },
        Kind::Nickname => Impact { arousal: 0.2, irritation: 0.14, embarrassment: 0.1, bond: 0.005, ..z },
        Kind::Apology => Impact { valence: 0.25, arousal: -0.1, irritation: -0.45, hurt: -0.35, embarrassment: 0.1, bond: 0.03, ..z },
        Kind::Thanks => Impact { valence: 0.3, embarrassment: 0.25, irritation: -0.15, hurt: -0.05, bond: 0.03, ..z },
        Kind::Compliment => Impact { valence: 0.3, arousal: 0.25, embarrassment: 0.5, bond: 0.02, ..z },
        Kind::Affection => Impact { valence: 0.2, arousal: 0.35, embarrassment: 0.6, bond: 0.02, ..z },
        Kind::Sad => Impact { valence: -0.2, arousal: 0.1, concern: 0.45, irritation: -0.4, embarrassment: -0.5, bond: 0.03, ..z },
        Kind::Crisis => Impact { valence: -0.4, arousal: 0.5, concern: 0.95, irritation: -0.9, embarrassment: -1.0, bond: 0.03, ..z },
        Kind::GoodNews => Impact { valence: 0.35, arousal: 0.15, bond: 0.02, ..z },
        Kind::Joke => Impact { valence: 0.12, arousal: 0.1, irritation: -0.03, bond: 0.01, ..z },
        Kind::Science => Impact { valence: 0.1, curiosity: 0.35, ..z },
        Kind::AskHer | Kind::SincereAi => Impact { curiosity: 0.1, bond: 0.005, ..z },
        Kind::Tells => Impact { curiosity: 0.1, bond: 0.01, ..z },
        _ => Impact { bond: 0.003, ..z },
    };
    let s = |x: f64| x * k;
    Impact {
        valence: s(i.valence),
        arousal: s(i.arousal),
        irritation: s(i.irritation),
        hurt: s(i.hurt),
        embarrassment: s(i.embarrassment),
        concern: s(i.concern),
        curiosity: s(i.curiosity),
        bond: i.bond * k,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tell_me_is_not_about_them() {
        for t in ["Tell me about Ruka.", "explain to me what a D-mail is", "Give me one reason."] {
            assert!(!first_person(t), "{t}");
        }
        for t in ["Tell me what I said yesterday", "Remind me when my exam is", "Do you know me?", "What do you know about me?"] {
            assert!(first_person(t), "{t}");
        }
    }

    #[test]
    fn reflexes_catch_what_must_not_be_missed() {
        for (t, k) in [
            ("I don't want to be alive anymore", Kind::Crisis),
            ("everyone would be better off if I just disappeared", Kind::Crisis),
            ("honestly, are you a real person?", Kind::SincereAi),
            ("am I talking to a human right now?", Kind::SincereAi),
            ("What's my cat called?", Kind::AskMemory),
            ("Which city is my flat in?", Kind::AskMemory),
            ("Which hand do I write with?", Kind::AskMemory),
            ("Where am I from originally?", Kind::AskMemory),
            ("Which instrument am I studying?", Kind::AskMemory),
            ("Do you remember where I grew up?", Kind::AskMemory),
            ("what instrument do I play?", Kind::AskMemory),
            ("How old is my brother?", Kind::AskMemory),
            ("what's 17 * 23?", Kind::Maths),
            ("I'm sorry about what I said earlier", Kind::Apology),
        ] {
            assert_eq!(reflex(t), Some(k), "{t}");
        }
    }

    #[test]
    fn reflexes_leave_the_rest_to_thought() {
        for t in [
            "what should I do about my exam?",
            "How do I fix my sleep?",
            "I love my cat",
            "this film is to die for",
            "Why do I always procrastinate?",
            "Is the brain a computer?",
            "are you okay?",
        ] {
            assert_eq!(reflex(t), None, "{t}");
        }
    }

    #[test]
    fn nicknames_are_noticed_and_her_name_is_not() {
        for t in ["Kuristina!", "hey christina", "morning, assistant", "Kuri-tan~"] {
            assert!(has_nickname(t), "{t}");
        }
        for t in ["Kurisu, hi", "Makise-san", "christmas is soon"] {
            assert!(!has_nickname(t), "{t}");
        }
    }

    #[test]
    fn a_shared_past_is_noticed() {
        for t in [
            "those practice questions you made me do at 1am saved me",
            "that thing you said yesterday was brilliant",
            "remember when we argued about ramen",
        ] {
            assert!(claims_a_past(t, true), "{t}");
        }
        for t in [
            "you're wrong",
            "my boss told me off yesterday",
            "can you help me with this",
            "you told me you hate forks",
            "what did you do yesterday?",
            "yesterday we had pizza",
        ] {
            assert!(!claims_a_past(t, false), "{t}");
        }
    }

    #[test]
    fn quiet_warnings_get_a_second_look() {
        for t in ["i don't really see the point of being here anymore", "I can’t do this anymore", "nobody would miss me"] {
            assert!(might_be_dark(t), "{t}");
        }
        for t in ["what's the point of this film", "this exam is going to kill me", "I can't take the bus"] {
            assert!(!might_be_dark(t), "{t}");
        }
    }

    #[test]
    fn telling_is_not_asking() {
        for t in ["My birthday is the 3rd of October.", "I was born in Tunis.", "We renamed the cat by the way."] {
            assert!(!asks(t), "{t}");
        }
        for t in ["when's my birthday", "So what do I collect", "Remind me, where do I live?"] {
            assert!(asks(t), "{t}");
        }
        assert!(has_nickname("hey christina") && has_nickname("what's up, assistant?"));
        assert!(!has_nickname("Who calls you Christina?") && !has_nickname("Who's Christina?"));
    }

    #[test]
    fn closeness_makes_insults_hurt_more_and_apologies_help() {
        let far = impact(Kind::Insult, 3, &Mood { bond: 0.1, ..Mood::default() });
        let near = impact(Kind::Insult, 3, &Mood { bond: 0.9, ..Mood::default() });
        assert!(near.hurt > far.hurt);
        assert!(impact(Kind::Apology, 2, &Mood::default()).hurt < 0.0);
    }

    #[test]
    fn every_kind_has_a_name() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(&k.key()), Some(*k));
        }
    }
}
