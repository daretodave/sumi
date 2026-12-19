//! Per-frame template placeholders: `{{ t*360 }}`, `{{ sin(t*2*pi)*20 }}`, ...
//!
//! Grammar (recursive descent, no code evaluation):
//! ```text
//! sum     = prod (('+' | '-') prod)*
//! prod    = primary (('*' | '/' | '%') primary)*
//! primary = number | '(' sum ')' | '-' primary | '+' primary | name | name '(' [sum (',' sum)*] ')'
//! ```
//! Variables: `t` (0..1 progress), `i` (frame index), `n` (frame count), `s` (seconds), `pi`.
//! Functions: `sin cos abs round floor ceil sqrt min max`. Names are case-insensitive.
//! Results are rounded to 3 decimals.

/// Values of the per-frame variables.
#[derive(Clone, Copy, Debug)]
pub struct FrameVars {
    pub t: f64,
    pub i: f64,
    pub n: f64,
    pub s: f64,
}

impl FrameVars {
    /// Variables for frame `i` of `n` at `fps`: `t = i/(n-1)` (0 when `n == 1`), `s = i/fps`.
    pub fn for_frame(i: usize, n: usize, fps: f64) -> Self {
        FrameVars { t: if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 }, i: i as f64, n: n as f64, s: i as f64 / fps }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len() && b[i] == '.' {
                i += 1;
                let frac = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                if i == frac {
                    return Err(format!("Bad number in expression: {{{{{src}}}}}"));
                }
            }
            let s: String = b[start..i].iter().collect();
            out.push(Tok::Num(s.parse::<f64>().map_err(|_| format!("Bad number '{s}' in expression: {{{{{src}}}}}"))?));
        } else if c.is_ascii_alphabetic() {
            let start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Tok::Name(b[start..i].iter().collect::<String>().to_ascii_lowercase()));
        } else if "+-*/%(),".contains(c) {
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return Err(format!("Unexpected character '{c}' in expression: {{{{{src}}}}}"));
        }
    }
    if out.is_empty() {
        return Err(format!("Empty expression: {{{{{src}}}}}"));
    }
    Ok(out)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    vars: &'a FrameVars,
    src: &'a str,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        self.pos += 1;
        t
    }
    fn peek_op(&self, ops: &str) -> Option<char> {
        match self.peek() {
            Some(Tok::Op(c)) if ops.contains(*c) => Some(*c),
            _ => None,
        }
    }
    fn bad(&self, why: &str) -> String {
        format!("{why} in expression: {{{{{}}}}}", self.src)
    }

    fn sum(&mut self) -> Result<f64, String> {
        let mut v = self.prod()?;
        while let Some(op) = self.peek_op("+-") {
            self.pos += 1;
            let r = self.prod()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Ok(v)
    }

    fn prod(&mut self) -> Result<f64, String> {
        let mut v = self.primary()?;
        while let Some(op) = self.peek_op("*/%") {
            self.pos += 1;
            let r = self.primary()?;
            v = match op {
                '*' => v * r,
                '/' => v / r,
                _ => v % r,
            };
        }
        Ok(v)
    }

    fn primary(&mut self) -> Result<f64, String> {
        match self.next() {
            None => Err(self.bad("Unexpected end")),
            Some(Tok::Num(n)) => Ok(n),
            Some(Tok::Op('(')) => {
                let v = self.sum()?;
                if self.next() != Some(Tok::Op(')')) {
                    return Err(self.bad("Missing )"));
                }
                Ok(v)
            }
            Some(Tok::Op('-')) => Ok(-self.primary()?),
            Some(Tok::Op('+')) => self.primary(),
            Some(Tok::Op(c)) => Err(self.bad(&format!("Unexpected '{c}'"))),
            Some(Tok::Name(name)) => {
                if self.peek() == Some(&Tok::Op('(')) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if self.peek() != Some(&Tok::Op(')')) {
                        loop {
                            args.push(self.sum()?);
                            if self.peek_op(",").is_some() {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if self.next() != Some(Tok::Op(')')) {
                        return Err(self.bad("Missing )"));
                    }
                    return self.call(&name, &args);
                }
                match name.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "t" => Ok(self.vars.t),
                    "i" => Ok(self.vars.i),
                    "n" => Ok(self.vars.n),
                    "s" => Ok(self.vars.s),
                    _ => Err(self.bad(&format!("Unknown variable '{name}' (available: t, i, n, s, pi)"))),
                }
            }
        }
    }

    fn call(&self, name: &str, a: &[f64]) -> Result<f64, String> {
        let one = |f: fn(f64) -> f64| -> Result<f64, String> {
            if a.len() == 1 { Ok(f(a[0])) } else { Err(self.bad(&format!("{name}() takes 1 argument, got {}", a.len()))) }
        };
        match name {
            "sin" => one(f64::sin),
            "cos" => one(f64::cos),
            "abs" => one(f64::abs),
            "round" => one(|x| (x + 0.5).floor()), // JS Math.round: halves round toward +infinity
            "floor" => one(f64::floor),
            "ceil" => one(f64::ceil),
            "sqrt" => one(f64::sqrt),
            "min" | "max" => {
                if a.is_empty() {
                    return Err(self.bad(&format!("{name}() needs at least 1 argument")));
                }
                Ok(a[1..].iter().fold(a[0], |m, &x| if name == "min" { m.min(x) } else { m.max(x) }))
            }
            _ => Err(self.bad(&format!("Unknown function '{name}' (available: sin cos abs round floor ceil sqrt min max)"))),
        }
    }
}

/// Evaluates one expression; the result is rounded to 3 decimals.
pub fn eval_expr(src: &str, vars: &FrameVars) -> Result<f64, String> {
    let toks = tokenize(src)?;
    let mut p = Parser { toks, pos: 0, vars, src };
    let v = p.sum()?;
    if p.pos != p.toks.len() {
        return Err(p.bad("Unexpected trailing input"));
    }
    if !v.is_finite() {
        return Err(format!("Expression is not a finite number (division by zero?): {{{{{src}}}}}"));
    }
    let r = (v * 1000.0 + 0.5).floor() / 1000.0;
    Ok(if r == 0.0 { 0.0 } else { r })
}

fn fmt_num(v: f64) -> String {
    format!("{v}")
}

/// Replaces every `{{ expr }}` in `text`. Brace groups whose content is not made of expression
/// characters (`[A-Za-z0-9_ \t.+-*/%(),]`) are left untouched, as are unterminated ones.
pub fn fill_frame(text: &str, vars: &FrameVars) -> Result<String, String> {
    if !text.contains("{{") {
        return Ok(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        // Content runs to the first `}}` and may not contain braces.
        let matched = after.find(['{', '}']).filter(|&e| after[e..].starts_with("}}")).map(|e| (&after[..e], e));
        match matched {
            Some((inner, e)) => {
                let expr = inner.trim();
                let ok = !expr.is_empty()
                    && expr.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c.is_whitespace() || ".+-*/%(),".contains(c));
                out.push_str(&rest[..start]);
                if ok {
                    out.push_str(&fmt_num(eval_expr(expr, vars)?));
                } else {
                    out.push_str(&rest[start..start + 2 + e + 2]);
                }
                rest = &after[e + 2..];
            }
            None => {
                // Not a placeholder here: emit one `{` and rescan (so `{{{t}}}` -> `{0.5}` like the JS regex).
                out.push_str(&rest[..start + 1]);
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(t: f64) -> FrameVars {
        FrameVars { t, i: 3.0, n: 10.0, s: 0.25 }
    }
    fn ev(s: &str) -> f64 {
        eval_expr(s, &v(0.5)).unwrap()
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(ev("1+2*3"), 7.0);
        assert_eq!(ev("(1+2)*3"), 9.0);
        assert_eq!(ev("10/4"), 2.5);
        assert_eq!(ev("10%4"), 2.0);
        assert_eq!(ev("2*3%4"), 2.0);
        assert_eq!(ev("-2*3"), -6.0);
        assert_eq!(ev("2--3"), 5.0);
        assert_eq!(ev("+4"), 4.0);
        assert_eq!(ev(".5+0.25"), 0.75);
        assert_eq!(ev("  1 +  2 "), 3.0);
    }

    #[test]
    fn variables() {
        assert_eq!(ev("t*360"), 180.0);
        assert_eq!(ev("i"), 3.0);
        assert_eq!(ev("n-1"), 9.0);
        assert_eq!(ev("s*4"), 1.0);
        assert_eq!(ev("T*2"), 1.0);
        assert_eq!(ev("pi") * 1000.0, 3142.0); // rounded to 3 decimals
        assert_eq!(ev("pi*1000"), 3141.593);
    }

    #[test]
    fn functions() {
        assert_eq!(ev("sin(0)"), 0.0);
        assert_eq!(ev("cos(0)"), 1.0);
        assert_eq!(ev("abs(-3)"), 3.0);
        assert_eq!(ev("round(2.5)"), 3.0);
        assert_eq!(ev("round(-2.5)"), -2.0); // like Math.round
        assert_eq!(ev("floor(2.9)"), 2.0);
        assert_eq!(ev("ceil(2.1)"), 3.0);
        assert_eq!(ev("sqrt(16)"), 4.0);
        assert_eq!(ev("min(3,1,2)"), 1.0);
        assert_eq!(ev("max(3, 1, 2)"), 3.0);
        assert_eq!(ev("SIN(pi/2)"), 1.0);
        assert_eq!(ev("sin(t*2*pi)*20"), 0.0);
    }

    #[test]
    fn rounds_to_three_decimals() {
        assert_eq!(eval_expr("t", &v(1.0 / 3.0)).unwrap(), 0.333);
        assert_eq!(eval_expr("t", &v(2.0 / 3.0)).unwrap(), 0.667);
        assert_eq!(eval_expr("0-0", &v(0.0)).unwrap(), 0.0);
        assert_eq!(fill_frame("{{ -0 }}", &v(0.0)).unwrap(), "0");
    }

    #[test]
    fn errors_are_clear() {
        let e = |s: &str| eval_expr(s, &v(0.0)).unwrap_err();
        assert!(e("foo").contains("Unknown variable 'foo'"));
        assert!(e("foo(1)").contains("Unknown function 'foo'"));
        assert!(e("sin()").contains("takes 1 argument"));
        assert!(e("min()").contains("at least 1"));
        assert!(e("(1+2").contains("Missing )"));
        assert!(e("1+").contains("Unexpected end"));
        assert!(e("1 2").contains("trailing"));
        assert!(e("1 $ 2").contains("Unexpected character"));
        assert!(e("1.").contains("Bad number"));
        assert!(e("1/0").contains("not a finite"));
        assert!(e("sqrt(-1)").contains("not a finite"));
        assert!(e("*3").contains("Unexpected '*'"));
        assert!(e("").contains("Empty"));
        assert!(e("a1").contains("Unknown variable 'a'")); // digits are not part of names
    }

    #[test]
    fn fill_replaces_all_placeholders() {
        let s = fill_frame("rotate({{ t*360 }}deg) w={{i}} of {{ n }} {{s}}s", &v(0.5)).unwrap();
        assert_eq!(s, "rotate(180deg) w=3 of 10 0.25s");
        assert_eq!(fill_frame("no placeholders", &v(0.0)).unwrap(), "no placeholders");
    }

    #[test]
    fn fill_leaves_non_matching_braces() {
        let vars = v(0.5);
        for s in ["{{ }}", "{{}}", "{{ a:b }}", "{{ {x} }}", "{{ 'str' }}", "x {{ unterminated", "}} {{", "{{{{", "{ { t } }"] {
            assert_eq!(fill_frame(s, &vars).unwrap(), s, "{s}");
        }
        // Templates survive next to real content (CSS / handlebars-ish text with braces).
        assert_eq!(fill_frame("a{color:red} {{t}} b{margin:0}", &vars).unwrap(), "a{color:red} 0.5 b{margin:0}");
        assert_eq!(fill_frame("{{{t}}}", &vars).unwrap(), "{0.5}");
        assert_eq!(fill_frame("é{{t}}é", &vars).unwrap(), "é0.5é");
    }

    #[test]
    fn fill_propagates_errors() {
        assert!(fill_frame("{{ nope }}", &v(0.0)).unwrap_err().contains("Unknown variable"));
        assert!(fill_frame("{{ 1 + }}", &v(0.0)).is_err());
    }

    #[test]
    fn frame_vars() {
        let f = FrameVars::for_frame(5, 11, 10.0);
        assert_eq!((f.t, f.i, f.n, f.s), (0.5, 5.0, 11.0, 0.5));
        assert_eq!(FrameVars::for_frame(0, 1, 10.0).t, 0.0);
        assert_eq!(FrameVars::for_frame(23, 24, 12.0).t, 1.0);
    }
}
