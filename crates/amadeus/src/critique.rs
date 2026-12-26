//! Taking a paper or a proof apart. The model finds the suspicious steps. Code decides
//! which of them are really wrong: an equation is tried with numbers, a quote has to be in
//! the text, and an objection that can't be calculated has to survive being argued against.

use crate::calc;
use crate::llm::{Ask, Lane, Model, Msg, ask_json};
use crate::signal::grain;
use crate::voice;
use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::json;
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

/// Characters read at a time, and at most.
const PART: usize = 5000;
const PARTS: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Shown wrong by calculation, with the case that breaks it.
    Broken(String),
    /// Nothing to calculate, but the objection held up.
    Doubtful,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub quote: String,
    pub problem: String,
    pub verdict: Verdict,
}

/// Plain text out of a PDF, a text file, LaTeX or Markdown.
pub fn read(path: &str) -> Result<String> {
    let p = path.trim().trim_matches(['"', '\'']);
    let p = p.strip_prefix("~/").map_or_else(|| p.to_string(), |r| format!("{}/{r}", std::env::var("HOME").unwrap_or_default()));
    let f = Path::new(&p);
    if !f.is_file() {
        bail!("there's no file at {p}");
    }
    let text = if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        let out = Command::new("pdftotext")
            .args(["-layout"])
            .arg(f)
            .arg("-")
            .output()
            .context("reading a PDF needs pdftotext, from the poppler package")?;
        String::from_utf8_lossy(&out.stdout).into_owned()
    } else {
        String::from_utf8_lossy(&std::fs::read(f)?).into_owned()
    };
    if text.trim().chars().count() < 40 {
        bail!("there's no text to read in {p}. A scan would need its text recognised first");
    }
    Ok(text)
}

/// Is `left = right` true for every value of its letters? Some(None) if it held each time,
/// Some(case) for one that breaks it, None if it can't be calculated.
pub fn test(left: &str, right: &str) -> Option<Option<String>> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_][A-Za-z_0-9]*").unwrap());
    let known = ["sqrt", "cbrt", "sin", "cos", "tan", "ln", "log", "exp", "abs", "pi", "e", "mod"];
    let mut names: Vec<&str> =
        NAME.find_iter(left).chain(NAME.find_iter(right)).map(|m| m.as_str()).filter(|n| !known.contains(n)).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() > 6 {
        return None;
    }
    let mut tried = 0;
    for turn in 0..if names.is_empty() { 1 } else { 24 } {
        // Small whole numbers first, because a counterexample should be easy to check by hand.
        let value = |i: usize| {
            let g = grain(turn, i as u64, 31);
            if turn < 12 { (2.0 + g * 7.0).floor() } else { (0.2 + g * 4.0) * 100.0 / 100.0 }
        };
        let put = |s: &str| {
            NAME.replace_all(s, |c: &regex::Captures| match names.iter().position(|n| *n == &c[0]) {
                Some(i) => format!("({:.4})", value(i)),
                None => c[0].to_string(),
            })
            .into_owned()
        };
        let (Some(a), Some(b)) = (calc::eval(&put(left)), calc::eval(&put(right))) else { continue };
        tried += 1;
        // Written-out decimals are rounded, so a half in the last given place is forgiven.
        let slack = if names.is_empty() { rounding(right).max(rounding(left)) } else { 0.0 };
        if (a - b).abs() > slack + 1e-6 * a.abs().max(b.abs()).max(1.0) {
            let with: Vec<_> =
                names.iter().enumerate().map(|(i, n)| format!("{n} = {}", calc::show((value(i) * 1e4).round() / 1e4))).collect();
            let with = if with.is_empty() { String::new() } else { format!("with {}, ", with.join(", ")) };
            return Some(Some(format!("{with}the left side is {} and the right side is {}", round(a), round(b))));
        }
    }
    (tried > 0).then_some(None)
}

fn round(x: f64) -> String {
    calc::show((x * 1e4).round() / 1e4)
}

fn rounding(s: &str) -> f64 {
    let n = s.trim();
    let plain = n.trim_end_matches('%').trim();
    if plain.parse::<f64>().is_err() {
        return 0.0;
    }
    let places = plain.split_once('.').map_or(0, |(_, d)| d.len());
    if places == 0 && !n.ends_with('%') {
        return 0.0;
    }
    0.5000001 * 10f64.powi(-(places as i32)) * if n.ends_with('%') { 0.01 } else { 1.0 }
}

