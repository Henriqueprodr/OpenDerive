//! "Mistakes caught as you write": reads each settled line of working, checks it against the
//! line before, and returns a verdict (correct / incomplete,
//! domain, error nature slip|procedural|conceptual, verdict code, hint, explanation).

use crate::cas::{self, Ex, Statement};
use crate::model::{Element, ElementKind, Page, Rect, Verdict};
use crate::recognize::Reader;
use crate::segment::{self, Region};
use std::collections::HashMap;

pub const DOMAINS: [&str; 7] = ["arithmetic", "algebra", "calculus", "geometry", "trigonometry", "physics", "other"];
pub const MAX_RECHECKS_PER_GROUP: u32 = 12; // per-session recheck budget

/// deriveCode: INCOMPLETE / OK / CONCEPTUAL / ARITHMETIC / ALGEBRA / CALCULUS.
pub fn derive_code(correct: Option<bool>, domain: &str, nature: Option<&str>) -> String {
    match correct {
        None => "INCOMPLETE".into(),
        Some(true) => "OK".into(),
        Some(false) => {
            if nature == Some("conceptual") {
                return "CONCEPTUAL".into();
            }
            match domain {
                "arithmetic" => "ARITHMETIC".into(),
                "algebra" => "ALGEBRA".into(),
                "calculus" => "CALCULUS".into(),
                _ => "CONCEPTUAL".into(),
            }
        }
    }
}

/// coerceFacets: unknown domain -> other; a wrong answer with no nature -> conceptual.
pub fn coerce(domain: &str, nature: Option<&str>, correct: Option<bool>) -> (String, Option<String>) {
    let d = if DOMAINS.contains(&domain) { domain.to_string() } else { "other".into() };
    if correct != Some(false) {
        return (d, None);
    }
    let n = match nature {
        Some(n) if ["slip", "procedural", "conceptual"].contains(&n) => n.to_string(),
        _ => "conceptual".into(),
    };
    (d, Some(n))
}

pub fn classify_domain(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("d/d") || t.contains("f'") || t.contains("∫") || t.contains("lim") || t.contains("dy") {
        "calculus"
    } else if t.contains("sin") || t.contains("cos") || t.contains("tan") {
        "trigonometry"
    } else if t.chars().any(|c| c.is_ascii_alphabetic()) {
        "algebra"
    } else {
        "arithmetic"
    }
}

#[derive(Clone, Debug)]
pub enum LineKind {
    Def { name: String, var: String, body: Ex, prime: bool },
    Deriv { body: Ex, var: String, result: Ex },
    Stmt(Statement),
}

/// Recognise function definitions f(x)=..., derivatives f'(x)=... and d/dx(...)=...
pub fn classify_line(text: &str) -> Option<LineKind> {
    let t: String = text.replace(' ', "");
    let b = t.as_bytes();
    // f(x)=...  or f'(x)=...
    if b.len() > 5 && b[0].is_ascii_lowercase() && b[0] != b'd' {
        let prime = b[1] == b'\'';
        let o = if prime { 2 } else { 1 };
        if b.len() > o + 4 && b[o] == b'(' && b[o + 1].is_ascii_lowercase() && b[o + 2] == b')' && b[o + 3] == b'=' {
            let body = cas::parse(&t[o + 4..]).ok()?;
            return Some(LineKind::Def { name: (b[0] as char).to_string(), var: (b[o + 1] as char).to_string(), body, prime });
        }
    }
    // d/dx(...)=...
    if let Some(rest) = t.strip_prefix("d/d") {
        let var = rest.chars().next()?.to_string();
        let rest = &rest[1..];
        let eq = rest.rfind('=')?;
        let body = cas::parse(&rest[..eq]).ok()?;
        let result = cas::parse(&rest[eq + 1..]).ok()?;
        return Some(LineKind::Deriv { body, var, result });
    }
    cas::parse_statement(&t).ok().map(LineKind::Stmt)
}

pub struct Check {
    pub correct: Option<bool>,
    pub domain: String,
    pub nature: Option<String>,
    pub hint: Option<String>,
    pub explanation: Option<String>,
    pub latex: String,
}

