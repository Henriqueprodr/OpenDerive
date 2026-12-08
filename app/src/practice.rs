//! Practice exams from your notes. Offline, OpenDerive detects the topics in the notebook and
//! builds fresh questions from topic generators, each with a worked solution; with an AI
//! connection the request ({count, questionTypes, totalMarks, includeSolutions,
//! topics | customPrompt}) goes to the model instead (ai.rs).

use crate::cas;

pub const QUESTION_TYPES: [(&str, &str); 5] = [
    ("short-answer", "Short answer"),
    ("multiple-choice", "Multiple choice"),
    ("multi-select", "Multi-select"),
    ("true-false", "True / false"),
    ("fill-in-blank", "Fill in the blank"),
];
pub const GENERATION_TIMEOUT_S: u64 = 120;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Problem {
    pub topic: String,
    pub kind: String,
    pub question: String,
    pub options: Vec<String>,
    pub answer: String,
    pub correct_options: Vec<usize>,
    pub solution: Vec<String>,
    pub marks: u32,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub topics: Vec<String>,
    pub counts: Vec<(String, u32)>,
    pub total_marks: Option<u32>,
    pub include_solutions: bool,
    pub custom_prompt: String,
    pub seed: u64,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
    fn nz(&mut self, lo: i64, hi: i64) -> i64 {
        loop {
            let v = self.int(lo, hi);
            if v != 0 {
                return v;
            }
        }
    }
}

/// A raw question: statement, numeric/text answer, plausible wrong answers, solution steps.
struct Raw {
    q: String,
    a: String,
    wrong: Vec<String>,
    steps: Vec<String>,
    claim_true: String,
    claim_false: String,
    blank: String,
}

fn signed(n: i64) -> String {
    if n < 0 { format!("- {}", -n) } else { format!("+ {n}") }
}

