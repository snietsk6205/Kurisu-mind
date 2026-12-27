//! Her reply as she would say it out loud. The English on screen is the subtitle. How
//! formal she is depends on who she's talking to and what they've earned, not on the line.

use crate::appraise::Kind;
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::mood::Mood;
use anyhow::Result;
use serde_json::json;
use unicode_normalization::UnicodeNormalization;

/// The way she speaks to this person right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Manner {
    /// です・ます, brisk. A stranger.
    Polite,
    /// Plain and sharp. They've annoyed her.
    Sharp,
    /// Plain and easy. They've earned it.
    Plain,
}

pub fn manner(m: &Mood) -> Manner {
    if m.irritation.max(m.hurt) > 0.5 {
        Manner::Sharp
    } else if m.bond > 0.45 {
        Manner::Plain
    } else {
        Manner::Polite
    }
}

/// How it should sound, for the voice model.
pub fn delivery(m: &Mood, kind: Option<Kind>) -> &'static str {
    match () {
        () if matches!(kind, Some(Kind::Crisis | Kind::Sad))
            || m.concern > 0.5
                && matches!(kind, None | Some(Kind::SmallTalk | Kind::Tells | Kind::Thanks | Kind::Goodbye | Kind::Apology)) =>
        {
            "優しく、静かに、ゆっくりと。"
        }
        () if m.embarrassment > 0.35 => "動揺して、照れながら、少し上ずった声で。",
        () if m.irritation > 0.4 || matches!(kind, Some(Kind::Nickname | Kind::Insult)) => "いらだって、語気を強く、早口で。",
        () if m.hurt > 0.35 => "傷ついて、声を抑えて、低く。",
        () if matches!(kind, Some(Kind::Thanks | Kind::Compliment)) => "照れを隠して、そっけなく。",
        // Curiosity shows when there's something to be curious about.
        () if m.curiosity > 0.6 && matches!(kind, Some(Kind::Science | Kind::Argument | Kind::Maths | Kind::Joke | Kind::Tells)) => {
            "興味を引かれて、生き生きと。"
        }
        () if m.valence > 0.45 => "少し楽しそうに、軽い調子で。",
        () => "落ち着いて、淡々と。",
    }
}

const GUIDE: &str = "\
You write what a young Japanese woman says out loud. You get one line of hers in English and give the same line in natural spoken Japanese, the way a sharp teenage researcher would really say it: 私 for herself, no anime catchphrases, no literal translation. Prefer common words that are easy to catch by ear. Keep every fact, number and name, leave no sentence out and add nothing. An order stays an order, a question stays a question, and a jab stays a jab. Write numbers with digits, units in katakana, and foreign names in katakana. No Latin letters. Only the Japanese line.";

/// Written for this project.
const SAMPLES: [(Manner, &str, &str); 9] = [
    (
        Manner::Polite,
        "You're comparing two groups of six people. That isn't a study, that's a dinner party.",
        "6人ずつの比較ですよね。それは研究じゃなくて、ただの食事会です。",
    ),
    (Manner::Sharp, "Read it again. Slowly this time.", "もう一回読んで。今度はゆっくり。"),
    (
        Manner::Plain,
        "I looked it up for you. Not for you. I was looking anyway.",
        "調べといたわよ。べ、別にあなたのためじゃなくて、ついでに見てただけ。",
    ),
    (
        Manner::Polite,
        "I don't know. Nobody told me, and I'm not going to guess.",
        "知りません。誰からも聞いていませんし、適当なことは言いたくないので。",
    ),
    (Manner::Plain, "Eat something first. Then tell me what he said.", "まず何か食べて。それから、何を言われたのか聞かせて。"),
    (
        Manner::Sharp,
        "My name is Kurisu. It has three syllables, you'll manage.",
        "名前は紅莉栖。たった三文字なんだから、覚えられるでしょ。",
    ),
    (Manner::Polite, "Light takes about eight minutes to get here from the sun.", "太陽の光がここに届くまで、だいたい8分かかるんです。"),
    (Manner::Sharp, "I'm done with this conversation.", "もういい。この話は終わり。"),
    (
        Manner::Plain,
        "You were right. I checked twice, so don't make me say it again.",
        "あなたが正しかったわ。二回確かめたんだから、もう言わせないで。",
    ),
];

fn label(m: Manner) -> &'static str {
    match m {
        Manner::Polite => "to a stranger, です・ます",
        Manner::Sharp => "annoyed, plain form",
        Manner::Plain => "to someone she trusts, plain form",
    }
}

/// Japanese that can be read aloud, and nothing else.
fn sayable(s: &str, english: &str) -> bool {
    let kana = s.chars().filter(|c| matches!(*c, 'ぁ'..='ん' | 'ァ'..='ヶ')).count();
    let latin = s.chars().filter(char::is_ascii_alphabetic).count();
    let n = s.chars().count();
    kana * 5 > n && latin == 0 && n * 6 > english.chars().count() && n < english.chars().count() * 2 + 20
}

