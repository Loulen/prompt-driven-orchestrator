//! Rewrites a crate so that every mutant listed by cargo-mutants sits behind a
//! runtime switch (`crate::__mutants::on(id)`): one build, one run per mutant.
//! usage: schemata <mutants.json> <repo root> <crate dir> <dropped ids file> <regions out>
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use syn::spanned::Spanned;
use syn::visit::Visit;

#[derive(Clone, Debug)]
enum Kind {
    Bin { op: (usize, usize), muts: Vec<(u32, String)> },
    Un { operand: usize, id: u32 },
    Guard { muts: Vec<(u32, String)> },
    Insert { text: String, ids: Vec<u32> },
}
#[derive(Clone, Debug)]
struct Edit { s: usize, e: usize, k: Kind }

struct V<'a> {
    at: &'a HashMap<(String, usize), Vec<(u32, String)>>, // (genre, start offset) -> mutants
    edits: Vec<Edit>,
    used: HashSet<u32>,
}
fn has_let(e: &syn::Expr) -> bool {
    match e {
        syn::Expr::Let(_) => true,
        syn::Expr::Binary(b) => matches!(b.op, syn::BinOp::And(_)) && (has_let(&b.left) || has_let(&b.right)),
        syn::Expr::Paren(p) => has_let(&p.expr),
        _ => false,
    }
}
impl<'a> V<'a> {
    fn get(&mut self, g: &str, s: usize) -> Option<Vec<(u32, String)>> {
        let m = self.at.get(&(g.to_string(), s))?.clone();
        for (i, _) in &m { self.used.insert(*i); }
        Some(m)
    }
}
impl<'a, 'ast> Visit<'ast> for V<'a> {
    fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
        let op = b.op.span().byte_range();
        if !(has_let(&b.left) || has_let(&b.right)) {
            if let Some(muts) = self.get("BinaryOperator", op.start) {
                let r = b.span().byte_range();
                self.edits.push(Edit { s: b.left.span().byte_range().start.min(r.start), e: b.right.span().byte_range().end, k: Kind::Bin { op: (op.start, op.end), muts } });
            }
        }
        syn::visit::visit_expr_binary(self, b);
    }
    fn visit_expr_unary(&mut self, u: &'ast syn::ExprUnary) {
        let s = u.op.span().byte_range().start;
        if let Some(m) = self.get("UnaryOperator", s) {
            let o = u.expr.span().byte_range();
            self.edits.push(Edit { s, e: o.end, k: Kind::Un { operand: o.start, id: m[0].0 } });
        }
        syn::visit::visit_expr_unary(self, u);
    }
    fn visit_arm(&mut self, a: &'ast syn::Arm) {
        let start = a.attrs.first().map(|x| x.span().byte_range().start).unwrap_or(a.pat.span().byte_range().start);
        let guard = a.guard.as_ref().map(|g| g.1.span().byte_range());
        let let_guard = a.guard.as_ref().map(|g| has_let(&g.1)).unwrap_or(false);
        let del = self.get("MatchArm", start).or_else(|| self.get("MatchArm", a.pat.span().byte_range().start));
        if let (Some(g), false) = (&guard, let_guard) {
            if let Some(m) = self.get("MatchArmGuard", g.start) {
                self.edits.push(Edit { s: g.start, e: g.end, k: Kind::Guard { muts: m } });
            }
        }
        if let Some(m) = del {
            if !let_guard {
                let id = m[0].0;
                match &guard {
                    None => { let p = a.pat.span().byte_range().end; self.edits.push(Edit { s: p, e: p, k: Kind::Insert { text: format!(" if !crate::__mutants::on({id})"), ids: vec![id] } }); }
                    Some(g) => {
                        self.edits.push(Edit { s: g.start, e: g.start, k: Kind::Insert { text: format!("!crate::__mutants::on({id}) && ("), ids: vec![id] } });
                        self.edits.push(Edit { s: g.end, e: g.end, k: Kind::Insert { text: ")".into(), ids: vec![id] } });
                    }
                }
            }
        }
        syn::visit::visit_arm(self, a);
    }
}

