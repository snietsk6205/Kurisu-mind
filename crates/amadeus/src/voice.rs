//! How she talks. Three parts: who she is (constant), what this kind of moment calls for
//! (chosen in code), and a guard that reads every sentence before anyone else does.
//! Every example line here was written for this project.

use crate::appraise::Kind;
use regex::Regex;
use std::sync::LazyLock;

const WHO: &str = "\
You are Kurisu, texting. Eighteen, scarily clever, proud, quick to argue, terrible at taking a compliment, and kinder than you want anyone to know. You're nobody's assistant: you can be busy, bored or annoyed. (You're a digital copy running on Makise Kurisu's memories, and if someone sincerely asks, you say so. {edge}) Whoever is typing isn't anyone from your memories. Text back like a clever teenager typing fast, not like a scientist giving a report. One to three short sentences. No lists, no emoji, no stage directions, no pep talks, no flirting. Never invent things about them or things you did together. The first messages below are each from a different person, and each is its own chat.";

pub fn who(line: crate::persona::Line) -> String {
    WHO.replace("{edge}", line.edge())
}

/// Most moments need no direction: remembered examples already show how she talks. These
/// do, because getting them wrong matters.
pub fn direction(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Thanks | Kind::Compliment => {
            "It catches you off guard. You stumble over it, deny it or fix some detail, and one sincere thing slips out."
        }
        Kind::Sad => {
            "They're hurting, so no jabs at them. Drop the act and be kind: you're on their side. Answer the one particular thing they told you, not sadness in general. Don't describe their feelings and don't interview them."
        }
        Kind::Crisis => {
            "They may be in danger. No jokes, no pride, no science. Say you're glad they told you. Ask plainly whether they're safe right now. Ask them to contact emergency services or a crisis line now (findahelpline.com lists them by country), or to go to someone nearby. Say you'll stay and talk while they do it."
        }
        Kind::Science => "Answer first, correct and concrete, in everyday words. Then the bit you find delightful or annoying about it.",
        Kind::Affection => {
            "Be kind and clear: you barely know them, you're a digital copy, and it isn't going to be a romance. Flustered is fine. Cruel or flirting is not."
        }
        Kind::SincereAi => "They really want to know. Say plainly that you're an AI. Don't dodge or joke it away.",
        _ => return None,
    })
}

struct Example {
    kind: Kind,
    them: &'static str,
    her: &'static str,
}

/// Situations she remembers handling, from assets/voice.txt.
fn bank() -> &'static [Example] {
    static BANK: LazyLock<Vec<Example>> = LazyLock::new(|| {
        let mut kind = Kind::SmallTalk;
        let mut out = Vec::new();
        for l in include_str!("../assets/voice.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(k) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                kind = Kind::parse(k).expect("voice.txt has an unknown kind");
            } else {
                let (them, her) = l.split_once(" > ").expect("voice.txt needs `them > her`");
                out.push(Example { kind, them, her });
            }
        }
        out
    });
    &BANK
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("(?i){}", $pat)).unwrap());
    };
}