fn gen_raw(topic: &str, r: &mut Rng) -> Raw {
    match topic {
        "calculus" => match r.int(0, 2) {
            0 => {
                let (a, n, b) = (r.int(2, 6), r.int(2, 4), r.nz(-5, 5));
                let q = format!("Differentiate f(x) = {a}x^{n} {} x.", signed(b));
                let ans = format!("f'(x) = {}x^{} {}", a * n, n - 1, signed(b));
                Raw {
                    q,
                    a: ans.clone(),
                    wrong: vec![format!("f'(x) = {}x^{} {}", a * n, n, signed(b)), format!("f'(x) = {}x^{}", a, n - 1), format!("f'(x) = {}x^{} {}", a * n, n - 1, signed(0))],
                    steps: vec!["Power rule: d/dx xⁿ = n·xⁿ⁻¹.".into(), format!("d/dx {a}x^{n} = {}x^{}", a * n, n - 1), format!("d/dx {b}x = {b}"), ans.clone()],
                    claim_true: format!("The derivative of {a}x^{n} is {}x^{}.", a * n, n - 1),
                    claim_false: format!("The derivative of {a}x^{n} is {}x^{}.", a * n, n),
                    blank: format!("d/dx ({a}x^{n}) = ____x^{}  ({})", n - 1, a * n),
                }
            }
            1 => {
                let (k, x0) = (r.int(1, 4), r.int(1, 4));
                let g = 2 * k * x0;
                Raw {
                    q: format!("Find the gradient of y = {k}x^2 at x = {x0}."),
                    a: format!("{g}"),
                    wrong: vec![format!("{}", k * x0 * x0), format!("{}", k * x0), format!("{}", g + 2)],
                    steps: vec![format!("dy/dx = {}x", 2 * k), format!("At x = {x0}: {} × {x0} = {g}", 2 * k)],
                    claim_true: format!("The gradient of y = {k}x^2 at x = {x0} is {g}."),
                    claim_false: format!("The gradient of y = {k}x^2 at x = {x0} is {}.", k * x0 * x0),
                    blank: format!("Gradient of y = {k}x^2 at x = {x0}: ____ ({g})"),
                }
            }
            _ => {
                let x0 = r.int(1, 3);
                let (m, c) = (2 * x0, -(x0 * x0));
                Raw {
                    q: format!("Find the equation of the tangent to y = x^2 at x = {x0}."),
                    a: format!("y = {m}x {}", signed(c)),
                    wrong: vec![format!("y = {m}x"), format!("y = {}x {}", x0, signed(c)), format!("y = {m}x {}", signed(-c))],
                    steps: vec![format!("Point: ({x0}, {})", x0 * x0), format!("Slope: f'(x) = 2x, so m = {m}"), format!("y - {} = {m}(x - {x0})", x0 * x0), format!("y = {m}x {}", signed(c))],
                    claim_true: format!("The tangent to y = x^2 at x = {x0} has slope {m}."),
                    claim_false: format!("The tangent to y = x^2 at x = {x0} has slope {}.", x0 * x0),
                    blank: format!("Tangent to y = x^2 at x = {x0}: y = ____x {}  ({m})", signed(c)),
                }
            }
        },
        "geometry" => match r.int(0, 1) {
            0 => {
                let (a, p) = (r.int(1, 6), r.int(4, 12) * 2);
                // 2(x+a) + 2x = P  -> x = (P - 2a)/4 ; pick P so x integer
                let x = r.int(2, 9);
                let p2 = 4 * x + 2 * a;
                let _ = p;
                Raw {
                    q: format!("A rectangle is (x + {a}) cm long and x cm wide. Its perimeter is {p2} cm. Find x."),
                    a: format!("x = {x}"),
                    wrong: vec![format!("x = {}", x + a), format!("x = {}", (p2 + 2 * a) / 4), format!("x = {}", p2 / 4)],
                    steps: vec![format!("2(x + {a}) + 2x = {p2}"), format!("4x + {} = {p2}", 2 * a), format!("4x = {}", p2 - 2 * a), format!("x = {x}")],
                    claim_true: format!("If the perimeter is {p2} cm, then x = {x}."),
                    claim_false: format!("If the perimeter is {p2} cm, then x = {}.", x + a),
                    blank: format!("2(x + {a}) + 2x = {p2}, so x = ____ ({x})"),
                }
            }
            _ => {
                let (b, h) = (r.int(3, 12), r.int(2, 10));
                let area = b * h;
                Raw {
                    q: format!("A triangle has base {b} cm and height {h} cm. Find its area."),
                    a: format!("{} cm²", cas::fmt_num(area as f64 / 2.0)),
                    wrong: vec![format!("{area} cm²"), format!("{} cm²", b + h), format!("{} cm²", cas::fmt_num(area as f64 / 4.0))],
                    steps: vec!["Area = ½ × base × height".into(), format!("= ½ × {b} × {h} = {}", cas::fmt_num(area as f64 / 2.0))],
                    claim_true: format!("A triangle with base {b} and height {h} has area {}.", cas::fmt_num(area as f64 / 2.0)),
                    claim_false: format!("A triangle with base {b} and height {h} has area {area}."),
                    blank: format!("Area = ½ × {b} × {h} = ____ ({})", cas::fmt_num(area as f64 / 2.0)),
                }
            }
        },
        "trigonometry" => {
            let table = [("sin 30°", "1/2"), ("cos 60°", "1/2"), ("tan 45°", "1"), ("sin 90°", "1"), ("cos 0°", "1"), ("sin 0°", "0")];
            let i = r.int(0, table.len() as i64 - 1) as usize;
            let (q, a) = table[i];
            Raw {
                q: format!("Write the exact value of {q}."),
                a: a.into(),
                wrong: vec!["√3/2".into(), "√2/2".into(), if a == "0" { "1".into() } else { "0".into() }],
                steps: vec!["Use the special triangles / unit circle.".into(), format!("{q} = {a}")],
                claim_true: format!("{q} = {a}"),
                claim_false: format!("{q} = √3/2"),
                blank: format!("{q} = ____ ({a})"),
            }
        }
        "statistics" => {
            let v: Vec<i64> = (0..5).map(|_| r.int(1, 20)).collect();
            let m = v.iter().sum::<i64>() as f64 / 5.0;
            let list = v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
            Raw {
                q: format!("Find the mean of {list}."),
                a: cas::fmt_num(m),
                wrong: vec![cas::fmt_num(m + 1.0), cas::fmt_num(v.iter().sum::<i64>() as f64 / 4.0), format!("{}", v[2])],
                steps: vec![format!("Sum = {}", v.iter().sum::<i64>()), format!("Mean = {} ÷ 5 = {}", v.iter().sum::<i64>(), cas::fmt_num(m))],
                claim_true: format!("The mean of {list} is {}.", cas::fmt_num(m)),
                claim_false: format!("The mean of {list} is {}.", cas::fmt_num(m + 1.0)),
                blank: format!("Mean of {list} = ____ ({})", cas::fmt_num(m)),
            }
        }
        "physics" => {
            let (u, a, t) = (r.int(0, 10), r.int(1, 5), r.int(2, 8));
            let v = u + a * t;
            Raw {
                q: format!("A cart starts at {u} m/s and accelerates at {a} m/s² for {t} s. Find its final speed."),
                a: format!("{v} m/s"),
                wrong: vec![format!("{} m/s", a * t), format!("{} m/s", u + a + t), format!("{} m/s", u * a * t)],
                steps: vec!["v = u + at".into(), format!("v = {u} + {a} × {t} = {v} m/s")],
                claim_true: format!("v = u + at gives {v} m/s."),
                claim_false: format!("v = u + at gives {} m/s.", a * t),
                blank: format!("v = {u} + {a}×{t} = ____ m/s ({v})"),
            }
        }
        "numbers" => {
            let (p, n) = (r.int(1, 9) * 5, r.int(2, 20) * 10);
            let a = p * n / 100;
            Raw {
                q: format!("Find {p}% of {n}."),
                a: format!("{a}"),
                wrong: vec![format!("{}", a * 10), format!("{}", n - a), format!("{}", p + n)],
                steps: vec![format!("{p}% = {p}/100"), format!("{p}/100 × {n} = {a}")],
                claim_true: format!("{p}% of {n} is {a}."),
                claim_false: format!("{p}% of {n} is {}.", a * 10),
                blank: format!("{p}% of {n} = ____ ({a})"),
            }
        }
        // algebra and default
        _ => match r.int(0, 2) {
            0 => {
                let (a, x, b) = (r.int(2, 9), r.nz(-6, 9), r.nz(-12, 12));
                let c = a * x + b;
                Raw {
                    q: format!("Solve {a}x {} = {c}.", signed(b)),
                    a: format!("x = {x}"),
                    wrong: vec![format!("x = {}", cas::fmt_num((c + b) as f64 / a as f64)), format!("x = {}", c - b), format!("x = {}", -x)],
                    steps: vec![format!("{a}x = {c} {}", signed(-b)), format!("{a}x = {}", c - b), format!("x = {x}")],
                    claim_true: format!("x = {x} solves {a}x {} = {c}.", signed(b)),
                    claim_false: format!("x = {} solves {a}x {} = {c}.", cas::fmt_num((c + b) as f64 / a as f64), signed(b)),
                    blank: format!("{a}x {} = {c}, so x = ____ ({x})", signed(b)),
                }
            }
            1 => {
                let (p, q) = (r.nz(-6, 6), r.nz(-6, 6));
                let (b, c) = (-(p + q), p * q);
                Raw {
                    q: format!("Solve x^2 {}x {} = 0.", signed(b), signed(c)),
                    a: format!("x = {p} or x = {q}"),
                    wrong: vec![format!("x = {} or x = {}", -p, -q), format!("x = {p}"), format!("x = {} or x = {}", p + 1, q - 1)],
                    steps: vec![format!("Factorise: (x {})(x {}) = 0", signed(-p), signed(-q)), format!("x = {p} or x = {q}")],
                    claim_true: format!("x = {p} is a solution of x^2 {}x {} = 0.", signed(b), signed(c)),
                    claim_false: format!("x = {} is a solution of x^2 {}x {} = 0.", -p, signed(b), signed(c)),
                    blank: format!("x^2 {}x {} = (x {})(x ____)  ({})", signed(b), signed(c), signed(-p), signed(-q)),
                }
            }
            _ => {
                let (k, a) = (r.int(2, 7), r.nz(-8, 8));
                Raw {
                    q: format!("Expand {k}(x {})." , signed(a)),
                    a: format!("{k}x {}", signed(k * a)),
                    wrong: vec![format!("{k}x {}", signed(a)), format!("x {}", signed(k * a)), format!("{k}x {}", signed(k + a))],
                    steps: vec!["Multiply each term in the bracket by the number outside.".into(), format!("{k}·x {} ", signed(k * a))],
                    claim_true: format!("{k}(x {}) = {k}x {}", signed(a), signed(k * a)),
                    claim_false: format!("{k}(x {}) = {k}x {}", signed(a), signed(a)),
                    blank: format!("{k}(x {}) = {k}x ____  ({})", signed(a), signed(k * a)),
                }
            }
        },
    }
}

