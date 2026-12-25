//! Exact arithmetic. A language model guesses at sums, so she never does them in her
//! head: Rust finds the expression, works it out, and the answer is handed to her.

#[derive(Debug, Clone, PartialEq)]
pub struct Sum {
    pub expr: String,
    pub value: f64,
}

impl Sum {
    pub fn answer(&self) -> String {
        show(self.value)
    }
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
                best = Some(Sum { expr: s, value });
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
            let got = find(s).map(|x| x.value);
            if s.starts_with("6!") {
                assert_eq!(got, None, "a bare n! reads as excitement");
            } else {
                assert!(got.is_some_and(|g| (g - v).abs() < 1e-9), "{s} -> {got:?}");
            }
        }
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