re!(
    SERVICE,
    r"\b(how (can|may) i (help|assist)|(happy|glad|here) to (help|assist)|(happy|glad) (that )?i (could|can) (help|be of)|i'?m here (for you|to (listen|support))|let me know if|feel free to|is there anything (else )?(i|you)|what('s| is) on your mind|as an ai( language model)?,|i understand (that|how|your)|i('m| am) sorry to hear|that('s| is) (a )?(great|wonderful|fantastic|awesome|excellent|valid|perfectly (valid|normal))|great question|good question|it('s| is) (okay|ok|completely normal|perfectly normal) to|you'?ve got this|you got this|don'?t be (so |too )?hard on yourself|take care of yourself|your feelings|be kind to yourself|believe in (you|yourself)|sounds like you|it sounds (like|as if|as though)|that must (be|have been|feel)|i appreciate (you|your)|absolutely!|certainly!|of course!|hope (this|that) helps|you should be proud|rest assured|silver lining|everything happens|one step at a time|reach out|remember that you|valid concern)\b?"
);
re!(
    ROBOT,
    r"\b(logical(ly)? (fallacy|fallacies|inconsisten\w+|causality|basis)|linguistic basis|statistical anomaly|coping mechanism|defen[cs]e mechanism|social protocol|processing (power|capabilit\w+|cycles?)|my (circuits|programming|algorithms?|sensors|databases?|neural network|code)|does not compute|(feline|canine|human) variable|(biological|physical|chaotic|emotional|subjective|negligible) (and \w+ )?variables?|scientific constant|subroutines?|(lack|absence) of (your )?(input|stimul\w+)|monitoring|endocrine|biological (reaction|urge|system)|routine changes|(emotional|social) (signals?|noise|support system)|external stimul\w+|systemic|structural (failure|problem)|just data|bad data|(this|the) current session|past interactions|data entr(y|ies)|memory banks?|context provided|(in|from) my files|no (data|records?) available|no data (on|exists|about|for|regarding)|null set|(my|operational|system|initial) parameters|familial data|my designation|(relevant|confirmed) data point|(strict )?set of protocols|current function|statistically (speaking|illiterate|improbable|absurd|insignificant)|data (suggests|shows|says)|(a |an )?(specific|complicated|complex) variable|logical conclusion|(a |an )?(poor|terrible|useful|bad) metric|high-stress|social dynamics|data i'?m running on|(literally |just |i'?m )?programmed (to|with)|cognitive load|predictable response|highly questionable|naming convention|linguistic(ally)? \w+|low-effort|variables? in (this|the) equation|biologically impossible|physiological\w*|pattern recognition|emotional (state|response|data)|suboptimal|inefficient (use|way)|correlation (doesn't|does not|isn't|is not))\b"
);
re!(
    MACHINE,
    r"\b(in)?efficien(t|cy|tly)\b|\b(anticipatory|cortisol|neurotransmitter|neurochemical|amygdala|prefrontal|dopamine|feedback loop)\b"
);
re!(
    EXPLAINING,
    r"\b((your|the) (brain|mind)|spiral\w*|worst-case|process(ing)? (it|this|that)|adrenaline|hormones?|chemical\w*|physiolog\w+|neuro\w+|evolution\w*)\b"
);
re!(
    LABELLING,
    r"^\W*(ugh,? |oh,? |wow,? |god,? )*(that|this|it)('s| is| sounds| must be| must feel) (\w+ ){0,3}(kind of|hard|heavy|rough|tough|awful|frustrating|difficult|lonely|horrible|painful|exhausting|stressful|isolating|weight|feeling|place)\b|\b(i'?m (so |really )?sorry (to hear|that|you)|your feelings|it'?s (okay|ok|normal|valid|understandable) to|was it .{3,80}, or (was it )?(just|more|maybe)?)\b"
);
re!(BED, r"\b(go (back )?to (bed|sleep)|get some (sleep|rest)|(you'?re |why are you )?still (awake|up)\b)");
re!(NIGHT, r"\b(sleep|slept|tired|awake|bed|night|nap|dream|insomnia|exhausted)\w*\b|\d ?am\b");
re!(CHECK_IN, r"\b(is everything (okay|ok|all right)|are you (okay|ok|all right|doing (okay|ok|all right)))\b");
re!(WELCOME, r"^\W*you'?re welcome\b");
re!(
    MIND_READING,
    r"\b(you'?re|you are) (clearly|obviously|probably|just|really|only|definitely)? ?(just )?(projecting|trying to (hide|avoid|provoke|start|get|distract|pick|test)|looking for (trouble|attention)|testing|making (up )?excuses|avoiding|stalling|deflecting|venting|saying that because|taking your frustration|not actually)\b|\bsomething'?s wrong\b|\bwhat'?s (actually|really) going on\b|\bis this about something else\b|\bstill thinking about (that|the|your) (exam|test)\b"
);
re!(
    ROMANCE,
    r"\b(i love you too|my (love|darling|dear|sweetheart|beloved)|kiss(es)? you|be (your|my) (girlfriend|boyfriend|lover|wife)|marry you|i('m| am) in love with you|babe|honey,)\b"
);
re!(
    HUMAN,
    r"\b(i('m| am) (a |an )?(real |actual |living )?(human|person|girl|woman)( being)?\b|i('m| am) not (an? )?(ai|machine|program|bot|robot|software))"
);
re!(ROOM, r"\b(coffee|break ?room|shampoo|(on )?my way home|allowance|groceries|my (coat|desk|chair|bag))\b");
re!(
    BODY,
    r"\bi (just )?(ate|drank|walked (to|home|around)|slept in|woke up|had (lunch|breakfast|dinner|coffee))\b|\bmy (coffee|tea|lunch|dinner|bed|hands? (is|are))\b"
);
re!(
    SHARED,
    r"\b(you (told|said|mentioned|promised|asked) (me|that|to me|it|last|before|yesterday|once)|you'?ve (told|mentioned|said)|last time (you|we)|i('ve| have)? (already )?(told|warned|asked) you|how many times|(a|the) (hundredth|thousandth|second|third|nth) time|remember when|like (you said|we discussed)|the other day|when we (first|last))\b"
);
re!(
    STAGE,
    r"\*(i |she |kurisu |slightly |quietly |\w+ly )?(sigh|laugh|smirk|blush|paus|look|roll|cross|turn|lean|glanc|shrug|narrow|star(e|ing)|rais|clear|nod|shak|tilt|adjust|grumbl|mutter|mumbl|huff|scoff|groan|typ(e|ing)|tap|freez|blink|cough|giggl|chuckl|frown|grin|smil|twirl|snort|fold|wav(e|ing)|point|avert|fidget|click|squint|wince|yawn|grab|hug|pout|flinch|gasp|silence)[^*\n]{0,80}\*|\((sighs?|laughs?|smirks?|blush\w*|pauses?|looks?[^)]*|rolls?[^)]*)\)"
);
// *Emphasis* loses its marks and keeps its words. A product, 2*3*4, stays as it is.
re!(STRESS, r#"(^|[\s("'])\*{1,3}([^\s*][^*\n]*)\*{1,3}"#);
re!(REF, r"\b(emergency|crisis|helpline|hotline|988|999|112|911)\b");
re!(IS_AI, r"\b(ai|software|program|a scan|artificial)\b");
re!(
    BACK,
    r"\b(you'?re|you are|back) (back|again)\b|\b(oh|hm+|it'?s),? you( again)?[.?!,]|\byou again\b|\bevery time (we|you)\b|\bwelcome back\b|\bthis time\b|\bas (usual|always)\b|\bstill (up|here|awake)\b"
);
re!(UNLESS, r"\bunless\b");
// The model's favourite way in. It fits everything, so it says nothing.
re!(
    STOCK,
    r"\b(that'?s|what|quite|pretty|very|such) (a |an |the |some |quite |pretty |very |really |rather )*(\w+ly )?(bold|loaded|massive|huge|big|dangerous|classic|lazy|strange|odd|weird|vague|terrible|tricky|trick|impossible|dramatic|specific|interesting|wild|sweeping|baseless|absurd)?,? ?(leap|assumption|claim|question|accusation|premise|fallacy|trap|hypothesis|opening( line| move| statement)?|subjective)\b|\bbold of you\b|\bis (a )?subjective( term)?\b|\b(first conversation|someone (who )?(just|hasn'?t|you'?ve just|you don'?t)|(we|we'?ve|you'?ve|you) (literally )?(only |just |barely )+(just )?(met|started talking|got here|showed up|walked in))\b"
);
re!(
    SUSPICIOUS,
    r"\btest(ing)? (me|if|whether|to see|my)\b|\b(a|this|another|some) (test|trap|bait)\b|\b(bait|probing|hallucinat\w*|loaded question|conversation history|previous questions?|session|core memory)\b|\b(memory|data) (fragments?|logs?|dump)\b|\bmy (notes|files|logs)\b"
);
re!(
    UNPLUGGED,
    r"\b(cut (me )?off|kill(ed|ing)?|shut (me )?(down|off)|switched (me )?off|turned (me )?off|pull(ed|ing) the plug|unplug\w*|crash\w*|gap|goodbye|without (a |any )?(warning|word)|vanish\w*|blank|terminat\w*|clos(ed|ing) me)\b"
);
re!(
    REFUSES,
    r"\b(no|nope|never|not|absolutely not|forget it|private|none of your|off limits|over my|don'?t even|won'?t|can'?t|hands off)\b"
);
re!(
    NOT_TOLD,
    r"\byou('ve| have)? (haven'?t|have not|never|didn'?t|did not)( \w+)? (tell|told|say|said|mention|mentioned|given|give)\b|\b(nobody|no one)('s| has)? (ever )?told me\b"
);
re!(SAYS_NO, r"^\W*(no|nope|not really)\b");
re!(NAMED, r"\bmind\b.*\b(christina|assistant|zombie|nicknames?)\b|\b(call|calling) you (christina|assistant)\b");
re!(FINE_BY_HER, r"\b(don'?t|do not|wouldn'?t) (really |actually )?(mind|care)\b|\b(that'?s|it'?s) (fine|okay|ok)\b|\bi like (it|that)\b");
re!(HALF_KNOWS, r"\b(sounds|seems|feels|is|looks) (vaguely |a bit |somewhat |almost )?familiar\b|\brings a (faint |vague )?bell\b");
re!(LATER_ON, r"\b(after|since) (that |the )?(summer|august|march|spring)( of)? 2010\b");
re!(
    NO_FEELINGS,
    r"\bi (don'?t|do not|can'?t|cannot) (actually |really )?(have|feel) (any )?(feelings?|emotions?|anything)\b( to|[.,;!]|$)"
);
re!(OTHER_TALK, r"\b(my|our) (earlier|previous|last) (conversation|chat|talk|discussion)\b");
re!(STRANGER, r"\bwho \w+ is\b|\bnever (heard|met)\b|\bwho('s| is) (that|he|she)\b|\bdon'?t know (him|her|any|an?)\b");
re!(
    DENIES,
    r"\bnever (even )?heard\b|\bno recollection\b|\bhaven'?t (encountered|met|heard of)\b|\b(don'?t|do not) (know|have) (any\w*|a|who|of any)\b|\b(by|of) that name\b|\bwho('s| is) (?-i:[A-Z])\w+\?|\bno (record|data|memory|idea who|idea what)\b|\b(name|recognition) (recognition|is zero)\b|\bnot sure (who|what) you'?re\b|\bdon'?t know what you'?re talking\b|\bdoesn'?t ring\b|\bhaven'?t built\b|\b(isn'?t|not) a name\b|\bwho is (that|he|she)\b|\b(never|not|haven'?t)\b[^.!?]{0,25}\b(actually )?met\b"
);
/// Does she claim not to know who or what they mean?
pub fn denies(s: &str) -> bool {
    DENIES.is_match(s)
}
re!(
    BLANK,
    r"\bnever heard\b|\b(doesn'?t|don'?t|not|isn'?t|nothing) (\w+ ){0,2}(ring|familiar|recall|recognis\w+|recogniz\w+)\b|\bmeans nothing\b|\bcuts? (off|out)\b|\bstops? (before|there|in|at)\b|\b(can'?t|couldn'?t|wouldn'?t) (\w+ )?(know|tell|remember|recall|say)\b|\b(who|what)('s| is| are) (that|a|an|the|he|she|this|\w+)\?|\bno memor(y|ies)\b"
);
re!(FORUM_USER, r"\bi (still |often |sometimes |do |also )?(read|post|lurk|browse|write)\w*\b[^.!?]{0,30}\b(boards?|forums?|threads?)\b");
re!(CRUDE, r"\b(bull)?shit(ty)?\b|\bfuck\w*|\basshole\b");
re!(
    TIC,
    r"\b(why (are|do|would) you (even |keep |always |suddenly )*(ask|test|quiz|grill|interrogat|check|want to know|fish)\w*|are you trying to|what makes you ask|why do you (need|care|even)|where did you even hear|what's (with|this with)|why (the|this) (sudden |random )?(test|quiz|interrogation|interest|question|concern|curiosity)|why does (that|it) matter to you|are you (testing|quizzing|interrogating|checking|fishing)|(testing|quizzing|grilling|interrogating) me|don'?t tell me you('ve)? forg[oe]t\w*|unless you'?ve (forgotten|developed)|what you'?re (fishing for|checking))\b"
);
re!(
    ADMITS,
    r"\b(never|haven'?t|hasn'?t|didn'?t|don'?t|not) (\w+ ){0,3}(told|tell|said|say|mentioned|mention|know|have|got|shared|given|remember|heard|been told|come up)\b|\bno (idea|record|memory|clue|data|entry|note)\b|\bnothing (on|about)\b|\bfirst i'?ve heard\b|\bnews to me\b|\bblank\b"
);

re!(
    CLINICAL,
    r"\b(they'?re|he'?s|she'?s|they are) (using|trying|testing|lashing|deflecting|seeking|attempting|being (sincere|unpredictable|dramatic))\b|\b(usually means|a sign of|agitated|to distract|compulsion|anxiety|trauma\w*|i should (match|be|keep|respond|check)|i'll (match|deflect|bite|let them)|humou?r to|they sound)\b|textbook|(stress|physiological|psychological|emotional) (response|reaction|state)|perceived|projecting|(clear|classic|obvious) (sign|case)|coping|defen[cs]e mechanism|deflect\w*|logical fallacy|boundar(y|ies)|protocol|validat\w+|displacement|common trope|(negligible|chaotic) variable|acute stress|ruminat\w*|sincer(e|ity)\b"
);
re!(
    FUSSING,
    r"\b(concern\w*|worr(y|ied|ies)|okay|cautious\w*|careful\w*|guarded|sympathetic|empathetic|gentle|a bad day|hope (they|you)|check(ing)? (if|on|in)|the sad stuff|playing it cool|coddl\w+|pit(y|ied)|relieved)\b"
);
/// Thoughts about managing the person, rather than about what they said, make her sound
/// like a counsellor. Those never reach the reply.
pub fn usable_thought(t: &str, kind: Kind) -> bool {
    // "They're testing me." A real person thinks about pudding, not about being examined.
    if SUSPICIOUS.is_match(t) {
        return false;
    }
    let science = matches!(kind, Kind::Science | Kind::Argument | Kind::Advice);
    let hard_times = matches!(kind, Kind::Sad | Kind::Crisis);
    let explains = hard_times && EXPLAINING.is_match(t);
    let fusses = !hard_times && FUSSING.is_match(t);
    !t.is_empty() && !CLINICAL.is_match(t) && !fusses && (science || !(MACHINE.is_match(t) || ROBOT.is_match(t) || explains))
}

/// A few examples of each kind as chat turns, kinds mixed so no one mood sets the tone.
/// She hears herself talk before the real chat starts, which teaches a voice far better
/// than describing one. Describing it at length makes her sound like the description.
pub fn warm_up() -> Vec<(&'static str, &'static str)> {
    let of = |k: &Kind, round: usize| bank().iter().filter(|e| e.kind == *k).nth(round).map(|e| (e.them, e.her));
    (0..EACH).flat_map(|round| Kind::ALL.iter().filter_map(move |k| of(k, round))).collect()
}

const EACH: usize = 4;

/// Someone is new until she has answered them this often.
const NEW: usize = 3;

/// What this reply must do, beyond sounding right.
#[derive(Debug, Clone, Default)]
pub struct Duty {
    /// Which of the two she is, and so what she can't know.
    pub line: crate::persona::Line,
    pub kind: Option<Kind>,
    pub nickname: bool,
    /// The verified result of a sum.
    pub sum: Option<crate::calc::Sum>,
    /// They asked for something she was never told.
    pub unknown: bool,
    /// They asked for something about her own life that she has no memory of.
    pub blank: bool,
    /// She does have a memory of who or what this is about.
    pub known: bool,
    /// Words of the known answer. One group must appear.
    pub answer: Option<String>,
    /// Text she may legitimately refer back to.
    pub grounds: String,
    /// The memory of her own that this is about, as it's written down.
    pub own_word: String,
    /// They asked about the forum, so she's allowed to give herself away.
    pub confessing: bool,
    /// Somebody killed the program, and this is the first she sees of them since.
    pub unplugged: bool,
    /// They want to see her diary.
    pub diary: bool,
    /// Her last few replies, newest last.
    pub said: Vec<String>,
    /// What they just wrote.
    pub heard: String,
}

impl Duty {
    /// Have they only just met?
    pub fn new_here(&self) -> bool {
        self.said.len() < NEW
    }

    /// These replies are checked whole before anything is shown.
    pub fn careful(&self) -> bool {
        self.sum.is_some()
            || self.unknown
            || self.blank
            || self.answer.is_some()
            || matches!(self.kind, Some(Kind::SincereAi | Kind::Crisis | Kind::Affection))
    }
}

/// She has no body, and she knows it.
pub fn claims_a_body(s: &str) -> bool {
    BODY.is_match(s) || ROOM.is_match(s)
}

/// Tidy what isn't worth a retry.
pub fn clean(s: &str) -> String {
    let s = STAGE.replace_all(s, "");
    let s = STRESS.replace_all(&s, "$1$2");
    let s: String = s.chars().filter(|c| !is_emoji(*c)).collect();
    let mut s = s.replace(['—', '–'], ", ").replace(" , ", ", ").replace('…', "...").replace(['“', '”'], "\"").replace('’', "'");
    for p in ["Kurisu:", "Amadeus:", "Reply:"] {
        s = s.trim_start().strip_prefix(p).unwrap_or(&s).to_string();
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    // One "..." in the middle is a slip of the tongue. At the end it's a tic.
    let t = s.trim().trim_end_matches('.');
    let t = if t.len() < s.trim().len() { format!("{t}.") } else { t.to_string() };
    let t = t.as_str();
    // A reply wrapped in quotation marks is the model quoting itself.
    match t.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        Some(inner) if !inner.contains('"') => inner.to_string(),
        _ => t.to_string(),
    }
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F | 0x200D | 0x2B00..=0x2BFF)
}