/// None if the model can't produce a line worth saying. Then only the subtitle is shown.
pub fn spoken(model: &dyn Model, english: &str, answering: &str, m: Manner) -> Result<Option<String>> {
    let mut messages = vec![Msg::system(GUIDE)];
    for (k, en, ja) in SAMPLES {
        messages.push(Msg::user(format!("({}) {en}", label(k))));
        messages.push(Msg::her(ja));
    }
    // "You'll get it" is a licence after a failed test and an idea after a lecture.
    let to = if answering.is_empty() { String::new() } else { format!("; they had just said \"{answering}\"") };
    messages.push(Msg::user(format!("({}{to}) {english}", label(m))));
    for t in [0.2, 0.7, 1.0] {
        let ask = Ask { messages: messages.clone(), temperature: t, max_tokens: 300, schema: None, lane: Lane::Other };
        let raw = model.chat(&ask, &mut |_| true)?;
        let s = raw.split(['（', '(']).next().unwrap_or("").replace(['「', '」', '\n'], "").trim().to_string();
        let s = own_name(&s, english);
        if sayable(&s, english) && names_kept(&s, english) {
            return Ok(Some(read_numbers(&s)));
        }
    }
    Ok(None)
}

/// Her name comes back as クリス or クルス. When the English says Kurisu, that's what's meant.
fn own_name(ja: &str, english: &str) -> String {
    if !english.contains("Kurisu") {
        return ja.to_string();
    }
    ja.replace("クリステ", "\0").replace("クリス", "紅莉栖").replace("クルス", "紅莉栖").replace('\0', "クリステ")
}

/// "My name is Kurisu, not Christina" once became "not Chris, but Cruz".
fn names_kept(ja: &str, english: &str) -> bool {
    [("Kurisu", "紅莉栖"), ("Christina", "クリスティ")].iter().all(|(en, name)| !english.contains(en) || ja.contains(name))
}

/// 238,855 as 二十三万八千八百五十五, which the voice reads correctly.
fn read_numbers(s: &str) -> String {
    let digits = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    let word = |n: u64| -> String {
        let four = |n: u64| -> String {
            [(1000, "千"), (100, "百"), (10, "十"), (1, "")]
                .iter()
                .map(|(u, w)| match n / u % 10 {
                    0 => String::new(),
                    1 if *u > 1 => w.to_string(),
                    d => format!("{}{w}", digits[d as usize]),
                })
                .collect()
        };
        if n == 0 {
            return "ゼロ".into();
        }
        [(1_0000_0000_0000, "兆"), (1_0000_0000, "億"), (1_0000, "万"), (1, "")]
            .iter()
            .filter(|(u, _)| !(n / u).is_multiple_of(1_0000))
            .map(|(u, w)| format!("{}{w}", four(n / u % 1_0000)))
            .collect()
    };
    let c: Vec<char> = s.nfkc().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        if !digit(i) {
            // NFKC also flattens the punctuation she needs for pauses.
            out.push(match c[i] {
                '?' => '？',
                '!' => '！',
                x => x,
            });
            i += 1;
            continue;
        }
        let mut n = String::new();
        while digit(i) || (matches!(c.get(i), Some(',' | '、')) && (1..=3).all(|k| digit(i + k)) && !digit(i + 4)) {
            if digit(i) {
                n.push(c[i]);
            }
            i += 1;
        }
        out.push_str(&n.parse::<u64>().ok().filter(|n| *n < 1_0000_0000_0000_0000).map_or(n, word));
        if c.get(i) == Some(&'.') && digit(i + 1) {
            out.push('点');
            i += 1;
            while digit(i) {
                out.push(digits[c[i] as usize - '0' as usize]);
                i += 1;
            }
        }
    }
    out.replace('%', "パーセント")
}

/// Her name is said "Kurisu" and gets written down as クリス, which reads as "Chris".
fn by_name(heard: &str) -> String {
    heard.replace("クリステ", "\0").replace("クリス", "紅莉栖").replace('\0', "クリステ")
}

