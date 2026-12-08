//! Search across every page and "related pages link themselves".
//! Hybrid search, all on this Mac: a lexical score (BM25) mixed with a semantic score (a
//! hashed character-trigram + word embedding, cosine similarity), topK 20. Page links come
//! from semantic edges (min score 0.2, 6 neighbours).

use std::collections::HashMap;

pub const TOP_K: usize = 20; // topK in the query call
pub const EDGE_MIN_SCORE: f32 = 0.2; // getSemanticEdges minScore
pub const EDGE_NEIGHBORS: usize = 6; // neighborLimit
pub const EMBED_DIM: usize = 512;
pub const SEMANTIC_WEIGHT: f32 = 0.5; // estimated: server fusion weights are not in the client
pub const BM25_K1: f32 = 1.2;
pub const BM25_B: f32 = 0.75;

pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(stem)
        .collect()
}

const STOP: [&str; 24] = ["the", "a", "an", "of", "to", "and", "is", "it", "in", "for", "on", "by", "with", "at", "as", "be", "this", "that", "are", "or", "from", "we", "you", "i"];

fn stem(w: &str) -> String {
    for suf in ["ing", "ies", "es", "s", "ed"] {
        if w.len() > suf.len() + 3 && w.ends_with(suf) {
            return w[..w.len() - suf.len()].to_string();
        }
    }
    w.to_string()
}

fn hash(s: &str) -> u32 {
    crate::segment::fnv1a(s)
}

/// Topic synonyms add meaning beyond spelling (e.g. "gradient" ~ "slope" ~ "derivative").
const CONCEPTS: [(&str, &[&str]); 12] = [
    ("calculus", &["derivative", "differentiate", "gradient", "slope", "tangent", "integral", "limit", "rate", "d/dx", "power rule"]),
    ("algebra", &["equation", "solve", "linear", "expand", "factor", "simplify", "variable", "unknown", "quadratic"]),
    ("geometry", &["rectangle", "triangle", "circle", "perimeter", "area", "angle", "radius", "volume", "polygon"]),
    ("trigonometry", &["sin", "cos", "tan", "angle", "radian", "unit circle", "wave", "period"]),
    ("graphs", &["graph", "plot", "curve", "axis", "parabola", "surface", "function", "intercept"]),
    ("physics", &["velocity", "acceleration", "force", "motion", "energy", "mass", "momentum", "displacement"]),
    ("statistics", &["mean", "median", "variance", "probability", "data", "regression", "distribution"]),
    ("numbers", &["fraction", "decimal", "percent", "ratio", "integer", "prime"]),
    ("waves", &["wave", "radial", "distance", "sin", "height", "oscillation"]),
    ("vectors", &["vector", "magnitude", "direction", "dot product"]),
    ("chemistry", &["atom", "molecule", "reaction", "bond", "element"]),
    ("biology", &["cell", "dna", "protein", "organism", "gene"]),
];