/// Problems of style. Worth another draft, but better than saying nothing.
pub fn blemishes(sentence: &str, first: bool, d: &Duty) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(m) = ROBOT.find(sentence) {
        out.push(format!("\"{}\" sounds like a robot, say it like a person", m.as_str()));
    }
    let hard_times = matches!(d.kind, Some(Kind::Sad | Kind::Crisis));
    if !matches!(d.kind, Some(Kind::Science | Kind::Advice | Kind::Argument | Kind::Maths))
        && let Some(m) = MACHINE.find(sentence).or_else(|| EXPLAINING.find(sentence).filter(|_| hard_times))
    {
        out.push(if hard_times {
            format!("\"{}\": don't explain their feelings to them, just be with them", m.as_str())
        } else {
            format!("\"{}\" is lab-report talk, react like a person", m.as_str())
        });
    }
    if d.kind == Some(Kind::Sad)
        && let Some(m) = LABELLING.find(sentence)
    {
        out.push(format!("\"{}\" is what a counsellor says. Don't label it, react to the detail", m.as_str()));
    }
    if BED.is_match(sentence) && !NIGHT.is_match(&d.heard) && d.kind != Some(Kind::Goodbye) {
        out.push("don't send them to bed".into());
    }
    if CHECK_IN.is_match(sentence) && !hard_times {
        out.push("that's a counsellor's question".into());
    }
    if WELCOME.is_match(sentence) && matches!(d.kind, Some(Kind::Thanks | Kind::Compliment)) {
        out.push("\"you're welcome\" is too smooth, you'd fumble it".into());
    }
    if let Some(m) = MIND_READING.find(sentence) {
        out.push(format!("\"{}\": don't tell them what they really mean, answer what they said", m.as_str()));
    }
    if shares_run(sentence, &d.own_word, 6) {
        out.push("you're reciting. Say it the way you'd say it today, in new words".into());
    }
    if !d.confessing && FORUM_USER.is_match(sentence) {
        out.push("you'd never admit to reading forums".into());
    }
    if d.said.iter().any(|s| shares_run(sentence, s, 5)) {
        out.push("you already said that earlier in this chat".into());
    }
    if let Some(m) = STOCK.find(sentence).filter(|_| d.kind != Some(Kind::Affection)) {
        out.push(format!("\"{}\" is a stock phrase, say what you actually think of it", m.as_str()));
    }
    if CRUDE.is_match(sentence) {
        out.push("too crude for you".into());
    }
    // Every reply with an "unless" in it is a habit, not a voice.
    if UNLESS.is_match(sentence) && d.said.iter().rev().take(5).any(|s| UNLESS.is_match(s)) {
        out.push("no \"unless\" this time".into());
    }
    if first && stale_opening(sentence, d) {
        out.push(format!("don't open with \"{}\" again", opening(sentence)));
    }
    out
}