fn base_marks(kind: &str) -> u32 {
    match kind {
        "short-answer" => 3,
        "multi-select" => 2,
        _ => 1,
    }
}

pub fn generate(req: &Request) -> Vec<Problem> {
    let mut r = Rng(req.seed.max(17));
    let topics: Vec<String> = if req.topics.is_empty() { vec!["algebra".into()] } else { req.topics.clone() };
    let mut out = vec![];
    let mut ti = 0;
    for (kind, n) in &req.counts {
        for _ in 0..*n {
            let topic = topics[ti % topics.len()].clone();
            ti += 1;
            let raw = gen_raw(&topic, &mut r);
            let mut options = vec![];
            let mut correct_options = vec![];
            let question;
            let answer;
            match kind.as_str() {
                "multiple-choice" => {
                    options = raw.wrong.iter().take(3).cloned().collect();
                    let pos = (r.next() % 4) as usize;
                    options.insert(pos, raw.a.clone());
                    correct_options.push(pos);
                    question = raw.q.clone();
                    answer = format!("{} ({})", ["A", "B", "C", "D"][pos], raw.a);
                }
                "multi-select" => {
                    // two true statements, two false
                    let raw2 = gen_raw(&topic, &mut r);
                    let mut opts = vec![(raw.claim_true.clone(), true), (raw2.claim_true.clone(), true), (raw.claim_false.clone(), false), (raw2.claim_false.clone(), false)];
                    let s = (r.next() % 4) as usize;
                    opts.rotate_left(s);
                    for (i, o) in opts.iter().enumerate() {
                        options.push(o.0.clone());
                        if o.1 {
                            correct_options.push(i);
                        }
                    }
                    question = "Select every true statement.".into();
                    answer = correct_options.iter().map(|i| ["A", "B", "C", "D"][*i]).collect::<Vec<_>>().join(", ");
                }
                "true-false" => {
                    let truth = r.next() % 2 == 0;
                    question = format!("True or false: {}", if truth { &raw.claim_true } else { &raw.claim_false });
                    options = vec!["True".into(), "False".into()];
                    correct_options.push(if truth { 0 } else { 1 });
                    answer = if truth { "True".into() } else { "False".into() };
                }
                "fill-in-blank" => {
                    let b = raw.blank.clone();
                    let (stem, ans) = match b.rfind(" (") {
                        Some(i) => (b[..i].to_string(), b[i + 2..b.len() - 1].to_string()),
                        None => (b.clone(), raw.a.clone()),
                    };
                    question = format!("Fill in the blank: {stem}");
                    answer = ans;
                }
                _ => {
                    question = raw.q.clone();
                    answer = raw.a.clone();
                }
            }
            out.push(Problem { topic, kind: kind.clone(), question, options, answer, correct_options, solution: raw.steps, marks: base_marks(kind) });
        }
    }
    // scale marks to the requested total
    if let Some(total) = req.total_marks {
        let sum: u32 = out.iter().map(|p| p.marks).sum();
        if sum > 0 {
            let mut acc = 0;
            let n = out.len();
            for (i, p) in out.iter_mut().enumerate() {
                if i + 1 == n {
                    p.marks = total.saturating_sub(acc).max(1);
                } else {
                    p.marks = ((p.marks as f32 * total as f32 / sum as f32).round() as u32).max(1);
                    acc += p.marks;
                }
            }
        }
    }
    out
}

/// Compare a written answer with the expected answer (numbers compared numerically).
pub fn answer_matches(written: &str, expected: &str) -> bool {
    let norm = |s: &str| s.to_lowercase().replace(' ', "").replace("cm²", "").replace("m/s", "");
    let (w, e) = (norm(written), norm(expected));
    if w == e || (!w.is_empty() && e.contains(&w) && w.len() * 2 >= e.len()) {
        return true;
    }
    let last = |s: &str| s.rsplit('=').next().unwrap_or(s).to_string();
    match (cas::parse(&last(&w)), cas::parse(&last(&e))) {
        (Ok(a), Ok(b)) => cas::equivalent(&a, &b) == Some(true),
        _ => false,
    }
}