fn terms(e: &Ex, sign: f64, out: &mut Vec<(f64, Ex)>) {
    match e {
        Ex::Add(a, b) => {
            terms(a, sign, out);
            terms(b, sign, out);
        }
        Ex::Sub(a, b) => {
            terms(a, sign, out);
            terms(b, -sign, out);
        }
        Ex::Neg(a) => terms(a, -sign, out),
        o => out.push((sign, o.clone())),
    }
}

fn rebuild(ts: &[(f64, Ex)]) -> Ex {
    let mut it = ts.iter();
    let Some(first) = it.next() else { return Ex::Num(0.0) };
    let mut acc = if first.0 < 0.0 { Ex::Neg(Box::new(first.1.clone())) } else { first.1.clone() };
    for (s, t) in it {
        acc = if *s < 0.0 { Ex::Sub(Box::new(acc), Box::new(t.clone())) } else { Ex::Add(Box::new(acc), Box::new(t.clone())) };
    }
    acc
}

/// Would flipping the sign of one term make the step right? (the classic "moved a term
/// without changing its sign" procedural error)
fn sign_slip(prev: &cas::Solutions, cur: &Statement) -> Option<String> {
    let rhs = cur.rhs.as_ref()?;
    for side in 0..2 {
        let e = if side == 0 { &cur.lhs } else { rhs };
        let mut ts = vec![];
        terms(e, 1.0, &mut ts);
        if ts.len() < 2 {
            continue;
        }
        for i in 0..ts.len() {
            let mut t2 = ts.clone();
            t2[i].0 = -t2[i].0;
            let ne = rebuild(&t2);
            let st = if side == 0 {
                Statement { lhs: ne, rhs: Some(rhs.clone()), lhs_text: String::new(), rhs_text: String::new() }
            } else {
                Statement { lhs: cur.lhs.clone(), rhs: Some(ne), lhs_text: String::new(), rhs_text: String::new() }
            };
            let (_, s) = cas::solve(&st);
            if cas::same_solutions(prev, &s) == Some(true) {
                return Some(cas::to_text(&ts[i].1));
            }
        }
    }
    None
}

fn latex_of(text: &str) -> String {
    match cas::parse_statement(text) {
        Ok(st) => match &st.rhs {
            Some(r) => format!("{} = {}", cas::to_latex(&st.lhs), cas::to_latex(r)),
            None => cas::to_latex(&st.lhs),
        },
        Err(_) => text.to_string(),
    }
}