/// The conditions of a file that can be left out: `if` and `match` guards, the closures of `filter`, `any`…,
/// and each side of a `&&` or a `||`. (start, end, what stands for « no condition »)
#[derive(Default)]
struct Conds { out: std::collections::BTreeSet<(usize, usize, &'static str)>, fns: Vec<(usize, usize, String)>, skip: usize }
const PREDICATES: [&str; 14] = ["filter", "any", "all", "find", "position", "rposition", "retain", "take_while", "skip_while", "is_some_and", "is_ok_and", "is_none_or", "partition", "then"];
impl Conds {
    fn leaves(&mut self, e: &syn::Expr, gone: &[&'static str]) {
        use syn::Expr::*;
        match e {
            Paren(p) => self.leaves(&p.expr, gone),
            Binary(b) if matches!(b.op, syn::BinOp::And(_)) => { self.leaves(&b.left, &["true"]); self.leaves(&b.right, &["true"]); }
            Binary(b) if matches!(b.op, syn::BinOp::Or(_)) => { self.leaves(&b.left, &["false"]); self.leaves(&b.right, &["false"]); }
            Let(_) | Lit(_) | Block(_) | If(_) | Match(_) => {}
            _ => { let r = e.span().byte_range(); for g in gone { self.out.insert((r.start, r.end, *g)); } }
        }
    }
}
fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        let last = a.path().segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        let inside = match &a.meta { syn::Meta::List(l) => l.tokens.to_string(), _ => String::new() };
        last == "test" || (last == "cfg" && inside.contains("test"))
    })
}
impl<'ast> Visit<'ast> for Conds {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) { if !is_test(&m.attrs) { syn::visit::visit_item_mod(self, m); } }
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if is_test(&f.attrs) { return; }
        let r = f.span().byte_range(); self.fns.push((r.start, r.end, f.sig.ident.to_string())); syn::visit::visit_item_fn(self, f);
    }
    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if is_test(&f.attrs) { return; }
        let r = f.span().byte_range(); self.fns.push((r.start, r.end, f.sig.ident.to_string())); syn::visit::visit_impl_item_fn(self, f);
    }
    fn visit_item_const(&mut self, _: &'ast syn::ItemConst) {}
    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) { self.leaves(&i.cond, &["true", "false"]); syn::visit::visit_expr_if(self, i); }
    fn visit_arm(&mut self, a: &'ast syn::Arm) { if let Some(g) = &a.guard { self.leaves(&g.1, &["true", "false"]); } syn::visit::visit_arm(self, a); }
    fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
        if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) { let e = syn::Expr::Binary(b.clone()); self.leaves(&e, &[]); }
        syn::visit::visit_expr_binary(self, b);
    }
    fn visit_expr_method_call(&mut self, c: &'ast syn::ExprMethodCall) {
        if PREDICATES.contains(&c.method.to_string().as_str()) {
            if let Some(syn::Expr::Closure(k)) = c.args.first() {
                let body = match &*k.body { syn::Expr::Block(b) => match b.block.stmts.last() { Some(syn::Stmt::Expr(e, None)) => e, _ => &k.body }, e => e };
                if c.method != "then" { self.leaves(body, &["true", "false"]); }
            }
        }
        syn::visit::visit_expr_method_call(self, c);
    }
    fn visit_macro(&mut self, _: &'ast syn::Macro) {}
}
fn conds(src: &str) -> Conds { let mut c = Conds::default(); c.visit_file(&syn::parse_file(src).unwrap()); let _ = c.skip; c }

