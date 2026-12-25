//! Exact arithmetic. A language model guesses at sums, so she never does them in her
//! head: Rust finds the expression, works it out, and the answer is handed to her.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sum {
    pub expr: String,
    /// The answer as it should be said.
    pub answer: String,
    /// Numbers the reply has to contain.
    pub values: Vec<f64>,
    /// Or any one of these phrases instead, in lower case.
    pub forms: Vec<String>,
}

impl Sum {
    pub fn new(expr: impl Into<String>, value: f64) -> Self {
        Self { expr: expr.into(), answer: show(value), values: vec![value], forms: vec![] }
    }

    /// Does the reply give this answer?
    pub fn stated_in(&self, reply: &str) -> bool {
        let r = digits(reply);
        (!self.values.is_empty() && self.values.iter().all(|v| states(&r, *v))) || self.forms.iter().any(|f| r.contains(f.as_str()))
    }

    /// Numbers in the reply that come from neither the question nor the answer. That's
    /// where wrong working hides.
    pub fn strays(&self, question: &str, reply: &str) -> Vec<String> {
        let known: Vec<f64> = numbers(&digits(&format!("{question} {} {} {}", self.expr, self.answer, self.forms.join(" "))));
        let near = |n: f64| {
            known.iter().chain(&self.values).any(|k| (k - n).abs() < 1e-9 || (k.abs() - n.abs()).abs() < 0.0051 * k.abs().max(1.0))
        };
        numbers(&digits(reply)).into_iter().filter(|n| !near(*n)).map(show).collect()
    }
}

fn numbers(text: &str) -> Vec<f64> {
    let re = regex::Regex::new(r"\d[\d,]*(?:\.\d+)?").unwrap();
    re.find_iter(text).filter_map(|m| m.as_str().trim_end_matches(',').replace(',', "").parse().ok()).collect()
}

/// Lower case, with number words as digits: "two hundred and thirty-five" becomes 235.
pub fn digits(text: &str) -> String {
    let lower = text.to_lowercase().replace('\u{2212}', "-");
    let mut out: Vec<String> = Vec::new();
    let mut run: Vec<u64> = Vec::new(); // (total, current) as a pair once started
    let mut words = 0;
    let flush = |out: &mut Vec<String>, run: &mut Vec<u64>, words: &mut u32, last: &str| {
        if !run.is_empty() {
            let n = run[0] + run[1];
            // A lone small word is usually not a number: "that one", "a second".
            out.push(if *words == 1 && n < 13 { last.to_string() } else { n.to_string() });
            run.clear();
            *words = 0;
        }
    };
    let mut last = String::new();
    for raw in lower.split_whitespace() {
        let bare = raw.trim_matches(|c: char| !c.is_alphanumeric());
        let tail: String = raw.chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
        let parts: Option<Vec<u32>> = bare.split('-').map(|p| UNITS.iter().find(|(n, _)| *n == p).map(|(_, v)| *v)).collect();
        if let Some(p) = parts.filter(|_| !bare.is_empty()) {
            if run.is_empty() {
                run = vec![0, 0];
            }
            run[1] += u64::from(p.iter().sum::<u32>());
        } else if bare == "hundred" && !run.is_empty() {
            run[1] *= 100;
        } else if bare == "thousand" && !run.is_empty() {
            run[0] = (run[0] + run[1]) * 1000;
            run[1] = 0;
        } else if bare == "and" && words > 0 && last.ends_with("hundred") {
            continue;
        } else {
            flush(&mut out, &mut run, &mut words, &last);
            out.push(raw.to_string());
            continue;
        }
        words += 1;
        last = raw.to_string();
        if !tail.is_empty() {
            flush(&mut out, &mut run, &mut words, raw);
            if let Some(l) = out.last_mut().filter(|l| l.chars().all(|c| c.is_ascii_digit())) {
                l.push_str(&tail);
            }
        }
    }
    flush(&mut out, &mut run, &mut words, &last);
    out.join(" ")
}

/// Everything Rust can settle without asking the model.
pub fn settle(text: &str) -> Option<Sum> {
    equation(text).or_else(|| clock(text)).or_else(|| prime(text)).or_else(|| find(text).filter(|s| is_the_question(text, s)))
}