pub fn concepts_of(text: &str) -> Vec<(&'static str, f32)> {
    let t = text.to_lowercase();
    let mut out = vec![];
    for (name, words) in CONCEPTS.iter() {
        let hits = words.iter().filter(|w| t.contains(*w)).count();
        if hits > 0 {
            out.push((*name, hits as f32));
        }
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    out
}

/// Embedding: hashed word unigrams + character trigrams + concept dimensions, L2-normalised.
pub fn embed(text: &str) -> Vec<f32> {
    let mut v = vec![0.0f32; EMBED_DIM];
    let toks = tokens(text);
    for t in &toks {
        v[(hash(t) as usize) % EMBED_DIM] += 1.0;
        let padded = format!("#{t}#");
        let cs: Vec<char> = padded.chars().collect();
        for w in cs.windows(3) {
            let g: String = w.iter().collect();
            v[(hash(&g) as usize) % EMBED_DIM] += 0.35;
        }
    }
    for (c, n) in concepts_of(text) {
        v[(hash(&format!("concept:{c}")) as usize) % EMBED_DIM] += 1.5 * n;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in v.iter_mut() {
            *x /= norm;
        }
    }
    v
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub page_id: u64,
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub page_id: u64,
    pub title: String,
    pub snippet: String,
    pub score: f32,
    pub lexical: f32,
    pub semantic: f32,
}

pub fn search(docs: &[Doc], query: &str) -> Vec<Hit> {
    let q = tokens(query);
    if q.is_empty() {
        return vec![];
    }
    let n = docs.len() as f32;
    let dtoks: Vec<Vec<String>> = docs.iter().map(|d| tokens(&d.text)).collect();
    let avgdl = dtoks.iter().map(|t| t.len()).sum::<usize>() as f32 / n.max(1.0);
    let mut df: HashMap<&str, f32> = HashMap::new();
    for t in &dtoks {
        let mut seen = std::collections::HashSet::new();
        for w in t {
            if seen.insert(w.as_str()) {
                *df.entry(w.as_str()).or_default() += 1.0;
            }
        }
    }
    let qv = embed(query);
    let mut raw = vec![];
    for (i, d) in docs.iter().enumerate() {
        let dl = dtoks[i].len() as f32;
        let mut tf: HashMap<&str, f32> = HashMap::new();
        for w in &dtoks[i] {
            *tf.entry(w.as_str()).or_default() += 1.0;
        }
        let mut bm = 0.0;
        for w in &q {
            let f = *tf.get(w.as_str()).unwrap_or(&0.0);
            if f == 0.0 {
                continue;
            }
            let dfw = *df.get(w.as_str()).unwrap_or(&0.0);
            let idf = ((n - dfw + 0.5) / (dfw + 0.5) + 1.0).ln();
            bm += idf * f * (BM25_K1 + 1.0) / (f + BM25_K1 * (1.0 - BM25_B + BM25_B * dl / avgdl.max(1.0)));
        }
        let sem = cosine(&qv, &embed(&d.text)).max(0.0);
        raw.push((i, bm, sem));
    }
    let maxbm = raw.iter().map(|r| r.1).fold(0.0f32, f32::max).max(1e-6);
    let mut hits: Vec<Hit> = raw
        .into_iter()
        .map(|(i, bm, sem)| {
            let lex = bm / maxbm;
            let score = (1.0 - SEMANTIC_WEIGHT) * lex + SEMANTIC_WEIGHT * sem;
            Hit { page_id: docs[i].page_id, title: docs[i].title.clone(), snippet: snippet(&docs[i].text, &q), score, lexical: lex, semantic: sem }
        })
        .filter(|h| h.lexical > 0.0 || h.semantic > 0.25)
        .collect();
    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    hits.truncate(TOP_K);
    hits
}

fn snippet(text: &str, q: &[String]) -> String {
    for line in text.lines() {
        let lt = tokens(line);
        if lt.iter().any(|w| q.contains(w)) {
            return line.chars().take(120).collect();
        }
    }
    text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(120).collect()
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: u64,
    pub b: u64,
    pub score: f32,
}

/// Semantic edges: each page links to its top-6 most similar pages with cosine ≥ 0.2.
pub fn related_edges(docs: &[Doc]) -> Vec<Edge> {
    let embs: Vec<Vec<f32>> = docs.iter().map(|d| embed(&d.text)).collect();
    let mut out: Vec<Edge> = vec![];
    for i in 0..docs.len() {
        let mut sims: Vec<(usize, f32)> = (0..docs.len()).filter(|j| *j != i).map(|j| (j, cosine(&embs[i], &embs[j]))).filter(|s| s.1 >= EDGE_MIN_SCORE).collect();
        sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        for (j, s) in sims.into_iter().take(EDGE_NEIGHBORS) {
            let (a, b) = if docs[i].page_id < docs[j].page_id { (docs[i].page_id, docs[j].page_id) } else { (docs[j].page_id, docs[i].page_id) };
            if !out.iter().any(|e| e.a == a && e.b == b) {
                out.push(Edge { a, b, score: s });
            }
        }
    }
    out
}

/// Force-directed layout for the related-pages graph (spring + repulsion), deterministic.
pub fn layout(n: usize, edges: &[(usize, usize, f32)], iters: usize) -> Vec<(f32, f32)> {
    let mut pos: Vec<(f32, f32)> = (0..n).map(|i| {
        let a = i as f32 / n.max(1) as f32 * std::f32::consts::TAU;
        (a.cos() * 200.0, a.sin() * 200.0)
    }).collect();
    for it in 0..iters {
        let temp = 30.0 * (1.0 - it as f32 / iters as f32) + 1.0;
        let mut disp = vec![(0.0f32, 0.0f32); n];
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                let (dx, dy) = (pos[i].0 - pos[j].0, pos[i].1 - pos[j].1);
                let d2 = (dx * dx + dy * dy).max(1.0);
                let f = 12000.0 / d2;
                disp[i].0 += dx * f / d2.sqrt();
                disp[i].1 += dy * f / d2.sqrt();
            }
        }
        for &(a, b, w) in edges {
            let (dx, dy) = (pos[a].0 - pos[b].0, pos[a].1 - pos[b].1);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let f = (d - 140.0) * 0.08 * (0.5 + w);
            disp[a].0 -= dx / d * f;
            disp[a].1 -= dy / d * f;
            disp[b].0 += dx / d * f;
            disp[b].1 += dy / d * f;
        }
        for i in 0..n {
            // gravity to centre
            disp[i].0 -= pos[i].0 * 0.02;
            disp[i].1 -= pos[i].1 * 0.02;
            let l = (disp[i].0.powi(2) + disp[i].1.powi(2)).sqrt().max(1e-3);
            let s = l.min(temp) / l;
            pos[i].0 += disp[i].0 * s;
            pos[i].1 += disp[i].1 * s;
        }
    }
    pos
}