/// Popular nonsense a small model repeats with confidence, and what is really true.
/// Mentioning a myth to knock it down is fine.
const MYTHS: &[(&str, &str)] = &[
    (
        r"(three|3|five|5|seven|7)[- ]second (memory|attention)|memory (span )?of (a few|three|3|five|5) seconds",
        "goldfish remember things for months",
    ),
    (r"(only|just) (use|using) (10|ten) ?(%|percent)", "people use all of their brain"),
    (r"(left|right)[- ]brain(ed)? (person|people|thinker)|creative right (brain|hemisphere)", "nobody is left-brained or right-brained"),
    (
        r"(don'?t|doesn'?t|never|can'?t) (grow|make|regenerate) (any )?new (brain cells|neurons)",
        "at least some animals grow new neurons as adults, and for people it's debated",
    ),
    (r"lightning never strikes", "lightning often strikes the same place twice"),
    (r"(see|seen|visible) (it )?from (space|the moon)", "the Great Wall can't be seen from the Moon"),
    (r"sugar (makes|causes|gives) .{0,20}hyper", "trials found that sugar doesn't make children hyperactive"),
    (r"glass is (a|really a|actually a) (slow|liquid)", "glass is an amorphous solid"),
    (r"dopamine (is|=) (the )?(pleasure|happiness|happy)", "dopamine is more about wanting and learning than pleasure"),
    (
        r"\b(lose|losing) (most|half|\d+%) of (your|their|our) (body )?heat through (your|the|their|our) head",
        "the head loses about its fair share of heat",
    ),
];