/// "How many zeros are at the end of 75 factorial" contains a sum, but isn't asking for it.
fn is_the_question(text: &str, sum: &Sum) -> bool {
    let twist = regex::Regex::new(
        r"(?i)\b(zero(e?s)|digits?|last|first|remainder|end|factors?|divisors?|how many|how long|average|mean|more|less|fewer|left|nearest|round(ed)?|then|twice|double|triple|change|each|per|between|below|under|above)\b",
    )
    .unwrap();
    let inside = numbers(&digits(&sum.expr));
    !twist.is_match(text) && numbers(&digits(text)).iter().all(|n| inside.iter().any(|i| (i - n).abs() < 1e-9))
}

/// "if x + 9 = 4x - 12 then what is x". Linear and quadratic.
fn equation(text: &str) -> Option<Sum> {
    let lower = text.to_lowercase().replace('²', "^2");
    let (l, r) = lower.split_once('=')?;
    let math = |c: char| c.is_ascii_digit() || " +-*/^().×÷−".contains(c);
    let var = l
        .chars()
        .chain(r.chars())
        .zip(l.chars().chain(r.chars()).skip(1))
        .find_map(|(a, b)| (a.is_ascii_digit() && b.is_ascii_alphabetic()).then_some(b))
        .or_else(|| {
            ['x', 'y', 'n', 'z'].into_iter().find(|v| {
                l.split(|c: char| !c.is_alphanumeric()).chain(r.split(|c: char| !c.is_alphanumeric())).any(|w| w == v.to_string())
            })
        })?;
    let ok = |c: char| math(c) || c == var;
    // Whole words end the expression. "x" alone doesn't.
    let side = |s: &str, back: bool| -> String {
        let ws: Vec<&str> = s.split_whitespace().collect();
        let good = |w: &&&str| w.trim_end_matches([',', '?', '.']).chars().all(ok);
        let mut v: Vec<&str> =
            if back { ws.iter().rev().take_while(good).copied().collect() } else { ws.iter().take_while(good).copied().collect() };
        if back {
            v.reverse();
        }
        v.join(" ").trim_end_matches([',', '?', '.']).to_string()
    };
    let (l, r) = (side(l, true), side(r, false));
    let at = |v: f64| -> Option<f64> {
        let put = |s: &str| eval(&s.replace(var, &format!("({v:.1})")));
        Some(put(&l)? - put(&r)?)
    };
    let (f0, f1, f2, f3) = (at(0.0)?, at(1.0)?, at(2.0)?, at(3.0)?);
    let a = (f2 - 2.0 * f1 + f0) / 2.0;
    let b = f1 - f0 - a;
    if (9.0 * a + 3.0 * b + f0 - f3).abs() > 1e-6 {
        return None;
    }
    let mut roots = if a.abs() < 1e-9 {
        if b.abs() < 1e-9 {
            return None;
        }
        vec![-f0 / b]
    } else {
        let d = b * b - 4.0 * a * f0;
        if d < 0.0 {
            return None;
        }
        vec![(-b - d.sqrt()) / (2.0 * a), (-b + d.sqrt()) / (2.0 * a)]
    };
    roots.iter_mut().for_each(|r| *r += 0.0);
    roots.sort_by(f64::total_cmp);
    roots.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let answer = roots.iter().map(|r| format!("{var} = {}", show(*r))).collect::<Vec<_>>().join(" or ");
    Some(Sum { expr: format!("{l} = {r}"), answer, values: roots, forms: vec![] })
}