/// The sums anyone can see without a model: "14 of 40, which is 35%", "(12 + 15) / 3 = 9" and
/// chains like "(a + b)^2 = a^2 + 2ab". A single equation with letters may be one to solve, so
/// those are left to the reader.
fn plain_sums(text: &str) -> Vec<(String, String, String)> {
    static SHARE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(\d+) (?:out )?of (?:the |all )?(\d+)\b[^.\d]{0,90}?(?:which (?:is|was|makes)|that's|that is|equals|i\.e\.|\(|,|=)\s*(\d+(?:\.\d+)?) ?(?:%|percent|per cent)").unwrap()
    });
    // Numbers, single letters and signs, and nothing that could be a word.
    const F: &str = r"(?:[-+*/^().\s]|\d+(?:\.\d+)?%?|\b[A-Za-z]\b)+";
    static CHAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("{F}(?:={F})+")).unwrap());
    let mut out: Vec<_> =
        SHARE.captures_iter(text).map(|c| (c[0].to_string(), format!("{}/{}", &c[1], &c[2]), format!("{}%", &c[3]))).collect();
    let letters = |s: &str| {
        let mut l: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
        l.sort_unstable();
        l.dedup();
        l
    };
    for m in CHAIN.find_iter(text) {
        let quote = m.as_str().trim().trim_end_matches('.').trim();
        let sides: Vec<&str> = quote.split('=').map(|s| s.trim().trim_end_matches('.').trim()).collect();
        for w in sides.windows(2) {
            let (l, r) = (letters(w[0]), letters(w[1]));
            let signs = |s: &str| s.contains(['+', '-', '*', '/', '^']);
            if l == r && (l.is_empty() || sides.len() > 2) && (signs(w[0]) || signs(w[1])) {
                out.push((quote.to_string(), w[0].to_string(), w[1].to_string()));
            }
        }
    }
    out
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn parts(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for p in text.split_inclusive("\n") {
        if out.last().unwrap().len() + p.len() > PART && !out.last().unwrap().is_empty() {
            out.push(String::new());
        }
        out.last_mut().unwrap().extend(p.chars().take(PART));
    }
    out.truncate(PARTS);
    out
}

pub fn examine(model: &dyn Model, text: &str, tell: &mut dyn FnMut(&str)) -> Result<Vec<Finding>> {
    let mut out: Vec<Finding> = Vec::new();
    let all = squash(text);
    let list = parts(text);
    for (i, part) in list.iter().enumerate() {
        tell(&format!("reading, part {} of {}", i + 1, list.len()));
        let line = |n: u32| json!({"type": "string", "maxLength": n});
        let schema = json!({
            "type": "object",
            "properties": {
                "steps": {"type": "array", "maxItems": 14, "items": {"type": "object",
                    "properties": {"quote": line(160), "left": line(90), "right": line(90)},
                    "required": ["quote", "left", "right"], "additionalProperties": false}},
                "objections": {"type": "array", "maxItems": 5, "items": {"type": "object",
                    "properties": {"quote": line(200), "problem": line(260)},
                    "required": ["quote", "problem"], "additionalProperties": false}}
            },
            "required": ["steps", "objections"], "additionalProperties": false
        });
        let messages = vec![
            Msg::system(
                "You referee papers and proofs. You're exact, you quote word for word, and you don't invent faults: most of what people write is fine.",
            ),
            Msg::user(format!(
                "{part}\n\nsteps: every equality, sum, percentage or algebra step in the text that a calculator could check, right or wrong. quote: the exact words. left and right: the two sides as plain formulas with explicit *, / and ^, plain letters for variables, brackets where needed. Leave out definitions and assumptions, because those can't be wrong.\n\
                 objections: real faults that no calculator would find: a conclusion that doesn't follow, a division by something that can be zero, a case left out, a comparison without a control, a sample too small for the claim, cause claimed from a correlation. quote: the exact words. problem: what's wrong, in one or two plain sentences. Empty if there are none."
            )),
        ];
        let v = ask_json(model, &Ask { messages, temperature: 0.1, max_tokens: 1500, schema: Some(schema), lane: Lane::Other })?;
        let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let real = |q: &str| squash(q).len() > 3 && all.contains(&squash(q));
        for (q, l, r) in plain_sums(part) {
            if let Some(Some(case)) = test(&l, &r) {
                out.push(Finding { quote: q, problem: format!("{l} isn't {r}"), verdict: Verdict::Broken(case) });
            }
        }
        for x in v["steps"].as_array().into_iter().flatten() {
            let (q, l, r) = (s(x, "quote"), s(x, "left"), s(x, "right"));
            if real(&q)
                && let Some(Some(case)) = test(&l, &r)
                && !out.iter().any(|f| overlap(&f.quote, &q))
            {
                out.push(Finding { quote: q, problem: format!("{l} isn't {r}"), verdict: Verdict::Broken(case) });
            }
        }
        for x in v["objections"].as_array().into_iter().flatten() {
            let (q, p) = (s(x, "quote"), s(x, "problem"));
            if real(&q) && !p.is_empty() && !out.iter().any(|f| overlap(&f.quote, &q)) && holds(model, part, &q, &p)? {
                out.push(Finding { quote: q, problem: p, verdict: Verdict::Doubtful });
            }
        }
    }
    Ok(out)
}

/// Two quotes about the same place.
fn overlap(a: &str, b: &str) -> bool {
    let (a, b) = (squash(a), squash(b));
    a.contains(&b) || b.contains(&a)
}