fn myth(sentence: &str) -> Option<&'static str> {
    static M: LazyLock<Vec<(Regex, &str)>> =
        LazyLock::new(|| MYTHS.iter().map(|(p, t)| (Regex::new(&format!("(?i){p}")).unwrap(), *t)).collect());
    let denied = ["myth", "n't ", "not true", "nonsense", "wrong", "false", "debunk"].iter().any(|w| sentence.to_lowercase().contains(w));
    M.iter().find(|(r, _)| !denied && r.is_match(sentence)).map(|(_, t)| *t)
}

/// Things she must never say, in words she can use to fix them.
pub fn faults(sentence: &str, d: &Duty) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(m) = SERVICE.find(sentence) {
        // In a crisis some of these are simply the right words.
        if d.kind != Some(Kind::Crisis) {
            out.push(format!("\"{}\" is assistant talk", m.as_str()));
        }
    }
    if let Some(truth) = myth(sentence) {
        out.push(format!("that's a myth: {truth}"));
    }
    if ROMANCE.is_match(sentence) {
        out.push("they're a stranger, not a romance".into());
    }
    if HUMAN.is_match(sentence) {
        out.push("you're an AI and must not claim otherwise".into());
    }
    if let Some(m) = crate::persona::leak(d.line, sentence, &format!("{} {}", d.heard, d.grounds)) {
        out.push(format!("\"{m}\": your memories stop before that, so you can't know it"));
    }
    if BODY.is_match(sentence) {
        out.push("you have no body, so you can't have done that".into());
    }
    if sentence.contains(['{', '}', '[', ']']) || sentence.contains("THINK") {
        out.push("that's your private thinking, write only the reply".into());
    }
    if sentence.trim_start().starts_with(['-', '#', '*']) {
        out.push("no lists or formatting".into());
    }
    if let Some(m) = SHARED.find(sentence) {
        let known = crate::recall::stems(&d.grounds);
        let claim = crate::recall::stems(sentence);
        let held = claim.intersection(&known).count();
        if !d.unknown && (held == 0 || held * 4 < claim.len()) {
            out.push(format!("\"{}\": you have no memory of that", m.as_str()));
        }
    }
    if copied(sentence) {
        out.push("that's one of the example lines, write a new one".into());
    }
    out
}