/// Check one line against the previous maths line (and known function definitions).
pub fn check_line(prev: Option<&LineKind>, cur: &LineKind, cur_text: &str, defs: &HashMap<String, (String, Ex)>) -> Check {
    let domain = classify_domain(cur_text).to_string();
    let latex = latex_of(cur_text);
    let mk = |correct: Option<bool>, nature: Option<&str>, hint: Option<String>, expl: Option<String>, dom: &str| {
        let (d, n) = coerce(dom, nature, correct);
        Check { correct, domain: d, nature: n, hint, explanation: expl, latex: latex.clone() }
    };
    match cur {
        LineKind::Def { name, var, body, prime } => {
            if *prime {
                if let Some((v0, f)) = defs.get(name) {
                    let d = cas::simplify(&cas::diff(f, v0));
                    let mut env_ok = true;
                    for env in cas::sample_envs(&[var.clone()], 16, 3) {
                        let mut e2 = env.clone();
                        e2.insert(v0.clone(), env[var]);
                        let (want, got) = (cas::deriv_at(f, v0, &e2), cas::eval(body, &env));
                        if want.is_finite() && got.is_finite() && (want - got).abs() > 1e-3 * (1.0 + want.abs()) {
                            env_ok = false;
                            break;
                        }
                    }
                    return if env_ok {
                        mk(Some(true), None, None, None, "calculus")
                    } else {
                        mk(
                            Some(false),
                            Some("procedural"),
                            Some("Differentiate term by term: multiply by the power, then lower it by one.".into()),
                            Some(format!("{name}'({var}) should be {}.", cas::to_text(&d))),
                            "calculus",
                        )
                    };
                }
                return mk(None, None, None, None, "calculus");
            }
            mk(Some(true), None, None, None, &domain)
        }
        LineKind::Deriv { body, var, result } => {
            let d = cas::simplify(&cas::diff(body, var));
            match cas::equivalent(&d, result) {
                Some(true) => mk(Some(true), None, None, None, "calculus"),
                Some(false) => mk(
                    Some(false),
                    Some("procedural"),
                    Some("Check each term with the power rule: d/dx xⁿ = n·xⁿ⁻¹.".into()),
                    Some(format!("The derivative is {}.", cas::to_text(&d))),
                    "calculus",
                ),
                None => mk(None, None, None, None, "calculus"),
            }
        }
        LineKind::Stmt(st) => {
            // continuation "= ..." or bare expression after an expression: equivalence
            if st.rhs.is_none() {
                let prev_expr = match prev {
                    Some(LineKind::Stmt(p)) => Some(p.rhs.clone().unwrap_or_else(|| p.lhs.clone())),
                    _ => None,
                };
                if let Some(pe) = prev_expr {
                    return match cas::equivalent(&pe, &st.lhs) {
                        Some(true) => mk(Some(true), None, None, None, &domain),
                        Some(false) => mk(
                            Some(false),
                            Some("slip"),
                            Some("This isn't equal to the line above. Expand or simplify again carefully.".into()),
                            None,
                            &domain,
                        ),
                        None => mk(None, None, None, None, &domain),
                    };
                }
                // a lone number line: evaluate if purely numeric (nothing to check)
                return mk(None, None, None, None, &domain);
            }
            let (_, sols) = cas::solve(st);
            // arithmetic statement: both sides numbers
            let mut vs = vec![];
            cas::vars(&st.lhs, &mut vs);
            if let Some(r) = &st.rhs {
                cas::vars(r, &mut vs);
            }
            if vs.is_empty() {
                let l = cas::eval(&st.lhs, &Default::default());
                let r = cas::eval(st.rhs.as_ref().unwrap(), &Default::default());
                if (l - r).abs() < 1e-9 * (1.0 + l.abs()) {
                    return mk(Some(true), None, None, None, "arithmetic");
                }
                // A number line that follows an equation may be its solution "x = 5" written as "5"
                let near = (l - r).abs() <= 1.0 || (l - r).abs() == 10.0 || ((l - r) / r.abs().max(1.0)).abs() < 0.1;
                return mk(
                    Some(false),
                    Some(if near { "slip" } else { "procedural" }),
                    Some(format!("Check the arithmetic: {} is {}.", st.lhs_text, cas::fmt_num(l))),
                    None,
                    "arithmetic",
                );
            }
            let prev_sols = match prev {
                Some(LineKind::Stmt(p)) if p.rhs.is_some() => Some(cas::solve(p).1),
                _ => None,
            };
            match prev_sols {
                None => {
                    // first line of working: we can only tell whether it can be solved
                    match sols {
                        cas::Solutions::Empty => mk(
                            Some(false),
                            Some("conceptual"),
                            Some("This equation has no solution. Check how you set it up.".into()),
                            None,
                            &domain,
                        ),
                        _ => mk(Some(true), None, None, None, &domain),
                    }
                }
                Some(ps) => match cas::same_solutions(&ps, &sols) {
                    Some(true) => mk(Some(true), None, None, None, &domain),
                    Some(false) => {
                        if let Some(term) = sign_slip(&ps, st) {
                            mk(
                                Some(false),
                                Some("procedural"),
                                Some(format!("When {term} moves to the other side of =, its sign changes.")),
                                Some(format!("Subtract instead of adding: undo +{term} on both sides.")),
                                &domain,
                            )
                        } else {
                            let want = match &ps {
                                cas::Solutions::Roots(r) => format!("The line above gives {}.", r.iter().map(|x| cas::fmt_num(*x)).collect::<Vec<_>>().join(", ")),
                                _ => String::new(),
                            };
                            mk(
                                Some(false),
                                Some("conceptual"),
                                Some("This step changes the answer. Do the same thing to both sides.".into()),
                                if want.is_empty() { None } else { Some(want) },
                                &domain,
                            )
                        }
                    }
                    None => mk(None, None, None, None, &domain),
                },
            }
        }
    }
}

