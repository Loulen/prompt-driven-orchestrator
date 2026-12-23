//! A limit on the number of tests per area (ADR draft « une étape de scénario ferme un critère »).
//!
//! The suite grew by a third in a month, mostly tests that replay a path another one already
//! follows. So each area of `crates/tidy/test_limits.txt` has a limit, which may only go down: a
//! behaviour goes into the scenario that already passes there, or is one more row of a table.
//!
//! What counts is a declaration, `#[test]`, `it(` or `test(`: the rows of a table are free.

use std::collections::BTreeMap;
use std::path::Path;

const LIMITS: &str = "crates/tidy/test_limits.txt";
/// What an area without a line may hold: a new crate or folder starts without a number to pick.
const UNLISTED: usize = 40;

/// The tests a file declares.
fn declared(file: &str, source: &str) -> usize {
    let starts: &[&str] = if file.ends_with(".rs") {
        &["#[test]", "#[tokio::test]", "#[tokio::test("]
    } else {
        &[
            "it(",
            "it.each",
            "it.skip",
            "it.only",
            "it.fails",
            "test(",
            "test.each",
            "test.skip(\"",
            "test.only",
        ]
    };
    let test = |line: &&str| starts.iter().any(|s| line.trim_start().starts_with(s));
    source.lines().filter(test).count()
}

/// The area of a file: the longest listed path that holds it or is it, else its crate or its folder.
fn area(file: &str, limits: &BTreeMap<String, usize>) -> String {
    let under = |a: &&String| {
        file.strip_prefix(a.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    if let Some(listed) = limits.keys().filter(under).max_by_key(|a| a.len()) {
        return listed.clone();
    }
    let depth = if file.starts_with("crates/") { 2 } else { 3 };
    file.split('/').take(depth).collect::<Vec<_>>().join("/")
}

/// One sentence per area outside its limit, or whose limit no longer means anything.
fn check(files: &BTreeMap<String, usize>, limits: &BTreeMap<String, usize>) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = limits.keys().map(|a| (a.clone(), 0)).collect();
    for (file, tests) in files {
        *counts.entry(area(file, limits)).or_default() += tests;
    }
    let sentence = |(area, &count): (&String, &usize)| match limits.get(area) {
        Some(_) if count == 0 => Some(format!(
            "{area}: no test left. Remove its line from {LIMITS}."
        )),
        Some(&limit) if count > limit => Some(format!(
            "{area}: {count} tests, over its limit of {limit}. Extend the scenario that already \
             passes there, or add a row to a table (AGENTS.md, Tests). Do not raise the limit."
        )),
        Some(&limit) if limit > count + count / 4 + 10 => Some(format!(
            "{area}: {count} tests for a limit of {limit}. Lower it to {} in {LIMITS}.",
            count + count.div_ceil(10)
        )),
        None if count > UNLISTED => Some(format!(
            "{area}: {count} tests, over the {UNLISTED} an area without a line may hold. Merge \
             those that follow the same path, then give it its line in {LIMITS}."
        )),
        _ => None,
    };
    counts.iter().filter_map(sentence).collect()
}

fn read_limits(text: &str) -> BTreeMap<String, usize> {
    let line = |l: &str| {
        let (area, limit) = l
            .rsplit_once(' ')
            .unwrap_or_else(|| panic!("`{l}`: expected `<path> <limit>`"));
        (area.to_string(), limit.parse().unwrap())
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(line)
        .collect()
}

/// The test declarations of every file under `dir`, by path from the root.
fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, usize>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let file = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            if !file.ends_with("node_modules") {
                walk(root, &path, out);
            }
        } else if [".rs", ".test.ts", ".test.tsx", ".spec.ts"]
            .iter()
            .any(|end| file.ends_with(end))
        {
            let tests = declared(&file, &std::fs::read_to_string(&path).unwrap());
            out.insert(file, tests);
        }
    }
}

#[test]
fn each_area_stays_within_its_number_of_tests() {
    let root = tidy::workspace_root();
    let mut files = BTreeMap::new();
    for dir in ["crates", "frontend/src", "frontend/e2e"] {
        walk(&root, &root.join(dir), &mut files);
    }
    assert!(
        files["crates/tidy/tests/test_count.rs"] > 0,
        "the walk reads the tests"
    );
    let failures = check(
        &files,
        &read_limits(&std::fs::read_to_string(root.join(LIMITS)).unwrap()),
    );
    assert!(
        failures.is_empty(),
        "number of tests per area:\n{}",
        failures.join("\n")
    );
}

#[test]
fn an_area_over_its_limit_or_far_below_it_is_named() {
    let limits = read_limits(
        "# a comment\n\ncrates/pdo 20\ncrates/pdo/tests 100\nfrontend/src/run 300\nfrontend/src/api.test.ts 45\ngone 5\n",
    );
    let files = [
        ("crates/pdo/src/lib.rs", 20),
        ("crates/pdo/tests/a.rs", 60),
        ("crates/pdo/tests/deep/b.rs", 41), // 101 for the longest path that holds them
        ("crates/pdo-new/src/lib.rs", 40),  // not under crates/pdo
        ("frontend/src/run/model/x.test.ts", 80),
        ("frontend/src/new/y.test.ts", 41),
        ("frontend/src/root.test.ts", 40), // its own area
        ("frontend/src/api.test.ts", 41),
    ];
    let mut files = files.map(|(file, tests)| (file.to_string(), tests)).into();
    let named = |files: &_| {
        let first = |s: &String| s.split(". ").next().unwrap().to_string();
        check(files, &limits).iter().map(first).collect::<Vec<_>>()
    };
    let mut expected = vec![
        "crates/pdo/tests: 101 tests, over its limit of 100",
        "frontend/src/new: 41 tests, over the 40 an area without a line may hold",
        "frontend/src/run: 80 tests for a limit of 300",
        "gone: no test left",
    ];
    assert_eq!(named(&files), expected);
    assert!(check(&files, &limits)[2].ends_with("Lower it to 88 in crates/tidy/test_limits.txt."));
    // A limit a quarter above the count, and ten, still means something.
    files.insert("frontend/src/run/model/x.test.ts".to_string(), 232);
    expected.remove(2);
    assert_eq!(named(&files), expected);
}

#[test]
fn a_table_counts_for_one_test() {
    let rust = "#[test]\nfn a() {}\n    #[tokio::test(flavor = \"multi_thread\")]\n    async fn b() {}\n#[cfg(test)]\nmod t;\n// #[test]\n";
    let front = "describe(\"x\", () => {\n  it(\"a\", () => {});\n  it.each([\n    [1],\n    [2],\n  ])(\"b %s\", () => {});\n  item(1);\n});\n";
    let e2e = "test.describe(\"x\", () => {\n  test.beforeEach(() => {});\n  test.skip(!ready, \"no tmux\");\n  test(\"a\", async () => {});\n});\n";
    let counts = [("a.rs", rust), ("a.test.ts", front), ("a.spec.ts", e2e)]
        .map(|(file, source)| declared(file, source));
    assert_eq!(counts, [2, 2, 1]);
}