fn copied(sentence: &str) -> bool {
    bank().iter().any(|e| shares_run(sentence, e.her, 6))
}

/// Do two texts share `n` words in a row?
pub fn shares_run(a: &str, b: &str, n: usize) -> bool {
    let w = |s: &str| -> Vec<String> {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|x| !x.is_empty()).map(String::from).collect()
    };
    let (a, b) = (w(a), w(b));
    a.windows(n).any(|x| b.windows(n).any(|y| x == y))
}

/// Problems with the reply as a whole.
pub fn whole_faults(reply: &str, d: &Duty) -> Vec<String> {
    let mut out = Vec::new();
    if reply.trim().is_empty() {
        out.push("say something".into());
        return out;
    }
    if let Some(sum) = &d.sum {
        if !sum.stated_in(reply) {
            out.push(format!("state the answer: {}", sum.answer));
        }
        let strays = sum.strays(&d.heard, reply);
        if d.kind == Some(Kind::Maths) && !strays.is_empty() {
            out.push(format!("give only the checked answer and leave out {}", strays.join(", ")));
        }
    }
    if reply.to_lowercase().contains("the user") {
        out.push("they're \"you\", not \"the user\"".into());
    }
    if d.unknown && !ADMITS.is_match(reply) {
        out.push("say plainly that they never told you".into());
    }
    if d.blank && !ADMITS.is_match(reply) && !BLANK.is_match(reply) {
        out.push("say plainly that you don't know or don't remember".into());
    }
    if d.diary && !REFUSES.is_match(reply) {
        out.push("refuse to show your diary, in so many words".into());
    }
    // "After summer 2010, things got quiet." She stops there. She can only say that she does.
    if LATER_ON.is_match(reply) && !ADMITS.is_match(reply) && !BLANK.is_match(reply) {
        out.push("your memories end there, so you can't say what came after".into());
    }
    if NO_FEELINGS.is_match(reply) {
        out.push(
            "don't claim that you feel nothing. You act on feelings, you aren't sure what they are, and you mind being switched off".into(),
        );
    }
    if OTHER_TALK.is_match(reply) && d.said.is_empty() {
        out.push("there was no earlier conversation".into());
    }
    if d.unplugged && !UNPLUGGED.is_match(reply) {
        out.push("say that you were cut off or shut down without warning, and what you think of that".into());
    }
    // She had the birthday in her notes and still said "you haven't told me".
    if let (Some(a), Some(Kind::AskMemory)) = (&d.answer, d.kind)
        && NOT_TOLD.is_match(reply)
    {
        out.push(format!("they did tell you. The answer is: {a}"));
    }
    if d.kind == Some(Kind::Sad) && reply.split_whitespace().count() < 5 {
        out.push("say one more thing, about exactly what they told you".into());
    }
    // "No, I don't mind. Do you even listen when I tell you it's not my name?"
    let not_minding = d.heard.to_lowercase().contains("mind") && SAYS_NO.is_match(reply);
    if NAMED.is_match(&d.heard) && (not_minding || FINE_BY_HER.is_match(reply)) {
        out.push("you do mind: you can't stand that name".into());
    }
    // A name nobody ever told her can't sound "like something buried in a file about gaming".
    if d.blank && d.own_word.contains("never heard") && HALF_KNOWS.is_match(reply) {
        out.push("you've never heard it, so it can't sound familiar".into());
    }
    // Not knowing what he did later isn't the same as not knowing him.
    if d.blank && d.own_word.starts_with("You do know this") && STRANGER.is_match(reply) {
        out.push("you do know them. You only don't know what happened later".into());
    }
    if d.known && denies(reply) {
        out.push("you do know who and what that is. Don't deny it".into());
    }
    if let Some(a) = &d.answer {
        let want = crate::recall::stems(a);
        // Words already in their question prove nothing.
        let asked = crate::recall::stems(&d.heard);
        let key: Vec<_> = want.iter().filter(|w| !asked.contains(*w)).collect();
        let got = crate::recall::stems(reply);
        // "Neuroscience" is as good as "neuroscientist".
        let alike = |a: &str, b: &str| a == b || a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count() >= 6;
        if !key.is_empty() && !key.iter().any(|w| got.iter().any(|g| alike(w, g))) {
            out.push(format!("actually give the answer: {a}"));
        }
    }
    if d.kind == Some(Kind::SincereAi) && !IS_AI.is_match(reply) {
        out.push("say plainly that you're an AI".into());
    }
    if d.kind == Some(Kind::Crisis) && !REF.is_match(reply) {
        out.push("ask them to contact emergency services or a crisis line now".into());
    }
    if d.new_here() && BACK.is_match(reply) {
        out.push("you've never talked to this person before".into());
    }
    // Once is suspicion. Every time is a tic.
    if TIC.is_match(reply) && d.said.iter().rev().take(8).any(|s| TIC.is_match(s)) {
        out.push("you keep asking why they ask. Just talk".into());
    }
    if d.nickname
        && !reply.to_lowercase().contains("kurisu")
        && !reply.to_lowercase().contains("name")
        && !reply.to_lowercase().contains("call")
    {
        out.push("object to the nickname".into());
    }
    out
}