/// How long from one time to another, or when something ends.
fn clock(text: &str) -> Option<Sum> {
    let t = digits(text);
    let time = regex::Regex::new(r"\b(\d{1,2})(?::|\.|h)(\d{2})\s*(am|pm)?\b|\b(\d{1,2})\s*(am|pm)\b").unwrap();
    let mut times = Vec::new();
    for c in time.captures_iter(&t) {
        let (h, m, half) = match c.get(1) {
            Some(h) => (h.as_str(), c[2].parse::<i64>().ok()?, c.get(3)),
            None => (c.get(4)?.as_str(), 0, c.get(5)),
        };
        let mut h: i64 = h.parse().ok()?;
        match half.map(|x| x.as_str()) {
            Some("pm") if h < 12 => h += 12,
            Some("am") if h == 12 => h = 0,
            _ => {}
        }
        if h > 23 || m > 59 {
            return None;
        }
        times.push(h * 60 + m);
    }
    let hm = |m: i64| match (m / 60, m % 60) {
        (0, m) => format!("{m} minutes"),
        (h, 0) => format!("{h} hour{}", if h == 1 { "" } else { "s" }),
        (h, m) => format!("{h} hour{} {m} minutes", if h == 1 { "" } else { "s" }),
    };
    let asks = |w: &[&str]| w.iter().any(|w| t.contains(w));
    if times.len() == 2 && asks(&["how long", "how many minutes", "how many hours", "how much time"]) {
        let d = (times[1] - times[0]).rem_euclid(1440);
        let (h, m) = (d / 60, d % 60);
        let answer = if asks(&["how many minutes"]) { format!("{d} minutes ({})", hm(d)) } else { format!("{} ({d} minutes)", hm(d)) };
        let s = if h == 1 { "" } else { "s" };
        let mut forms = vec![
            hm(d),
            format!("{h} hour{s} and {m} minutes"),
            format!("{h} hour{s} and {m}"),
            format!("{h}h{m:02}"),
            format!("{h}h {m}m"),
            format!("{h} hour{s} {m}"),
        ];
        if asks(&["how many minutes"]) {
            forms = vec![format!("{d} minutes")];
        }
        return Some(Sum {
            expr: format!("{:02}:{:02} to {:02}:{:02}", times[0] / 60, times[0] % 60, times[1] / 60, times[1] % 60),
            answer,
            values: vec![d as f64],
            forms,
        });
    }
    if times.len() == 1 && asks(&["when does", "when do", "when will", "what time", "when is"]) {
        let unit = |re: &str| regex::Regex::new(re).unwrap().captures(&t).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(0.0);
        let d = (unit(r"\b(\d+(?:\.\d+)?)\s*(?:hours?|hrs?|h)\b") * 60.0 + unit(r"\b(\d+)\s*(?:minutes?|mins?|min)\b")) as i64;
        if d == 0 || asks(&["before", "ago", "need to leave", "should i leave"]) {
            return None;
        }
        let end = (times[0] + d).rem_euclid(1440);
        let (h, m) = (end / 60, end % 60);
        let h12 = if h % 12 == 0 { 12 } else { h % 12 };
        let answer = format!("{h}:{m:02}");
        return Some(Sum {
            expr: format!("{:02}:{:02} plus {}", times[0] / 60, times[0] % 60, hm(d)),
            forms: vec![answer.clone(), format!("{h12}:{m:02}")],
            answer,
            values: vec![],
        });
    }
    None
}

fn prime(text: &str) -> Option<Sum> {
    let c = regex::Regex::new(r"(?i)\bis (\d{1,12}) (?:a )?prime").unwrap().captures(text)?;
    let n: u64 = c[1].parse().ok()?;
    let factor = (2..).take_while(|d| d * d <= n).find(|d| n.is_multiple_of(*d));
    let (answer, forms) = match factor {
        _ if n < 2 => (format!("no, {n} isn't prime"), vec!["no".into(), "isn't".into(), "not".into()]),
        Some(f) => (format!("no, {n} = {f} x {}", n / f), vec!["no".into(), "isn't".into(), "not".into()]),
        None => (format!("yes, {n} is prime"), vec!["yes".into(), "it is".into(), "is prime".into()]),
    };
    Some(Sum { expr: format!("is {n} prime"), answer, values: vec![], forms })
}