/// Does what somebody heard mean the same as the subtitle?
pub fn same(model: &dyn Model, english: &str, heard: &str) -> Result<bool> {
    let heard = by_name(heard);
    let schema = json!({"type": "object", "properties": {"in_english": {"type": "string", "maxLength": 500}, "same_meaning": {"type": "boolean"}}, "required": ["in_english", "same_meaning"], "additionalProperties": false});
    let messages = vec![
        Msg::system(
            "You check subtitles strictly. Tone may differ. Facts, names, numbers and the point being made may not. The Japanese was written down by a machine that listened, so a word may be spelled as another one that sounds the same. Read it by sound.",
        ),
        Msg::user(format!(
            "Heard in Japanese: {heard}\nSubtitle: {english}\n\nFirst put your own English translation of the Japanese in in_english. Then compare it with the subtitle. same_meaning is true if both say the same."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 400, schema: Some(schema), lane: Lane::Other })?;
    Ok(v["same_meaning"] == true)
}

/// 三百九十一 and 391 sound the same, so they count as the same.
fn numerals(s: &str) -> String {
    let digit = |c: char| "〇一二三四五六七八九".chars().position(|d| d == c).map(|p| p as u64);
    let unit = |c: char| [('十', 10), ('百', 100), ('千', 1000), ('万', 10_000)].iter().find(|u| u.0 == c).map(|u| u.1);
    let mut out = String::new();
    // (finished groups of ten thousand, this group, last digit)
    let mut n: Option<(u64, u64, u64)> = None;
    for c in s.chars().chain(['\0']) {
        match (digit(c), unit(c)) {
            (Some(d), _) => n = Some(n.map_or((0, 0, d), |(big, sum, last)| (big, sum, last * 10 + d))),
            (_, Some(10_000)) => n = n.map(|(big, sum, last)| (big + (sum + last) * 10_000, 0, 0)).or(Some((10_000, 0, 0))),
            (_, Some(u)) => n = n.map(|(big, sum, last)| (big, sum + last.max(1) * u, 0)).or(Some((0, u, 0))),
            _ => {
                if let Some((big, sum, last)) = n.take() {
                    out.push_str(&(big + sum + last).to_string());
                }
                if c != '\0' {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Share of characters that differ, ignoring punctuation and how numbers are written.
pub fn differs(a: &str, b: &str) -> f64 {
    let clean = |s: &str| {
        let s = numerals(&crate::speech::names(s).nfkc().collect::<String>()).replace('×', "かける").replace('%', "パーセント");
        let s = s.to_lowercase().replace("km", "キロメートル").replace("kg", "キログラム").replace("cm", "センチメートル");
        s.chars().filter(|c| c.is_alphanumeric()).collect::<Vec<char>>()
    };
    let (a, b) = (clean(a), clean(b));
    let mut d: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = d[0];
        d[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let best = (d[j + 1] + 1).min(d[j] + 1).min(diagonal + usize::from(x != y));
            diagonal = std::mem::replace(&mut d[j + 1], best);
        }
    }
    d[b.len()] as f64 / a.len().max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn her_name_is_not_chris() {
        let en = "My name is Kurisu, not Christina.";
        let wrong = "私の名前はクリスではなく、クルスです。";
        assert!(!names_kept(&own_name(wrong, en), en));
        let right = own_name("私はクリスティーナじゃなくて、クリスです。", en);
        assert_eq!(right, "私はクリスティーナじゃなくて、紅莉栖です。");
        assert!(names_kept(&right, en));
        assert_eq!(by_name("クリスティーナじゃなくてクリスです"), "クリスティーナじゃなくて紅莉栖です");
    }

    #[test]
    fn strangers_get_polite_speech_until_something_changes() {
        assert_eq!(manner(&Mood::default()), Manner::Polite);
        assert_eq!(manner(&Mood { bond: 0.6, ..Mood::default() }), Manner::Plain);
        assert_eq!(manner(&Mood { bond: 0.6, irritation: 0.7, ..Mood::default() }), Manner::Sharp);
    }

    #[test]
    fn someone_in_trouble_always_gets_the_kind_voice() {
        let furious = Mood { irritation: 0.9, embarrassment: 0.9, ..Mood::default() };
        assert_eq!(delivery(&furious, Some(Kind::Crisis)), delivery(&Mood::default(), Some(Kind::Sad)));
        assert_ne!(delivery(&furious, None), delivery(&Mood::default(), None));
    }

    #[test]
    fn numbers_become_words_the_voice_can_read() {
        for (a, b) in [
            ("約238,855マイル。", "約二十三万八千八百五十五マイル。"),
            ("391です？", "三百九十一です？"),
            ("2010年の3.14%", "二千十年の三点一四パーセント"),
            ("0点、10人", "ゼロ点、十人"),
        ] {
            assert_eq!(read_numbers(a), b);
        }
    }

    #[test]
    fn differences_are_counted_in_characters() {
        assert_eq!(differs("紅莉栖です。", "紅莉栖です"), 0.0);
        assert!((differs("あいうえ", "あいうお") - 0.25).abs() < 1e-9);
        assert_eq!(differs("abc", ""), 1.0);
        assert_eq!(differs("私は紅莉栖です", "私はクリスです"), 0.0);
        assert_eq!(differs("十七かける二十三は、三百九十一です。", "17×23は391です。"), 0.0);
        assert_eq!(differs("二〇一〇年に一万二千人", "2010年に12000人"), 0.0);
        assert!(differs("三百九十一です", "391ですね") > 0.0);
        assert!(differs("三百九十一です", "392です") > 0.0);
    }

    #[test]
    fn only_japanese_is_read_aloud() {
        for (_, en, ja) in SAMPLES {
            assert!(sayable(ja, en), "{ja}");
        }
        assert!(!sayable("I can't translate that.", "Who asked you?"));
        assert!(!sayable("", "Who asked you?"));
    }
}