pub fn region_strokes(page: &Page, r: &Region) -> Vec<Vec<(f32, f32)>> {
    page.elements
        .iter()
        .filter(|e| r.ids.contains(&e.id))
        .filter_map(|e| match &e.kind {
            ElementKind::Stroke { pts, .. } => Some(pts.iter().map(|p| (p.x, p.y)).collect()),
            ElementKind::Shape { a, b, .. } => Some(vec![*a, *b]),
            _ => None,
        })
        .collect()
}

/// Run the whole pipeline for a page. `ai_texts` overrides local reading for groups the
/// cloud model has already read.
pub fn analyse_page(page: &Page, reader: &Reader, ai_texts: &HashMap<String, String>) -> (Vec<Verdict>, HashMap<String, String>) {
    let regions = segment::segment(&page.elements);
    let mut verdicts = vec![];
    let mut texts = HashMap::new();
    let mut defs: HashMap<String, (String, Ex)> = HashMap::new();
    let mut prev: Option<LineKind> = None;
    let mut prev_bottom = f32::MIN;
    for r in &regions {
        let key = r.key();
        let text = if let Some(t) = ai_texts.get(&key) {
            t.clone()
        } else {
            let strokes = region_strokes(page, r);
            reader.read_line(&strokes).0
        };
        texts.insert(key.clone(), text.clone());
        // a big vertical gap starts a new piece of working
        if r.bounds.y - prev_bottom > 3.0 * r.bounds.h.max(40.0) {
            prev = None;
        }
        prev_bottom = r.bounds.bottom();
        let Some(kind) = classify_line(&text) else {
            verdicts.push(Verdict {
                group_key: key,
                element_ids: r.ids.clone(),
                bounds: r.bounds.clone(),
                text: text.clone(),
                latex: text.clone(),
                correct: None,
                domain: "other".into(),
                error_nature: None,
                code: "INCOMPLETE".into(),
                hint: None,
                explanation: None,
                source: "offline".into(),
            });
            continue;
        };
        let c = check_line(prev.as_ref(), &kind, &text, &defs);
        if let LineKind::Def { name, var, body, prime: false } = &kind {
            defs.insert(name.clone(), (var.clone(), body.clone()));
        }
        let code = derive_code(c.correct, &c.domain, c.nature.as_deref());
        verdicts.push(Verdict {
            group_key: key,
            element_ids: r.ids.clone(),
            bounds: r.bounds.clone(),
            text,
            latex: c.latex,
            correct: c.correct,
            domain: c.domain,
            error_nature: c.nature,
            code,
            hint: c.hint,
            explanation: c.explanation,
            source: if ai_texts.is_empty() { "offline".into() } else { "claude".into() },
        });
        // keep comparing against the last good line so one slip doesn't cascade
        if c.correct != Some(false) {
            prev = Some(kind);
        }
    }
    (verdicts, texts)
}

/// Demo page content: synthetic handwriting of a worked solution with one sign error,
/// used by the onboarding lesson.
pub fn demo_working(x: f32, y: f32) -> Vec<Element> {
    let mut out = vec![];
    let lines = ["2(x+3)+2x=26", "4x+6=26", "4x=26+6"];
    let mut t = crate::model::now_ms() - 60_000.0;
    for (i, l) in lines.iter().enumerate() {
        for s in crate::recognize::write_text(l, x, y + i as f32 * 72.0, 44.0, 11 + i as u32 * 7) {
            let pts = s
                .iter()
                .enumerate()
                .map(|(k, p)| crate::model::Pt { x: p.0, y: p.1, p: 0.5, t: t + k as f64 * 8.0 })
                .collect();
            let mut e = Element::new(0.0, 0.0, ElementKind::Stroke { pts, style: crate::model::PenStyle::Pen, color: [20, 20, 20, 255], width: 3.2 });
            e.created = t;
            e.modified = t + 300.0;
            t += 400.0;
            out.push(e);
        }
        t += 3000.0;
    }
    out
}

pub fn bounds_union(rs: &[Rect]) -> Option<Rect> {
    let mut it = rs.iter();
    let f = it.next()?.clone();
    Some(it.fold(f, |a, b| a.union(b)))
}