pub fn show(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 9e15 {
        return format!("{v:.0}");
    }
    if v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-6) {
        return format!("{v:.6e}");
    }
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn eval(src: &str) -> Option<f64> {
    let toks = lex(src)?;
    let mut p = Parser { toks: &toks, at: 0, depth: 0 };
    let v = p.sum()?;
    (p.at == toks.len() && v.is_finite()).then_some(v)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Op(char),
    Fun(&'static str),
}

const FUNS: &[&str] = &["sqrt", "cbrt", "sin", "cos", "tan", "ln", "log", "exp", "abs"];

fn lex(src: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && cs.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let mut s = String::new();
            while i < cs.len() {
                let group = cs[i] == ',' && cs[i + 1..].iter().take_while(|d| d.is_ascii_digit()).count() == 3 && !s.contains('.');
                if cs[i].is_ascii_digit() || (cs[i] == '.' && !s.contains('.')) {
                    s.push(cs[i]);
                } else if !group {
                    break;
                }
                i += 1;
            }
            out.push(Tok::Num(s.trim_end_matches('.').parse().ok()?));
        } else if c.is_alphabetic() {
            let from = i;
            while i < cs.len() && cs[i].is_alphabetic() {
                i += 1;
            }
            let w: String = cs[from..i].iter().collect();
            match w.as_str() {
                "pi" | "π" => out.push(Tok::Num(std::f64::consts::PI)),
                "e" => out.push(Tok::Num(std::f64::consts::E)),
                "mod" => out.push(Tok::Op('m')),
                w => out.push(Tok::Fun(FUNS.iter().find(|f| **f == w)?)),
            }
        } else {
            out.push(Tok::Op(match c {
                '×' | '·' => '*',
                '÷' => '/',
                '−' | '–' => '-',
                '*' if cs.get(i + 1) == Some(&'*') => {
                    i += 1;
                    '^'
                }
                '+' | '-' | '*' | '/' | '^' | '(' | ')' | '!' | '%' => c,
                _ => return None,
            }));
            i += 1;
        }
    }
    Some(out)
}

struct Parser<'a> {
    toks: &'a [Tok],
    at: usize,
    depth: u32,
}