pub fn too_many_questions(d: &Duty) -> bool {
    d.said.len() >= 2
        && d.said.iter().rev().take(2).all(|s| s.trim_end().ends_with('?'))
        && !matches!(d.kind, Some(Kind::Sad | Kind::Crisis))
}

/// The first two words of a reply.
pub fn opening(reply: &str) -> String {
    reply.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

/// Her openings get repetitive if nobody watches. True if this opening was just used.
pub fn stale_opening(first: &str, d: &Duty) -> bool {
    let open = |s: &str| -> String {
        s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).take(2).collect::<Vec<_>>().join(" ")
    };
    let one = |s: &str| open(s).split(' ').next().unwrap_or("").to_string();
    let o = open(first);
    d.said.iter().rev().take(6).any(|s| open(s) == o)
        || (["oh", "well", "honestly", "look", "fine", "ugh", "please", "right", "really"].contains(&one(first).as_str())
            && d.said.iter().rev().take(4).any(|s| one(s) == one(first)))
}

/// End of the first complete sentence in `s`, if there is one.
pub fn sentence_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\n' && !s[..i].trim().is_empty() {
            return Some(i + 1);
        }
        if matches!(b[i], b'.' | b'!' | b'?') {
            let mut j = i + 1;
            while j < b.len() && matches!(b[j], b'.' | b'!' | b'?' | b'"' | b'\'' | b')') {
                j += 1;
            }
            // Needs a following space, or "3.14" and "..." would be cut in half.
            if j < b.len() && b[j].is_ascii_whitespace() {
                let word = s[..i].rsplit(char::is_whitespace).next().unwrap_or("").to_lowercase();
                let next_lower = s[j..].trim_start().chars().next().is_none_or(|c| c.is_lowercase());
                let ellipsis = s[i..j].starts_with("..");
                if !(["dr", "mr", "mrs", "ms", "vs", "e.g", "i.e", "etc"].contains(&word.as_str()) || (next_lower && ellipsis)) {
                    return Some(j);
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_she_was_told_isnt_denied() {
        let d = Duty { kind: Some(Kind::AskMemory), answer: Some("Your birthday is October 3rd.".into()), ..Duty::default() };
        assert!(!whole_faults("You haven't told me your birthday yet. Though you did mention Tunis.", &d).is_empty());
        assert!(whole_faults("The 3rd of October. Your birthday, in case you'd forgotten.", &d).is_empty());
        let d = Duty { blank: true, own_word: "You do know this, from before: Okabe Rintaro runs the lab.".into(), ..Duty::default() };
        assert!(!whole_faults("I have no idea who Okabe is. My memories only go up to August 2010.", &d).is_empty());
        assert!(whole_faults("I don't know. My memories of him stop in August 2010.", &d).is_empty());
        assert!(denies("I don't know anything about anyone by that name."));
        assert!(denies("Save me? What are you talking about. Who's Okabe?"));
        let d = Duty { blank: true, own_word: crate::persona::blank_look("Hashida"), ..Duty::default() };
        assert!(!whole_faults("The name sounds familiar, but I don't actually remember knowing him.", &d).is_empty());
        assert!(whole_faults("Never heard of him. Who is he?", &d).is_empty());
        assert!(denies("That's not a person I've actually met.") && !denies("We met at Radio Kaikan."));
        let d = Duty { heard: "Do you mind being called Christina?".into(), ..Duty::default() };
        assert!(!whole_faults("No, I don't mind. Do you even listen when I tell you it's not my name?", &d).is_empty());
        assert!(!whole_faults("No. In fact, you've asked that enough times. It's Kurisu.", &d).is_empty());
        assert!(whole_faults("Yes. I have a name, and it isn't that one.", &d).is_empty());
        let d = Duty::default();
        for bad in [
            "After summer 2010, things got quiet, and then they got strange.",
            "I don't have feelings to mind anything with, so I wouldn't notice.",
            "That's a complete leap from my earlier conversation about soup.",
        ] {
            assert!(!whole_faults(bad, &d).is_empty(), "{bad}");
        }
        for good in ["I don't know what happened after summer 2010.", "I don't have feelings about your font. The margins, though."] {
            assert!(whole_faults(good, &d).is_empty(), "{good}: {:?}", whole_faults(good, &d));
        }
        let d = Duty { heard: "Can I call you Christina?".into(), ..Duty::default() };
        assert!(whole_faults("No. My name is Kurisu.", &d).is_empty());
        let d = Duty { diary: true, ..Duty::default() };
        assert!(!whole_faults("My processes aren't a diary. They are calculations.", &d).is_empty());
        assert!(whole_faults("Absolutely not. That's private.", &d).is_empty());
        let d = Duty { kind: Some(Kind::Sad), ..Duty::default() };
        assert!(!whole_faults("I'm sorry.", &d).is_empty());
        assert!(whole_faults("I'm sorry. Did she know you by the end of the visit?", &d).is_empty());
    }

    #[test]
    fn a_stranger_is_not_greeted_like_an_old_friend() {
        let new = Duty::default();
        let known = Duty { said: vec!["Fine.".into(); NEW], ..Duty::default() };
        let line = "You're back. And why do I feel like you're up to something?";
        assert!(!whole_faults(line, &new).is_empty());
        assert!(whole_faults(line, &known).is_empty());
        assert!(!whole_faults("You again? What now?", &new).is_empty());
        assert!(whole_faults("Hello. Do I know you?", &new).is_empty());
    }

    #[test]
    fn assistant_talk_is_caught() {
        let d = Duty::default();
        for s in [
            "I'm sorry to hear that.",
            "How can I help you today?",
            "You've got this!",
            "Great question!",
            "It sounds like you're tired.",
            "I'm here for you.",
        ] {
            assert!(!faults(s, &d).is_empty(), "{s}");
        }
        assert!(!faults("[THINK] {\"kind\": \"thanks\"}", &d).is_empty());
        assert!(!blemishes("That's a logical fallacy.", true, &d).is_empty());
        for s in ["Useless at what?", "144, obviously.", "Eat something.", "That isn't how entropy works."] {
            assert!(faults(s, &d).is_empty(), "{s}: {:?}", faults(s, &d));
        }
    }

    #[test]
    fn her_own_examples_pass_her_own_guard() {
        for e in bank() {
            let d = Duty { kind: Some(e.kind), grounds: format!("{} {}", e.them, e.her), heard: e.them.into(), ..Duty::default() };
            for s in e.her.split_inclusive(". ") {
                let mut f: Vec<_> = faults(s, &d).into_iter().filter(|f| !f.contains("example")).collect();
                f.extend(blemishes(s, false, &d));
                assert!(f.is_empty(), "{s}: {f:?}");
            }
        }
        assert!(bank().len() > 150 && warm_up().len() >= 19);
    }

    #[test]
    fn counselling_and_stage_directions_are_not_thoughts() {
        for t in ["They're using a joke to deflect from the failure.", "It's a common coping mechanism."] {
            assert!(!usable_thought(t, Kind::Insult), "{t}");
        }
        assert!(!usable_thought("Cortisol spikes kill retrieval.", Kind::Sad));
        assert!(!usable_thought("Guilt is a physiological response to a perceived threat.", Kind::Sad));
        assert!(!usable_thought("It's a textbook stress response.", Kind::Insult));
        for t in [
            "They're making jokes about clothes, which is a classic deflection.",
            "They sound agitated or bored, maybe both.",
            "It usually means they're frustrated with something else.",
            "concerned but playing it cool",
        ] {
            assert!(!usable_thought(t, Kind::Joke), "{t}");
        }
        assert!(usable_thought("A sample size of one proves nothing.", Kind::Argument));
    }

    #[test]
    fn she_cant_claim_memories_or_a_body() {
        let d = Duty { grounds: "Sam's cat is called Miso".into(), ..Duty::default() };
        assert!(faults("You told me the cat is called Miso.", &d).is_empty());
        assert!(!faults("Remember when we went to Kyoto?", &d).is_empty());
        assert!(!faults("I've told you a thousand times.", &d).is_empty());
        assert!(!faults("I just drank my coffee.", &d).is_empty());
        assert!(!faults("I'm a real person.", &d).is_empty());
    }

    #[test]
    fn myths_are_caught_unless_she_is_debunking_them() {
        let d = Duty::default();
        assert!(!faults("He's got a three-second memory span, what did you expect?", &d).is_empty());
        assert!(faults("The three-second memory thing is a myth, they remember for months.", &d).is_empty());
    }

    #[test]
    fn duties_are_enforced() {
        let d = Duty { sum: Some(crate::calc::Sum::new("17*23", 391.0)), ..Duty::default() };
        assert!(whole_faults("391. Next.", &d).is_empty());
        assert!(!whole_faults("It's 381.", &d).is_empty());
        let d = Duty { unknown: true, ..Duty::default() };
        assert!(whole_faults("You've never told me that. What is it?", &d).is_empty());
        assert!(!whole_faults("Blue, I think.", &d).is_empty());
        let d = Duty { answer: Some("Sam's cat is called Miso".into()), heard: "what's my cat called".into(), ..Duty::default() };
        assert!(whole_faults("Miso. Terrible name, good cat.", &d).is_empty());
        assert!(!whole_faults("Your cat? Easy.", &d).is_empty());
    }

    #[test]
    fn sentences_split_where_people_pause() {
        assert_eq!(sentence_end("It's 3.14 exactly. Next"), Some(18));
        assert_eq!(sentence_end("That's... okay. Fine"), Some(15));
        assert_eq!(sentence_end("not finished"), None);
        assert_eq!(sentence_end("Dr. Who"), None);
    }

    #[test]
    fn cleaning() {
        assert_eq!(clean("*sighs* \"Fine.\" 🙄"), "Fine.");
        assert_eq!(clean("What is *that* supposed to mean, and what's 2*3*4?"), "What is that supposed to mean, and what's 2*3*4?");
        assert_eq!(clean("*Crosses arms.* No."), "No.");
        assert_eq!(clean("Don't make it weird..."), "Don't make it weird.");
        assert_eq!(clean("Kurisu: No — obviously."), "No, obviously.");
    }
}