/// The author answers back. Only an objection that survives is kept.
fn holds(model: &dyn Model, part: &str, quote: &str, problem: &str) -> Result<bool> {
    let schema = json!({"type": "object", "properties": {"defence": {"type": "string", "maxLength": 300}, "objection_stands": {"type": "boolean"}}, "required": ["defence", "objection_stands"], "additionalProperties": false});
    let messages = vec![
        Msg::system("You're a fair second referee. You first defend the author as well as the text allows, then decide."),
        Msg::user(format!(
            "{part}\n\nAbout this passage: \"{quote}\"\nThe first referee says: {problem}\n\ndefence: the best answer the author could give from the text.\nobjection_stands: true only if the first referee is still right after that."
        )),
    ];
    let v = ask_json(model, &Ask { messages, temperature: 0.0, max_tokens: 260, schema: Some(schema), lane: Lane::Other })?;
    Ok(v["objection_stands"] == true)
}

/// What she says about it. Only findings that held up are in it.
pub fn verdict(model: &dyn Model, title: &str, found: &[Finding]) -> Result<String> {
    if found.is_empty() {
        return Ok(format!(
            "I went through {title} twice and I can't break it. I checked every step I could calculate, and they hold. That's not the same as it being right, but it's better than most."
        ));
    }
    let list: Vec<_> = found
        .iter()
        .take(6)
        .map(|f| match &f.verdict {
            Verdict::Broken(case) => format!("- They write \"{}\". That's false: {case}.", f.quote),
            Verdict::Doubtful => format!("- They write \"{}\". {}", f.quote, f.problem),
        })
        .collect();
    let messages = vec![
        Msg::system(
            "You are Makise Kurisu, tearing a paper apart for the person who gave it to you: exact, unsparing, a little too pleased when something breaks, and fair about it. Plain sentences. No lists, no headings, no praise sandwich.",
        ),
        Msg::user(format!(
            "These faults in \"{title}\" are confirmed. Go through all of them, worst first, with the exact numbers given. For each one, say which step or sentence it is in their own words or formula, then what is wrong with it. Add no others. End with the one thing they should fix first.\n{}",
            list.join("\n")
        )),
    ];
    let raw = model.chat(&Ask { messages, temperature: 0.6, max_tokens: 600, schema: None, lane: Lane::Other }, &mut |_| true)?;
    let said = raw.split("\n\n").map(voice::clean).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n");
    // Her numbers have to be the confirmed ones. If they aren't, the plain list is better.
    static N: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(\.\d+)?").unwrap());
    let known = list.join(" ");
    let own = N.find_iter(&said).filter(|m| !known.contains(m.as_str())).count();
    Ok(if own == 0 && !said.is_empty() { said } else { list.join("\n").replace("- ", "") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_steps_pass_and_wrong_ones_break() {
        assert_eq!(test("(a+b)^2", "a^2 + 2*a*b + b^2"), Some(None));
        assert_eq!(test("17*23", "391"), Some(None));
        assert_eq!(test("2/3", "0.67"), Some(None), "rounding is not a mistake");
        assert_eq!(test("12/40", "30%"), Some(None));
        assert!(matches!(test("(a+b)^2", "a^2 + b^2"), Some(Some(c)) if c.contains("a =")));
        assert!(matches!(test("17*23", "381"), Some(Some(c)) if c.contains("391")));
        assert!(matches!(test("2/3", "0.68"), Some(Some(_))));
        assert_eq!(test("the mean", "large?"), None);
    }

    #[test]
    fn plain_sums_are_found_without_a_model() {
        let wrong = |t: &str| {
            plain_sums(t).into_iter().filter(|(_, l, r)| matches!(test(l, r), Some(Some(_)))).map(|(q, ..)| q).collect::<Vec<_>>()
        };
        assert_eq!(wrong("Here 9 of 36 remembered it, which is 30% of them."), ["9 of 36 remembered it, which is 30%"]);
        assert_eq!(wrong("so s^2 = (a + b)^2 = a^2 + b^2."), ["s^2 = (a + b)^2 = a^2 + b^2"]);
        assert_eq!(wrong("It gives (12 + 15 + 18) / 3 = 16 words."), ["(12 + 15 + 18) / 3 = 16"]);
        for fine in [
            "14 of 40 volunteers remembered it, which is 35% of them",
            "Let s = a + b. Solve x^2 = 2 * x for x.",
            "Averaging gives (12 + 15 + 18) / 3 = 15 words per list",
            "2/3 = 0.67, and 10 of 40 improved by 30%",
            "f = 3",
        ] {
            assert_eq!(wrong(fine), Vec::<String>::new(), "{fine}");
        }
    }

    #[test]
    fn long_texts_are_read_in_parts() {
        let t = "a line of text\n".repeat(2000);
        assert_eq!(parts(&t).len(), PARTS);
        assert!(parts(&t).iter().all(|p| p.len() <= PART));
        assert!(read("/no/such/file").is_err());
    }
}