impl Parser<'_> {
    fn eat(&mut self, c: char) -> bool {
        let hit = self.toks.get(self.at) == Some(&Tok::Op(c));
        self.at += hit as usize;
        hit
    }

    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut v = self.product()?;
        loop {
            if self.eat('+') {
                v += self.product()?;
            } else if self.eat('-') {
                v -= self.product()?;
            } else {
                self.depth -= 1;
                return Some(v);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.signed()?;
        loop {
            if self.eat('*') {
                v *= self.signed()?;
            } else if self.eat('/') {
                v /= self.signed()?;
            } else if self.eat('m') {
                v = v.rem_euclid(self.signed()?);
            } else if self.toks.get(self.at) == Some(&Tok::Op('(')) {
                v *= self.signed()?;
            } else {
                return Some(v);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        let mut neg = false;
        while self.toks.get(self.at) == Some(&Tok::Op('-')) {
            self.at += 1;
            neg = !neg;
        }
        let v = self.power()?;
        Some(if neg { -v } else { v })
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.postfix()?;
        if self.eat('^') { Some(base.powf(self.signed()?)) } else { Some(base) }
    }

    fn postfix(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat('!') {
                if v < 0.0 || v.fract() != 0.0 || v > 170.0 {
                    return None;
                }
                v = (1..=v as u32).map(f64::from).product();
            } else if self.eat('%') {
                v /= 100.0;
            } else {
                return Some(v);
            }
        }
    }

    fn atom(&mut self) -> Option<f64> {
        let t = self.toks.get(self.at)?.clone();
        self.at += 1;
        match t {
            Tok::Num(n) => Some(n),
            Tok::Op('(') => {
                let v = self.sum()?;
                self.eat(')').then_some(v)
            }
            Tok::Fun(f) => {
                let x = self.atom()?;
                Some(match f {
                    "sqrt" => x.sqrt(),
                    "cbrt" => x.cbrt(),
                    "sin" => x.sin(),
                    "cos" => x.cos(),
                    "tan" => x.tan(),
                    "ln" => x.ln(),
                    "log" => x.log10(),
                    "exp" => x.exp(),
                    _ => x.abs(),
                })
            }
            Tok::Op(_) => None,
        }
    }
}

const UNITS: &[(&str, u32)] = &[
    ("zero", 0),
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
    ("sixty", 60),
    ("seventy", 70),
    ("eighty", 80),
    ("ninety", 90),
];

/// Find a sum written in ordinary words: "what's 15% of 240", "seven times eight".
pub fn find(text: &str) -> Option<Sum> {
    let mut t = format!(" {} ", text.to_lowercase());
    for (from, to) in [
        ("to the power of", " ^ "),
        ("multiplied by", " * "),
        ("divided by", " / "),
        ("square root of", " sqrt "),
        ("cube root of", " cbrt "),
        ("percent of", " % * "),
        ("per cent of", " % * "),
        ("% of", " % * "),
        (" percent", " % "),
        (" half of ", " 0.5 * "),
        (" times ", " * "),
        (" plus ", " + "),
        (" minus ", " - "),
        (" over ", " / "),
        (" squared", " ^ 2 "),
        (" cubed", " ^ 3 "),
        (" factorial", " ! "),
        (" modulo ", " mod "),
    ] {
        t = t.replace(from, to);
    }
    // "x" is multiplication only between numbers.
    let x = regex::Regex::new(r"(\d)\s*x\s*(\d)").unwrap();
    let t = x.replace_all(&x.replace_all(&t, "$1 * $2"), "$1 * $2").into_owned();
    let mut words: Vec<String> = Vec::new();
    for w in t.split_whitespace() {
        let parts: Vec<&str> = w.trim_matches([',', '?', '.', ':', ';']).split('-').collect();
        let nums: Option<Vec<u32>> = parts.iter().map(|p| UNITS.iter().find(|(n, _)| n == p).map(|(_, v)| *v)).collect();
        match nums {
            Some(n) => words.push(n.iter().sum::<u32>().to_string()),
            None => words.push(w.trim_end_matches(['?', '.', ',', '=', ';', ':', '"', '\'']).to_string()),
        }
    }
    // Longest run of words that parses and really contains an operation.
    let mut best: Option<Sum> = None;
    for i in 0..words.len() {
        for j in (i + 1..=words.len().min(i + 24)).rev() {
            let s = words[i..j].join(" ");
            if best.as_ref().is_some_and(|b| b.expr.len() >= s.len()) || !is_operation(&s) {
                continue;
            }
            if let Some(value) = eval(&s) {
                best = Some(Sum::new(s, value));
                break;
            }
        }
    }
    best
}

fn is_operation(s: &str) -> bool {
    // "24/7", "9-5" and dates are figures of speech unless spaced like a sum or marked as one.
    let toks = match lex(s) {
        Some(t) => t,
        None => return false,
    };
    let nums = toks.iter().filter(|t| matches!(t, Tok::Num(_))).count();
    let ops = toks.iter().filter(|t| matches!(t, Tok::Op(c) if "+*/^m!-".contains(*c))).count();
    let funs = toks.iter().filter(|t| matches!(t, Tok::Fun(_))).count();
    let casual = !s.contains(' ') && nums == 2 && (s.contains('/') || s.contains('-'));
    let factorial = toks.contains(&Tok::Op('!')) && nums == 1 && !s.contains(" !");
    if factorial {
        return false; // "I'm 20!" is excitement
    }
    nums >= 1 && !casual && ((ops >= 1 && (nums >= 2 || s.contains('!'))) || funs >= 1)
}

/// Does the reply state this number, however it is formatted?
pub fn states(reply: &str, value: f64) -> bool {
    let re = regex::Regex::new(r"-?\d[\d,]*(?:\.\d+)?").unwrap();
    let text = reply.replace('−', "-");
    re.find_iter(&text).any(|m| {
        let raw = m.as_str().trim_end_matches(',').replace(',', "");
        let places = raw.split_once('.').map_or(0, |(_, d)| d.len());
        raw.parse::<f64>().is_ok_and(|n| {
            let exact = (n - value).abs() <= 1e-9 * value.abs().max(1.0);
            let rounded = places > 0 && (n - value).abs() <= 0.5001 * 10f64.powi(-(places as i32));
            exact || rounded || (value < 0.0 && (n + value).abs() < 1e-9 && text.contains("minus"))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates() {
        for (s, v) in [
            ("17*23", 391.0),
            ("2+3*4", 14.0),
            ("(2+3)*4", 20.0),
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("5!", 120.0),
            ("sqrt(144)", 12.0),
            ("1,234 + 1", 1235.0),
            ("10 mod 3", 1.0),
            ("15 % * 240", 36.0),
        ] {
            assert_eq!(eval(s), Some(v), "{s}");
        }
        assert_eq!(eval("1/0"), None);
        assert_eq!(eval("2+"), None);
    }

    #[test]
    fn finds_sums_in_speech() {
        for (s, v) in [
            ("what's 17 times 23?", 391.0),
            ("Quick, 15% of 240", 36.0),
            ("seven times eight", 56.0),
            ("what is the square root of 169", 13.0),
            ("is 0.1 + 0.2 weird?", 0.3),
            ("12x12?", 144.0),
            ("what is twenty-five squared", 625.0),
            ("144 / 12 = ?", 12.0),
            ("6! please", 720.0),
        ] {
            let got = find(s).map(|x| x.values[0]);
            if s.starts_with("6!") {
                assert_eq!(got, None, "a bare n! reads as excitement");
            } else {
                assert!(got.is_some_and(|g| (g - v).abs() < 1e-9), "{s} -> {got:?}");
            }
        }
    }

    #[test]
    fn solves_equations_times_and_primes() {
        for (q, a) in [
            ("if x + 9 = 4x - 12 then what is x", "x = 7"),
            ("solve 2x + 6 = 20", "x = 7"),
            ("x^2 - 5x + 6 = 0, what's x?", "x = 2 or x = 3"),
            ("what is y if 3(y - 2) = 9", "y = 5"),
            ("train leaves at 14:35 and gets in at 17:10, how many minutes is the journey?", "155 minutes (2 hours 35 minutes)"),
            ("I slept from 11pm to 6:30am, how long is that?", "7 hours 30 minutes (450 minutes)"),
            ("if a film starts at 14:20 and lasts 95 minutes, when does it end?", "15:55"),
            ("is 91 prime?", "no, 91 = 7 x 13"),
            ("is 97 a prime number", "yes, 97 is prime"),
        ] {
            assert_eq!(settle(q).map(|s| s.answer).as_deref(), Some(a), "{q}");
        }
        assert_eq!(settle("hey what's 15% of 240, quick").map(|s| s.answer).as_deref(), Some("36"));
        for q in ["how many zeros are at the end of 75 factorial?", "what's 12 times 4 if I then lose 5", "last digit of 7^4?"] {
            assert_eq!(settle(q), None, "{q}");
        }
        for q in ["my exam starts at 9:30, wish me luck", "x marks the spot", "what time is it?", "a = b is a lie"] {
            assert_eq!(settle(q), None, "{q}");
        }
    }

    #[test]
    fn spelled_out_and_stray_numbers_are_seen() {
        assert_eq!(digits("Two hundred and thirty-five minutes."), "235 minutes.");
        assert_eq!(digits("That one took fifteen years"), "that one took 15 years");
        let s = settle("train leaves at 14:35 and gets in at 17:10, how many minutes is the journey?").unwrap();
        assert!(!s.stated_in("Two hundred and thirty-five minutes. 17:10 minus 14:35 is 2 hours and 35 minutes."));
        assert!(s.stated_in("A hundred and fifty... no. 155 minutes."));
        let q = "if x + 9 = 4x - 12 then what is x";
        let s = settle(q).unwrap();
        assert_eq!(s.strays(q, "7. 3x = 13, so x is 13/3."), ["3", "13", "13", "3"]);
        assert!(s.strays(q, "x is 7. Next.").is_empty());
    }

    #[test]
    fn ignores_ordinary_numbers() {
        for s in ["I'm 20!", "open 24/7", "a 9-5 job", "my exam is on the 14th", "I have 3 cats", "one of my friends"] {
            assert_eq!(find(s), None, "{s}");
        }
    }

    #[test]
    fn recognises_a_stated_answer() {
        assert!(states("It's 1,235. Obviously.", 1235.0));
        assert!(states("Roughly 0.33", 1.0 / 3.0));
        assert!(!states("It's 392.", 391.0));
        assert!(!states("0", 0.3));
    }
}