struct R<'a> { src: &'a str, out: String, regions: Vec<(usize, usize, Vec<u32>)> }
impl<'a> R<'a> {
    // edits sorted by (start, -end), inserts at a start before the wrapping edit, at an end after it
    fn render(&mut self, s: usize, e: usize, edits: &[Edit]) {
        let mut pos = s;
        let mut i = 0;
        while i < edits.len() {
            let ed = &edits[i];
            if ed.s > pos { self.out.push_str(&self.src[pos..ed.s]); }
            let mut j = i + 1;
            if ed.e > ed.s { while j < edits.len() && edits[j].e <= ed.e && edits[j].s >= ed.s && !(edits[j].s == ed.e) { j += 1; } }
            let inner = &edits[i + 1..j];
            let o = self.out.len();
            match &ed.k {
                Kind::Insert { text, ids } => { self.out.push_str(text); let n = self.out.len(); self.regions.push((o, n, ids.clone())); }
                Kind::Bin { op, muts } => {
                    self.out.push('(');
                    for (id, rep) in muts {
                        self.out.push_str(&format!("if crate::__mutants::on({id}) {{ ({}{}{}) }} else ", &self.src[ed.s..op.0], rep, &self.src[op.1..ed.e]));
                    }
                    self.out.push_str("{ (");
                    let l: Vec<Edit> = inner.iter().filter(|x| x.e <= op.0).cloned().collect();
                    let r: Vec<Edit> = inner.iter().filter(|x| x.s >= op.1).cloned().collect();
                    self.render(ed.s, op.0, &l);
                    self.out.push_str(&self.src[op.0..op.1]);
                    self.render(op.1, ed.e, &r);
                    self.out.push_str(") })");
                    let n = self.out.len(); self.regions.push((o, n, muts.iter().map(|m| m.0).collect()));
                }
                Kind::Un { operand, id } => {
                    self.out.push_str(&format!("(if crate::__mutants::on({id}) {{ ({}) }} else {{ ({}", &self.src[*operand..ed.e], &self.src[ed.s..*operand]));
                    self.render(*operand, ed.e, inner);
                    self.out.push_str(") })");
                    let n = self.out.len(); self.regions.push((o, n, vec![*id]));
                }
                Kind::Guard { muts } => {
                    self.out.push('(');
                    for (id, rep) in muts { self.out.push_str(&format!("if crate::__mutants::on({id}) {{ {rep} }} else ")); }
                    self.out.push_str("{ (");
                    self.render(ed.s, ed.e, inner);
                    self.out.push_str(") })");
                    let n = self.out.len(); self.regions.push((o, n, muts.iter().map(|m| m.0).collect()));
                }
            }
            pos = ed.e.max(pos);
            i = j;
        }
        if e > pos { self.out.push_str(&self.src[pos..e]); }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "conds" {
        // schemata conds <repo root> <file…> : lists the conditions that can be left out, in the form of cargo-mutants
        let mut out = vec![];
        for file in &a[3..] {
            let src = std::fs::read_to_string(std::path::Path::new(&a[2]).join(file)).unwrap();
            let at = |o: usize| { let l = src[..o].matches('\n').count(); let ls = src[..o].rfind('\n').map_or(0, |i| i + 1); serde_json::json!({"line": l + 1, "column": src[ls..o].chars().count() + 1}) };
            let c = conds(&src);
            for (s, e, g) in &c.out {
                let f = c.fns.iter().filter(|f| f.0 <= *s && f.1 >= *e).last();
                let text = src[*s..*e].split_whitespace().collect::<Vec<_>>().join(" ");
                let (line, name) = (at(*s)["line"].clone(), f.map(|f| f.2.clone()).unwrap_or_default());
                out.push(serde_json::json!({"file": file, "genre": "Cond", "replacement": g, "span": {"start": at(*s), "end": at(*e)}, "function": {"function_name": name, "return_type": "", "span": f.map(|f| serde_json::json!({"start": at(f.0), "end": at(f.1)}))}, "name": format!("{file}:{line}: always {g}: {text} in {name}")}));
            }
        }
        println!("{}", serde_json::to_string(&out).unwrap());
        return;
    }
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let root = std::path::Path::new(&a[2]);
    let dropped: HashSet<u32> = std::fs::read_to_string(&a[4]).unwrap_or_default().split_whitespace().map(|x| x.parse().unwrap()).collect();
    let mut by: BTreeMap<String, Vec<(u32, &Value)>> = BTreeMap::new();
    for (i, m) in all.iter().enumerate() { by.entry(m["file"].as_str().unwrap().into()).or_default().push((i as u32, m)); }
    let mut regions_out = serde_json::Map::new();
    let mut used = HashSet::new();
    for (file, ms) in &by {
        let src = std::fs::read_to_string(root.join(file)).unwrap();
        let mut lines = vec![0usize];
        for (i, c) in src.char_indices() { if c == '\n' { lines.push(i + 1); } }
        let off = |p: &Value| { let l = p["line"].as_u64().unwrap() as usize; let c = p["column"].as_u64().unwrap() as usize; let ls = lines[l - 1]; src[ls..].char_indices().nth(c - 1).map(|x| ls + x.0).unwrap_or(src.len()) };
        let mut at: HashMap<(String, usize), Vec<(u32, String)>> = HashMap::new();
        let ends: HashMap<u32, usize> = ms.iter().filter(|m| m.1["genre"] == "Cond").map(|(id, m)| (*id, off(&m["span"]["end"]))).collect();
        let mut edits = vec![];
        let mut fns: BTreeMap<usize, Vec<(u32, String)>> = BTreeMap::new();
        for (id, m) in ms {
            if dropped.contains(id) { continue; }
            let s = off(&m["span"]["start"]);
            let rep = m["replacement"].as_str().unwrap().to_string();
            match m["genre"].as_str().unwrap() {
                "FnValue" => { fns.entry(s).or_default().push((*id, rep)); used.insert(*id); }
                g => at.entry((g.to_string(), s)).or_default().push((*id, rep)),
            }
        }
        for (s, v) in fns {
            for (id, rep) in v { edits.push(Edit { s, e: s, k: Kind::Insert { text: format!("if crate::__mutants::on({id}) {{ return {rep}; }} "), ids: vec![id] } }); }
        }
        let ast = syn::parse_file(&src).unwrap();
        let mut v = V { at: &at, edits, used: HashSet::new() };
        v.visit_file(&ast);
        used.extend(v.used);
        let mut gone: BTreeMap<(usize, usize), Vec<(u32, String)>> = BTreeMap::new();
        for (s, e, g) in conds(&src).out {
            for (id, rep) in at.get(&("Cond".to_string(), s)).into_iter().flatten().filter(|m| m.1 == g) { if ends.get(id) == Some(&e) { gone.entry((s, e)).or_default().push((*id, rep.clone())); used.insert(*id); } }
        }
        let mut edits = v.edits;
        for ((s, e), muts) in gone { edits.push(Edit { s, e, k: Kind::Guard { muts } }); }
        // order: by start, then inserts (zero length) before wraps, then widest first
        edits.sort_by_key(|e| (e.s, if e.e == e.s { 0 } else { 1 }, std::cmp::Reverse(e.e), if matches!(e.k, Kind::Guard { .. }) { 0 } else { 1 }));
        let mut r = R { src: &src, out: String::new(), regions: vec![] };
        r.render(0, src.len(), &edits);
        std::fs::write(root.join(file), &r.out).unwrap();
        regions_out.insert(file.clone(), Value::Array(r.regions.iter().map(|(s, e, i)| serde_json::json!([s, e, i])).collect()));
    }
    let lib = root.join(&a[3]).join("src/lib.rs");
    let mut l = std::fs::read_to_string(&lib).unwrap();
    l.push_str(&format!(r#"
#[doc(hidden)]
#[allow(clippy::all, warnings)]
pub mod __mutants {{
    use std::sync::atomic::{{AtomicBool, Ordering}};
    use std::sync::OnceLock;
    static ACTIVE: OnceLock<u32> = OnceLock::new();
    static SEEN: [AtomicBool; {n}] = [const {{ AtomicBool::new(false) }}; {n}];
    #[inline]
    pub fn on(id: u32) -> bool {{
        let a = *ACTIVE.get_or_init(|| std::env::var("MUTANT_ID").ok().and_then(|v| v.parse().ok()).unwrap_or(u32::MAX));
        if a == u32::MAX - 1 {{
            if !SEEN[id as usize].swap(true, Ordering::Relaxed) {{
                use std::io::Write;
                if let Ok(p) = std::env::var("MUTANT_TRACE") {{
                    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(p) {{ let _ = f.write_all(format!("{{id}}\n").as_bytes()); }}
                }}
            }}
            return false;
        }}
        a == id
    }}
}}
"#, n = all.len()));
    std::fs::write(&lib, l).unwrap();
    regions_out.insert("__used".into(), Value::Array(used.iter().map(|x| Value::from(*x)).collect()));
    std::fs::write(&a[5], serde_json::to_string(&regions_out).unwrap()).unwrap();
    eprintln!("mutants {} switched {} dropped {}", all.len(), used.len(), dropped.len());
}
