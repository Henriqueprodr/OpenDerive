//! Small computer-algebra core: parse maths written the way students write it
//! (implicit multiplication, ^ powers, sin/cos/ln/sqrt...), evaluate, print LaTeX.
//! Used by the step checker, graphs and practice exams.

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    Num(f64),
    Var(String),
    Neg(Box<Ex>),
    Add(Box<Ex>, Box<Ex>),
    Sub(Box<Ex>, Box<Ex>),
    Mul(Box<Ex>, Box<Ex>),
    Div(Box<Ex>, Box<Ex>),
    Pow(Box<Ex>, Box<Ex>),
    Call(String, Vec<Ex>),
    Fact(Box<Ex>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Op(char),
}

const FUNCS: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "ln", "log", "exp", "sqrt", "abs", "sec", "csc", "cot", "floor", "ceil", "sign",
];

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let s = s
        .replace('×', "*")
        .replace('·', "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace('–', "-")
        .replace("**", "^")
        .replace('π', "pi")
        .replace('θ', "theta")
        .replace('²', "^2")
        .replace('³', "^3")
        .replace('√', "sqrt");
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() || c == '\\' {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < cs.len() && cs[i + 1].is_ascii_digit()) {
            let st = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            let t: String = cs[st..i].iter().collect();
            out.push(Tok::Num(t.parse().map_err(|_| format!("bad number {t}"))?));
            continue;
        }
        if c.is_alphabetic() {
            let st = i;
            while i < cs.len() && cs[i].is_alphabetic() {
                i += 1;
            }
            let word: String = cs[st..i].iter().collect();
            // split a run of letters into known names and single-letter variables (xy -> x*y)
            let mut w = word.as_str();
            while !w.is_empty() {
                let mut matched = false;
                for name in FUNCS.iter().chain(["pi", "theta", "frac", "left", "right", "cdot", "times"].iter()) {
                    if w.starts_with(name) {
                        match *name {
                            "left" | "right" | "frac" => {}
                            "cdot" | "times" => out.push(Tok::Op('*')),
                            _ => out.push(Tok::Id(name.to_string())),
                        }
                        w = &w[name.len()..];
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    let ch = w.chars().next().unwrap();
                    out.push(Tok::Id(ch.to_string()));
                    w = &w[ch.len_utf8()..];
                }
            }
            continue;
        }
        if "+-*/^()=,!<>{}[]|'".contains(c) {
            let c2 = match c {
                '{' | '[' => '(',
                '}' | ']' => ')',
                _ => c,
            };
            out.push(Tok::Op(c2));
            i += 1;
            continue;
        }
        return Err(format!("unexpected '{c}'"));
    }
    Ok(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Op(c)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<Ex, String> {
        let mut l = self.term()?;
        loop {
            if self.eat('+') {
                l = Ex::Add(Box::new(l), Box::new(self.term()?));
            } else if self.eat('-') {
                l = Ex::Sub(Box::new(l), Box::new(self.term()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn starts_atom(&self) -> bool {
        matches!(self.peek(), Some(Tok::Num(_)) | Some(Tok::Id(_)) | Some(Tok::Op('(')) | Some(Tok::Op('|')))
    }
    fn term(&mut self) -> Result<Ex, String> {
        let mut l = self.unary()?;
        loop {
            if self.eat('*') {
                l = Ex::Mul(Box::new(l), Box::new(self.unary()?));
            } else if self.eat('/') {
                l = Ex::Div(Box::new(l), Box::new(self.unary()?));
            } else if self.starts_atom() {
                // implicit multiplication: 2x, 2(x+3), (a)(b), x sin x
                l = Ex::Mul(Box::new(l), Box::new(self.power()?));
            } else {
                return Ok(l);
            }
        }
    }
    fn unary(&mut self) -> Result<Ex, String> {
        if self.eat('-') {
            return Ok(Ex::Neg(Box::new(self.unary()?)));
        }
        if self.eat('+') {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<Ex, String> {
        let mut b = self.postfix()?;
        if self.eat('^') {
            let e = self.unary_pow()?;
            b = Ex::Pow(Box::new(b), Box::new(e));
        }
        Ok(b)
    }
    fn unary_pow(&mut self) -> Result<Ex, String> {
        if self.eat('-') {
            return Ok(Ex::Neg(Box::new(self.unary_pow()?)));
        }
        self.power()
    }
    fn postfix(&mut self) -> Result<Ex, String> {
        let mut a = self.atom()?;
        while self.eat('!') {
            a = Ex::Fact(Box::new(a));
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Ex, String> {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.i += 1;
                Ok(Ex::Num(n))
            }
            Some(Tok::Id(id)) => {
                self.i += 1;
                if FUNCS.contains(&id.as_str()) {
                    // sin^2 x, sin(x), sin x
                    let mut pw = None;
                    if self.eat('^') {
                        pw = Some(self.atom()?);
                    }
                    let arg = if self.eat('(') {
                        let mut args = vec![self.expr()?];
                        while self.eat(',') {
                            args.push(self.expr()?);
                        }
                        if !self.eat(')') {
                            return Err("missing )".into());
                        }
                        args
                    } else {
                        vec![self.power()?]
                    };
                    let call = Ex::Call(id, arg);
                    return Ok(match pw {
                        Some(p) => Ex::Pow(Box::new(call), Box::new(p)),
                        None => call,
                    });
                }
                if id == "pi" {
                    return Ok(Ex::Num(std::f64::consts::PI));
                }
                Ok(Ex::Var(id))
            }
            Some(Tok::Op('(')) => {
                self.i += 1;
                let e = self.expr()?;
                if !self.eat(')') {
                    return Err("missing )".into());
                }
                Ok(e)
            }
            Some(Tok::Op('|')) => {
                self.i += 1;
                let e = self.expr()?;
                if !self.eat('|') {
                    return Err("missing |".into());
                }
                Ok(Ex::Call("abs".into(), vec![e]))
            }
            other => Err(format!("unexpected {:?}", other)),
        }
    }
}

pub fn parse(s: &str) -> Result<Ex, String> {
    let t = tokenize(s)?;
    if t.is_empty() {
        return Err("empty".into());
    }
    let mut p = P { t, i: 0 };
    let e = p.expr()?;
    if p.i != p.t.len() {
        return Err(format!("unexpected {:?}", p.t[p.i]));
    }
    Ok(e)
}

pub type Env = HashMap<String, f64>;

fn gamma_fact(n: f64) -> f64 {
    if n < 0.0 || n > 170.0 {
        return f64::NAN;
    }
    let mut r = 1.0;
    let mut k = 2.0;
    while k <= n.floor() {
        r *= k;
        k += 1.0;
    }
    r
}

pub fn eval(e: &Ex, env: &Env) -> f64 {
    match e {
        Ex::Num(n) => *n,
        Ex::Var(v) => match v.as_str() {
            "e" if !env.contains_key("e") => std::f64::consts::E,
            _ => *env.get(v).unwrap_or(&f64::NAN),
        },
        Ex::Neg(a) => -eval(a, env),
        Ex::Add(a, b) => eval(a, env) + eval(b, env),
        Ex::Sub(a, b) => eval(a, env) - eval(b, env),
        Ex::Mul(a, b) => eval(a, env) * eval(b, env),
        Ex::Div(a, b) => eval(a, env) / eval(b, env),
        Ex::Pow(a, b) => eval(a, env).powf(eval(b, env)),
        Ex::Fact(a) => gamma_fact(eval(a, env)),
        Ex::Call(f, args) => {
            let x = args.first().map(|a| eval(a, env)).unwrap_or(f64::NAN);
            match f.as_str() {
                "sin" => x.sin(),
                "cos" => x.cos(),
                "tan" => x.tan(),
                "asin" => x.asin(),
                "acos" => x.acos(),
                "atan" => x.atan(),
                "sinh" => x.sinh(),
                "cosh" => x.cosh(),
                "tanh" => x.tanh(),
                "ln" => x.ln(),
                "log" => {
                    if args.len() > 1 {
                        eval(&args[1], env).ln() / x.ln()
                    } else {
                        x.log10()
                    }
                }
                "exp" => x.exp(),
                "sqrt" => x.sqrt(),
                "abs" => x.abs(),
                "sec" => 1.0 / x.cos(),
                "csc" => 1.0 / x.sin(),
                "cot" => 1.0 / x.tan(),
                "floor" => x.floor(),
                "ceil" => x.ceil(),
                "sign" => x.signum(),
                _ => f64::NAN,
            }
        }
    }
}

pub fn vars(e: &Ex, out: &mut Vec<String>) {
    match e {
        Ex::Var(v) => {
            if v != "e" && !out.contains(v) {
                out.push(v.clone())
            }
        }
        Ex::Num(_) => {}
        Ex::Neg(a) | Ex::Fact(a) => vars(a, out),
        Ex::Add(a, b) | Ex::Sub(a, b) | Ex::Mul(a, b) | Ex::Div(a, b) | Ex::Pow(a, b) => {
            vars(a, out);
            vars(b, out);
        }
        Ex::Call(_, args) => {
            for a in args {
                vars(a, out)
            }
        }
    }
}

fn prec(e: &Ex) -> u8 {
    match e {
        Ex::Add(..) | Ex::Sub(..) => 1,
        Ex::Mul(..) | Ex::Div(..) => 2,
        Ex::Neg(..) => 3,
        Ex::Pow(..) => 4,
        _ => 5,
    }
}

pub fn to_latex(e: &Ex) -> String {
    let wrap = |x: &Ex, p: u8| {
        let s = to_latex(x);
        if prec(x) < p { format!("\\left({s}\\right)") } else { s }
    };
    match e {
        Ex::Num(n) => fmt_num(*n),
        Ex::Var(v) => {
            if v == "theta" {
                "\\theta".into()
            } else {
                v.clone()
            }
        }
        Ex::Neg(a) => format!("-{}", wrap(a, 3)),
        Ex::Add(a, b) => format!("{} + {}", to_latex(a), wrap(b, 1)),
        Ex::Sub(a, b) => format!("{} - {}", to_latex(a), wrap(b, 2)),
        Ex::Mul(a, b) => {
            let (l, r) = (wrap(a, 2), wrap(b, 2));
            let need_dot = matches!(**b, Ex::Num(_)) || (matches!(**a, Ex::Num(_)) && matches!(**b, Ex::Neg(_)));
            if need_dot { format!("{l} \\cdot {r}") } else { format!("{l}{r}") }
        }
        Ex::Div(a, b) => format!("\\frac{{{}}}{{{}}}", to_latex(a), to_latex(b)),
        Ex::Pow(a, b) => format!("{}^{{{}}}", wrap(a, 5), to_latex(b)),
        Ex::Fact(a) => format!("{}!", wrap(a, 5)),
        Ex::Call(f, args) => {
            let inner: Vec<String> = args.iter().map(to_latex).collect();
            match f.as_str() {
                "sqrt" => format!("\\sqrt{{{}}}", inner.join(",")),
                "abs" => format!("\\left|{}\\right|", inner.join(",")),
                _ => format!("\\{}\\left({}\\right)", f, inner.join(",")),
            }
        }
    }
}

pub fn fmt_num(n: f64) -> String {
    if n.is_nan() {
        return "undefined".into();
    }
    if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
        return format!("{}", n.round() as i64);
    }
    let s = format!("{:.4}", n);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Expression to plain text with tidy formatting.
pub fn to_text(e: &Ex) -> String {
    let wrap = |x: &Ex, p: u8| {
        let s = to_text(x);
        if prec(x) < p { format!("({s})") } else { s }
    };
    match e {
        Ex::Num(n) => fmt_num(*n),
        Ex::Var(v) => v.clone(),
        Ex::Neg(a) => format!("-{}", wrap(a, 3)),
        Ex::Add(a, b) => format!("{} + {}", to_text(a), wrap(b, 1)),
        Ex::Sub(a, b) => format!("{} - {}", to_text(a), wrap(b, 2)),
        Ex::Mul(a, b) => {
            let (l, r) = (wrap(a, 2), wrap(b, 2));
            if matches!(**b, Ex::Num(_)) { format!("{l}*{r}") } else { format!("{l}{r}") }
        }
        Ex::Div(a, b) => format!("{}/{}", wrap(a, 3), wrap(b, 3)),
        Ex::Pow(a, b) => format!("{}^{}", wrap(a, 5), wrap(b, 5)),
        Ex::Fact(a) => format!("{}!", wrap(a, 5)),
        Ex::Call(f, args) => format!("{}({})", f, args.iter().map(to_text).collect::<Vec<_>>().join(", ")),
    }
}

/// Numerical derivative d/dv at env (central difference).
pub fn deriv_at(e: &Ex, v: &str, env: &Env) -> f64 {
    let x = *env.get(v).unwrap_or(&0.0);
    let h = 1e-5 * (1.0 + x.abs());
    let mut a = env.clone();
    a.insert(v.into(), x + h);
    let mut b = env.clone();
    b.insert(v.into(), x - h);
    (eval(e, &a) - eval(e, &b)) / (2.0 * h)
}

/// Symbolic derivative (used for practice-exam answers and worked solutions).
pub fn diff(e: &Ex, v: &str) -> Ex {
    use Ex::*;
    let b = |x: Ex| Box::new(x);
    match e {
        Num(_) => Num(0.0),
        Var(x) => Num(if x == v { 1.0 } else { 0.0 }),
        Neg(a) => Neg(b(diff(a, v))),
        Add(x, y) => Add(b(diff(x, v)), b(diff(y, v))),
        Sub(x, y) => Sub(b(diff(x, v)), b(diff(y, v))),
        Mul(x, y) => Add(b(Mul(b(diff(x, v)), y.clone())), b(Mul(x.clone(), b(diff(y, v))))),
        Div(x, y) => Div(b(Sub(b(Mul(b(diff(x, v)), y.clone())), b(Mul(x.clone(), b(diff(y, v)))))), b(Pow(y.clone(), b(Num(2.0))))),
        Pow(x, y) => {
            let mut vs = vec![];
            vars(y, &mut vs);
            if !vs.contains(&v.to_string()) {
                // power rule: n x^(n-1) x'
                Mul(b(Mul(y.clone(), b(Pow(x.clone(), b(Sub(y.clone(), b(Num(1.0)))))))), b(diff(x, v)))
            } else {
                // d(a^b) = a^b (b' ln a + b a'/a)
                Mul(b(e.clone()), b(Add(b(Mul(b(diff(y, v)), b(Call("ln".into(), vec![(**x).clone()])))), b(Div(b(Mul(y.clone(), b(diff(x, v)))), x.clone())))))
            }
        }
        Fact(_) => Num(f64::NAN),
        Call(f, args) => {
            let a = args[0].clone();
            let da = diff(&a, v);
            let outer = match f.as_str() {
                "sin" => Call("cos".into(), vec![a]),
                "cos" => Neg(b(Call("sin".into(), vec![a]))),
                "tan" => Pow(b(Call("sec".into(), vec![a])), b(Num(2.0))),
                "ln" => Div(b(Num(1.0)), b(a)),
                "exp" => Call("exp".into(), vec![a]),
                "sqrt" => Div(b(Num(1.0)), b(Mul(b(Num(2.0)), b(Call("sqrt".into(), vec![a]))))),
                _ => return Num(f64::NAN),
            };
            Mul(b(outer), b(da))
        }
    }
}

/// Light simplification for display.
pub fn simplify(e: &Ex) -> Ex {
    use Ex::*;
    let b = |x: Ex| Box::new(x);
    match e {
        Add(x, y) => match (simplify(x), simplify(y)) {
            (Num(a), Num(c)) => Num(a + c),
            (Num(z), o) | (o, Num(z)) if z == 0.0 => o,
            (l, Neg(r)) => Sub(b(l), r),
            (l, r) => Add(b(l), b(r)),
        },
        Sub(x, y) => match (simplify(x), simplify(y)) {
            (Num(a), Num(c)) => Num(a - c),
            (l, Num(z)) if z == 0.0 => l,
            (Num(z), r) if z == 0.0 => Neg(b(r)),
            (l, r) => Sub(b(l), b(r)),
        },
        Mul(x, y) => match (simplify(x), simplify(y)) {
            (Num(a), Num(c)) => Num(a * c),
            (Num(z), _) | (_, Num(z)) if z == 0.0 => Num(0.0),
            (Num(o), r) if o == 1.0 => r,
            (l, Num(o)) if o == 1.0 => l,
            (l, Num(c)) => Mul(b(Num(c)), b(l)),
            (Num(a), Mul(p, q)) if matches!(*p, Num(_)) => {
                if let Num(c) = *p { Mul(b(Num(a * c)), q) } else { unreachable!() }
            }
            (l, r) => Mul(b(l), b(r)),
        },
        Div(x, y) => match (simplify(x), simplify(y)) {
            (Num(a), Num(c)) if c != 0.0 && (a / c).fract() == 0.0 => Num(a / c),
            (l, Num(o)) if o == 1.0 => l,
            (l, r) => Div(b(l), b(r)),
        },
        Pow(x, y) => match (simplify(x), simplify(y)) {
            (_, Num(z)) if z == 0.0 => Num(1.0),
            (l, Num(o)) if o == 1.0 => l,
            (Num(a), Num(c)) => Num(a.powf(c)),
            (l, r) => Pow(b(l), b(r)),
        },
        Neg(x) => match simplify(x) {
            Num(a) => Num(-a),
            Neg(i) => *i,
            o => Neg(b(o)),
        },
        Call(f, a) => Call(f.clone(), a.iter().map(simplify).collect()),
        o => o.clone(),
    }
}

/// An equation `lhs = rhs` (or a bare expression when rhs is None).
#[derive(Clone, Debug)]
pub struct Statement {
    pub lhs: Ex,
    pub rhs: Option<Ex>,
    pub lhs_text: String,
    pub rhs_text: String,
}

pub fn parse_statement(s: &str) -> Result<Statement, String> {
    let s = s.trim().trim_end_matches('.').trim();
    let parts: Vec<&str> = s.split('=').collect();
    match parts.len() {
        1 => Ok(Statement { lhs: parse(parts[0])?, rhs: None, lhs_text: parts[0].trim().into(), rhs_text: String::new() }),
        2 if parts[0].trim().is_empty() => Ok(Statement { lhs: parse(parts[1])?, rhs: None, lhs_text: parts[1].trim().into(), rhs_text: "(continues)".into() }),
        _ => {
            let l = parts[0];
            let r = parts[parts.len() - 1];
            Ok(Statement { lhs: parse(l)?, rhs: Some(parse(r)?), lhs_text: l.trim().into(), rhs_text: r.trim().into() })
        }
    }
}

/// Sample points used for equivalence tests.
pub fn sample_envs(vs: &[String], n: usize, seed: u64) -> Vec<Env> {
    let mut s = seed.max(1);
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % 10_000) as f64 / 10_000.0
    };
    (0..n)
        .map(|_| {
            vs.iter().map(|v| (v.clone(), 0.3 + rnd() * 3.4 * if rnd() > 0.5 { 1.0 } else { -1.0 })).collect()
        })
        .collect()
}

/// Are two expressions equal for all values of their variables (numerically)?
pub fn equivalent(a: &Ex, b: &Ex) -> Option<bool> {
    let mut vs = vec![];
    vars(a, &mut vs);
    vars(b, &mut vs);
    let mut ok = 0;
    for env in sample_envs(&vs, 24, 7) {
        let (x, y) = (eval(a, &env), eval(b, &env));
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        ok += 1;
        if (x - y).abs() > 1e-6 * (1.0 + x.abs().max(y.abs())) {
            return Some(false);
        }
    }
    if ok >= 3 { Some(true) } else { None }
}

/// Real roots of f(v) = 0 in [-lim, lim] by sampling + bisection.
pub fn roots(f: &Ex, v: &str, lim: f64) -> Vec<f64> {
    let n = 4000;
    let mut env = Env::new();
    let mut out: Vec<f64> = vec![];
    let mut px = -lim;
    env.insert(v.into(), px);
    let mut py = eval(f, &env);
    for i in 1..=n {
        let x = -lim + 2.0 * lim * i as f64 / n as f64;
        env.insert(v.into(), x);
        let y = eval(f, &env);
        if y == 0.0 {
            out.push(x);
        } else if py.is_finite() && y.is_finite() && py.signum() != y.signum() {
            let (mut a, mut b, mut fa) = (px, x, py);
            for _ in 0..80 {
                let m = 0.5 * (a + b);
                env.insert(v.into(), m);
                let fm = eval(f, &env);
                if fm.signum() == fa.signum() {
                    a = m;
                    fa = fm;
                } else {
                    b = m;
                }
            }
            let r = 0.5 * (a + b);
            env.insert(v.into(), r);
            // reject poles (sign change through infinity)
            if eval(f, &env).abs() < 1e-6 * (1.0 + py.abs().min(y.abs())) {
                out.push(r);
            }
        }
        px = x;
        py = y;
    }
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    out
}

/// Solution set of an equation in one variable: Identity, None, or a list of roots.
#[derive(Clone, Debug, PartialEq)]
pub enum Solutions {
    Identity,
    Empty,
    Roots(Vec<f64>),
    Unknown,
}

pub fn solve(st: &Statement) -> (Option<String>, Solutions) {
    let Some(r) = &st.rhs else { return (None, Solutions::Unknown) };
    let f = Ex::Sub(Box::new(st.lhs.clone()), Box::new(r.clone()));
    let mut vs = vec![];
    vars(&f, &mut vs);
    if vs.is_empty() {
        let v = eval(&f, &Env::new());
        return (None, if v.abs() < 1e-9 { Solutions::Identity } else { Solutions::Empty });
    }
    if vs.len() > 1 {
        return (None, Solutions::Unknown);
    }
    let v = vs[0].clone();
    if equivalent(&st.lhs, r) == Some(true) {
        return (Some(v), Solutions::Identity);
    }
    let rs = roots(&f, &v, 1000.0);
    (Some(v), if rs.is_empty() { Solutions::Empty } else { Solutions::Roots(rs) })
}

pub fn same_solutions(a: &Solutions, b: &Solutions) -> Option<bool> {
    match (a, b) {
        (Solutions::Unknown, _) | (_, Solutions::Unknown) => None,
        (Solutions::Roots(x), Solutions::Roots(y)) => {
            if x.len() != y.len() {
                return Some(false);
            }
            Some(x.iter().zip(y).all(|(p, q)| (p - q).abs() < 1e-4 * (1.0 + p.abs())))
        }
        (p, q) => Some(p == q),
    }
}
