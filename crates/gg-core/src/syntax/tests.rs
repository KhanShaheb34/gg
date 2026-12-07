use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::classes::CLASSES;
use super::engine::{Run, State, colour_file};
use super::job::{Job, Side, align_of, colour};
use super::*;
use crate::dto::{DiffHunk, DiffLineKind};

fn budget(cancel: &AtomicBool) -> Budget<'_> {
    Budget {
        deadline: Instant::now() + Duration::from_secs(120),
        cancel,
    }
}

fn lines(text: &str) -> Vec<String> {
    lines_of(text.as_bytes()).unwrap()
}

/// `text` coloured as file `path` on one thread, line by line.
fn one_thread(path: &str, text: &[String]) -> Run {
    let syntax = detect(path, None).unwrap();
    let cancel = AtomicBool::new(false);
    colour_file(syntax, text, text.len(), 1, budget(&cancel)).unwrap()
}

/// The pieces of a line's tokens: (text, class letter).
fn pieces(line: &str, tokens: &str) -> Vec<(String, char)> {
    let units: Vec<u16> = line.encode_utf16().collect();
    let mut out = Vec::new();
    let mut at = 0;
    let mut chars = tokens.chars().peekable();
    while let Some(class) = chars.next() {
        let mut n = String::new();
        while let Some(d) = chars.peek().filter(|c| c.is_ascii_digit()) {
            n.push(*d);
            chars.next();
        }
        let n: usize = n.parse().unwrap();
        out.push((String::from_utf16_lossy(&units[at..at + n]), class));
        at += n;
    }
    assert_eq!(at, units.len(), "tokens cover {line:?} exactly: {tokens}");
    out
}

/// The class letter of `piece` (the first piece of the line that holds it whole) in `line`
/// of file `path` (`text` its whole content).
fn class_in(path: &str, text: &str, line: usize, piece: &str) -> char {
    let ls = lines(text);
    let run = one_thread(path, &ls);
    if run.tokens[line - 1].is_empty() {
        return 'a';
    }
    // Every piece the text overlaps must be of the class: one of them is '*' when they differ.
    let Some(start) = ls[line - 1].find(piece) else {
        panic!("{piece:?} not in line {line} of {path}");
    };
    let end = start + piece.len();
    let mut at = 0;
    let mut classes = Vec::new();
    for (t, c) in pieces(&ls[line - 1], &run.tokens[line - 1]) {
        if at < end && at + t.len() > start {
            classes.push(c);
        }
        at += t.len();
    }
    match classes.as_slice() {
        [first, rest @ ..] if rest.iter().all(|c| c == first) => *first,
        _ => '*',
    }
}

fn letter(c: Class) -> char {
    c.letter()
}

use super::classes::Class;

#[test]
fn every_language_is_found_by_its_name() {
    for (path, name) in [
        ("src/main.rs", "Rust"),
        ("src/app.ts", "TypeScript"),
        ("src/types.d.ts", "TypeScript"),
        ("src/App.tsx", "TypeScriptReact"),
        ("src/App.jsx", "TypeScriptReact"),
        ("src/app.js", "JavaScript"),
        ("src/app.mjs", "JavaScript"),
        ("src/App.svelte", "Svelte"),
        ("src/App.vue", "Vue Component"),
        ("package.json", "JSON"),
        ("ci.yml", "YAML"),
        ("ci.yaml", "YAML"),
        ("Cargo.toml", "TOML"),
        ("Cargo.lock", "TOML"),
        ("README.md", "Markdown"),
        ("index.html", "HTML"),
        ("app.css", "CSS"),
        ("app.scss", "SCSS"),
        ("tool.py", "Python"),
        ("main.go", "Go"),
        ("Main.java", "Java"),
        ("Main.kt", "Kotlin"),
        ("build.gradle.kts", "Kotlin"),
        ("App.swift", "Swift"),
        ("main.c", "C"),
        ("main.cpp", "C++"),
        ("main.hpp", "C++"),
        ("Program.cs", "C#"),
        ("app.rb", "Ruby"),
        ("Gemfile", "Ruby"),
        ("index.php", "PHP"),
        ("build.sh", "Bourne Again Shell (bash)"),
        (".zshrc", "Bourne Again Shell (bash)"),
        ("schema.sql", "SQL"),
        ("Dockerfile", "Dockerfile"),
        ("Dockerfile.dev", "Dockerfile"),
        ("Containerfile", "Dockerfile"),
        ("Makefile", "Makefile"),
        ("rules.mk", "Makefile"),
    ] {
        assert_eq!(
            detect(path, None).map(|s| s.name.as_str()),
            Some(name),
            "{path}"
        );
    }
    // Unknown: plain.
    for path in ["notes.txt", "LICENSE", "data.bin", "a.unknown"] {
        assert!(detect(path, None).is_none(), "{path}");
    }
    // A script by its first line.
    assert_eq!(
        detect("scripts/release", Some("#!/bin/sh")).map(|s| s.name.as_str()),
        Some("Bourne Again Shell (bash)")
    );
    assert_eq!(
        detect("tools/run", Some("#!/usr/bin/env python3")).map(|s| s.name.as_str()),
        Some("Python")
    );
    assert!(detect("tools/run", Some("hello")).is_none());
}

#[test]
fn every_language_gives_sensible_classes() {
    let k = letter(Class::Keyword);
    let s = letter(Class::String);
    let c = letter(Class::Comment);
    let n = letter(Class::Number);
    let f = letter(Class::Function);
    let t = letter(Class::Type);
    let p = letter(Class::Property);
    let tag = letter(Class::Tag);
    let attr = letter(Class::Attribute);
    let h = letter(Class::Heading);
    #[rustfmt::skip]
    // (file, its text, [(line, a piece of it, its class)]).
    type Case<'a> = (&'a str, &'a str, &'a [(usize, &'a str, char)]);
    let cases: &[Case] = &[
        (
            "a.rs",
            "// note\nfn main() {\n    let x = \"hi\";\n    let y = 42;\n}\nstruct Cart;\n",
            &[
                (1, "note", c),
                (2, "fn", k),
                (2, "main", f),
                (3, "\"hi\"", s),
                (4, "42", n),
                (6, "Cart", t),
            ],
        ),
        (
            "a.ts",
            "// note\nexport function total(items: Item[]): number {\n  const s = \"hi\";\n  return 42;\n}\n",
            &[
                (1, "note", c),
                (2, "function", k),
                (2, "total", f),
                (3, "\"hi\"", s),
                (4, "return", k),
                (4, "42", n),
            ],
        ),
        (
            "a.tsx",
            "export const A = () => <div className=\"x\">hi</div>;\n",
            &[
                (1, "const", k),
                (1, "div", tag),
                (1, "className", attr),
                (1, "\"x\"", s),
            ],
        ),
        (
            "a.js",
            "// note\nfunction f() { return 'x'; }\n",
            &[(1, "note", c), (2, "function", k), (2, "'x'", s)],
        ),
        (
            "a.svelte",
            "<script lang=\"ts\">\n  let count: number = 0;\n</script>\n<button on:click={inc}>Add</button>\n",
            &[(2, "let", k), (2, "0", n), (4, "button", tag)],
        ),
        (
            "a.vue",
            "<template>\n  <div class=\"x\"></div>\n</template>\n<script>\nexport default { name: 'A' }\n</script>\n",
            &[
                (2, "div", tag),
                (2, "class", attr),
                (5, "export", k),
                (5, "'A'", s),
            ],
        ),
        (
            "a.json",
            "{\n  \"name\": \"gg\",\n  \"n\": 1,\n  \"ok\": true\n}\n",
            &[(2, "\"name\"", p), (2, "\"gg\"", s), (3, "1", n)],
        ),
        (
            "a.yml",
            "# note\nname: gg\non:\n  push: [main]\nretries: 2\n",
            &[(1, "note", c), (2, "name", p), (5, "2", n)],
        ),
        (
            "a.toml",
            "# note\n[package]\nname = \"gg\"\nversion = 1\n",
            &[
                (1, "note", c),
                (3, "name", p),
                (3, "\"gg\"", s),
                (4, "1", n),
            ],
        ),
        ("a.md", "# Title\n\nSome `code` here.\n", &[(1, "Title", h)]),
        (
            "a.html",
            "<!-- note -->\n<div class=\"x\">hi</div>\n",
            &[
                (1, "note", c),
                (2, "div", tag),
                (2, "class", attr),
                (2, "\"x\"", s),
            ],
        ),
        (
            "a.css",
            "/* note */\n.a { color: red; margin: 4px; }\n",
            &[(1, "note", c), (2, "color", p), (2, "4", n)],
        ),
        (
            "a.scss",
            "// note\n$x: 4px;\n.a { margin: $x; }\n",
            &[(1, "note", c), (3, "margin", p)],
        ),
        (
            "a.py",
            "# note\ndef total(items):\n    return \"hi\" + str(42)\n",
            &[
                (1, "note", c),
                (2, "def", k),
                (2, "total", f),
                (3, "\"hi\"", s),
                (3, "42", n),
            ],
        ),
        (
            "a.go",
            "// note\nfunc main() {\n\tx := \"hi\"\n}\n",
            &[
                (1, "note", c),
                (2, "func", k),
                (2, "main", f),
                (3, "\"hi\"", s),
            ],
        ),
        (
            "A.java",
            "// note\npublic class A {\n  int x = 42;\n}\n",
            &[(1, "note", c), (2, "class", k), (2, "A", t), (3, "42", n)],
        ),
        (
            "A.kt",
            "// note\nfun main() {\n    val s = \"hi\"\n}\n",
            &[
                (1, "note", c),
                (2, "fun", k),
                (3, "val", k),
                (3, "\"hi\"", s),
            ],
        ),
        (
            "A.swift",
            "// note\nfunc main() {\n    let s = \"hi\"\n}\n",
            &[
                (1, "note", c),
                (2, "func", k),
                (3, "let", k),
                (3, "\"hi\"", s),
            ],
        ),
        (
            "a.c",
            "/* note */\nint main(void) {\n    return 42;\n}\n",
            &[
                (1, "note", c),
                (2, "int", t),
                (3, "return", k),
                (3, "42", n),
            ],
        ),
        (
            "a.cpp",
            "// note\n#include <vector>\nint main() { return 0; }\n",
            &[(1, "note", c), (2, "#include", k), (3, "return", k)],
        ),
        (
            "a.cs",
            "// note\npublic class A { int x = 42; }\n",
            &[(1, "note", c), (2, "class", k), (2, "42", n)],
        ),
        (
            "a.rb",
            "# note\ndef total\n  \"hi\"\nend\n",
            &[(1, "note", c), (2, "def", k), (3, "\"hi\"", s)],
        ),
        (
            "a.php",
            "<?php\n// note\nfunction f() { return 'x'; }\n",
            &[(2, "note", c), (3, "function", k), (3, "'x'", s)],
        ),
        (
            "a.sh",
            "#!/bin/sh\n# note\nif [ -f x ]; then echo \"hi\"; fi\n",
            &[(2, "note", c), (3, "if", k), (3, "\"hi\"", s)],
        ),
        (
            "a.sql",
            "-- note\nSELECT name FROM users WHERE id = 42;\n",
            &[(1, "note", c), (2, "SELECT", k), (2, "42", n)],
        ),
        (
            "Dockerfile",
            "# note\nFROM alpine:3\nRUN echo \"hi\"\n",
            &[(1, "note", c), (2, "FROM", k), (3, "RUN", k)],
        ),
        (
            "Makefile",
            "# note\nall: build\n\techo \"hi\"\n",
            &[(1, "note", c)],
        ),
    ];
    let mut wrong = Vec::new();
    for (path, text, checks) in cases {
        for (line, piece, want) in *checks {
            let got = class_in(path, text, *line, piece);
            if got != *want {
                wrong.push(format!(
                    "{path} line {line}: {piece:?} is {}, not {:?}",
                    CLASSES
                        .get((got as u8).wrapping_sub(b'a') as usize)
                        .map_or("mixed".to_owned(), |c| format!("{c:?}")),
                    CLASSES[(*want as u8 - b'a') as usize]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Files of the repository's own, and odd ones: colouring on several threads gives what one
/// thread gives, line for line, wherever the pieces were cut (inside a comment, a string, a
/// block).
#[test]
fn several_threads_give_what_one_gives() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<(String, String)> = [
        "src/lib/ipc.ts",
        "src/lib/components/DiffView.svelte",
        "crates/gg-core/src/git/diff.rs",
        "src/app.css",
        "README.md",
    ]
    .iter()
    .map(|f| {
        (
            f.to_string(),
            std::fs::read_to_string(root.join(f)).unwrap(),
        )
    })
    .collect();
    // A block comment and a template string across every cut.
    let mut odd = String::from("/*\n");
    for i in 0..600 {
        odd.push_str(&format!("function f{i}() {{ return {i}; }}\n"));
    }
    odd.push_str("*/\nconst s = `\n");
    for i in 0..600 {
        odd.push_str(&format!("line {i}\n"));
    }
    odd.push_str("`;\n");
    files.push(("odd.ts".into(), odd));
    let cancel = AtomicBool::new(false);
    for (path, text) in &files {
        let ls = lines(text);
        let syntax = detect(path, None).unwrap();
        let one = one_thread(path, &ls);
        for threads in [2, 3, 4, 8] {
            let many = colour_file(syntax, &ls, ls.len(), threads, budget(&cancel)).unwrap();
            assert_eq!(many.tokens, one.tokens, "{path} on {threads} threads");
            assert_eq!(many.states.len(), one.states.len());
            assert!(many.states == one.states, "{path}: states");
        }
    }
}

/// Runs `git diff --no-index` of `old` and `new` (as `path`) and reads its hunks.
fn hunks_of(path: &str, old: &str, new: &str) -> Vec<DiffHunk> {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a").join(path);
    let b = dir.path().join("b").join(path);
    std::fs::create_dir_all(a.parent().unwrap()).unwrap();
    std::fs::create_dir_all(b.parent().unwrap()).unwrap();
    std::fs::write(&a, old).unwrap();
    std::fs::write(&b, new).unwrap();
    let out = std::process::Command::new("git")
        // Whatever the user's git configuration says (diff.interHunkContext, prefixes).
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "diff",
            "--no-index",
            "--no-color",
            "-U3",
            "--inter-hunk-context=0",
        ])
        .arg(&a)
        .arg(&b)
        .output()
        .unwrap();
    let sections = crate::git::diff::parse_patch(&out.stdout);
    sections
        .into_iter()
        .next()
        .map(|s| s.hunks)
        .unwrap_or_default()
}

fn side(text: &str, blob: Option<&str>) -> Side {
    let bytes = text.as_bytes().to_vec();
    Side {
        blob: blob.map(str::to_owned),
        read: Box::new(move || Some(bytes)),
    }
}

/// What each diff line should get: each side coloured whole on one thread.
fn reference(path: &str, old: &str, new: &str, hunks: &[DiffHunk]) -> Vec<String> {
    let (o, n) = (lines(old), lines(new));
    let (ro, rn) = (one_thread(path, &o), one_thread(path, &n));
    hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| match (l.kind, l.old, l.new) {
            (DiffLineKind::Add | DiffLineKind::Context, _, Some(x)) => {
                rn.tokens[x as usize - 1].to_string()
            }
            (DiffLineKind::Del, Some(x), _) => ro.tokens[x as usize - 1].to_string(),
            _ => String::new(),
        })
        .collect()
}

fn colours_of(path: &str, old: Option<&str>, new: Option<&str>, hunks: &[DiffHunk]) -> Vec<String> {
    let cancel = AtomicBool::new(false);
    colour(
        Job {
            path: path.into(),
            hunks: hunks.to_vec(),
            old: old.map(|t| side(t, None)),
            new: new.map(|t| side(t, None)),
            alone: false,
        },
        4,
        budget(&cancel),
        &mut |_| {},
    )
    .unwrap()
}

/// Each diff line gets its own side's line: the old side worked out from the new side's
/// states where the two are the same is what colouring the old file whole gives, and a
/// comment that starts above a hunk colours the hunk's lines as comment.
#[test]
fn spans_land_on_their_lines_old_and_new() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let old = std::fs::read_to_string(root.join("src/lib/ipc.ts")).unwrap();
    let mut new_lines: Vec<String> = old.lines().map(str::to_owned).collect();
    // Changes all over: a line changed, lines removed, lines added, a comment opened above
    // a hunk and closed far below it.
    new_lines[5] = "// changed at the top".into();
    new_lines.drain(40..44);
    new_lines.insert(100, "export const added = \"a new line\";".into());
    // Where the file has no comment of its own for sixty lines (wherever that is as the file
    // grows), so that nothing closes the one opened here before the line edited inside it.
    let open = (200..new_lines.len() - 60)
        .find(|&i| {
            new_lines[i..i + 60]
                .iter()
                .all(|l| !l.contains("*/") && !l.contains("/*"))
        })
        .expect("sixty lines of ipc.ts with no block comment");
    new_lines.insert(open, "/* a comment opened here".into());
    new_lines.insert(open + 60, "   and closed here */".into());
    new_lines[open + 30] = format!("{} // edited inside the comment", new_lines[open + 30]);
    new_lines[400] = "export function replaced(): number { return 1; }".into();
    let new = new_lines.join("\n") + "\n";
    let hunks = hunks_of("ipc.ts", &old, &new);
    assert!(hunks.len() >= 5, "{}", hunks.len());
    let got = colours_of("src/lib/ipc.ts", Some(&old), Some(&new), &hunks);
    assert_eq!(got, reference("ipc.ts", &old, &new, &hunks));
    // The line edited inside the new comment (far below where it opened) is all comment.
    let (at, line) = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .enumerate()
        .find(|(_, l)| l.text.contains("edited inside the comment"))
        .unwrap();
    assert!(line.kind == DiffLineKind::Add);
    assert_eq!(
        got[at]
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect::<String>(),
        "b",
        "{}",
        got[at]
    );
    // Its old line (removed) is code again, not comment.
    assert!(
        got[at - 1].contains('d') || got[at - 1].contains('g') || got[at - 1].contains('f'),
        "{}",
        got[at - 1]
    );

    // A file added (new side only), and removed (old side only).
    let added = hunks_of("n.ts", "", &new);
    assert_eq!(
        colours_of("n.ts", None, Some(&new), &added),
        reference("n.ts", "", &new, &added)
    );
    let gone = hunks_of("n.ts", &old, "");
    assert_eq!(
        colours_of("n.ts", Some(&old), None, &gone),
        reference("n.ts", &old, "", &gone)
    );
}

/// A line whose text is not the file's (it changed after the diff was read) stays plain; the
/// others keep their colours.
#[test]
fn a_line_not_the_files_stays_plain() {
    let old = "fn a() {}\nfn b() {}\nfn c() {}\n";
    let new = "fn a() {}\nfn B() {}\nfn c() {}\n";
    let hunks = hunks_of("x.rs", old, new);
    let disk = "fn a() {}\nfn changed_since() {}\nfn c() {}\n";
    let got = colours_of("x.rs", Some(old), Some(disk), &hunks);
    let kinds: Vec<_> = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| l.kind)
        .collect();
    for (k, t) in kinds.iter().zip(&got) {
        match k {
            DiffLineKind::Add => assert_eq!(t, "", "the added line is not the file's"),
            _ => assert!(!t.is_empty()),
        }
    }
}

/// A pull request's hunks are each coloured on their own, from their first line.
#[test]
fn a_pull_requests_hunks_are_coloured_alone() {
    let patch = "@@ -10,4 +10,4 @@ fn a() {\n     let x = 1;\n-    let s = \"old\";\n+    let s = \"new\";\n     // a comment\n }\n@@ -40,2 +40,3 @@\n fn b() {}\n+fn c() { 42 }\n";
    let hunks = crate::git::diff::parse_hunks(patch);
    let cancel = AtomicBool::new(false);
    let got = colour(
        Job {
            path: "src/x.rs".into(),
            hunks: hunks.clone(),
            old: None,
            new: None,
            alone: true,
        },
        4,
        budget(&cancel),
        &mut |_| {},
    )
    .unwrap();
    let texts: Vec<&str> = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(got.len(), texts.len());
    let class_of = |line: usize, piece: &str| -> char {
        let mut at = 0;
        for (t, c) in pieces(texts[line], &got[line]) {
            if texts[line][at..at + t.len()].contains(piece) {
                return c;
            }
            at += t.len();
        }
        panic!("{piece} in {}", texts[line]);
    };
    assert_eq!(class_of(1, "\"old\""), 'c');
    assert_eq!(class_of(2, "\"new\""), 'c');
    assert_eq!(class_of(3, "comment"), 'b');
    assert_eq!(class_of(6, "42"), 'e');
    // A hunk that starts inside a comment is coloured as code at its top: nothing above it.
    let hunks = crate::git::diff::parse_hunks(
        "@@ -2,2 +2,2 @@\n still a comment */\n-fn a() {}\n+fn b() {}\n",
    );
    let got = colour(
        Job {
            path: "x.rs".into(),
            hunks,
            old: None,
            new: None,
            alone: true,
        },
        1,
        budget(&cancel),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(got.len(), 3);
}

/// Past the caps (a long line, too many lines) the file stays plain, and so does a language
/// gg has no definition for.
#[test]
fn past_the_caps_and_unknown_files_stay_plain() {
    let long = format!("let x = \"{}\";\n", "a".repeat(MAX_LINE_BYTES));
    assert!(lines_of(long.as_bytes()).is_none());
    let many = "x\n".repeat(MAX_FILE_LINES + 1);
    assert!(lines_of(many.as_bytes()).is_none());
    assert!(lines_of("x\n".repeat(MAX_FILE_LINES).as_bytes()).is_some());
    let new = format!("fn a() {{}}\n{long}");
    let hunks = hunks_of("x.rs", "fn a() {}\n", &new);
    assert!(
        colours_of("x.rs", Some("fn a() {}\n"), Some(&new), &hunks)
            .iter()
            .all(String::is_empty)
    );
    let hunks = hunks_of("notes.txt", "a\n", "b\n");
    let cancel = AtomicBool::new(false);
    let got = colour(
        Job {
            path: "notes.txt".into(),
            hunks,
            old: Some(side("a\n", None)),
            new: Some(side("b\n", None)),
            alone: false,
        },
        1,
        budget(&cancel),
        &mut |_| {},
    );
    assert_eq!(got, Err(Stopped::Plain));
}

/// A colouring stops once its budget is spent, or once a newer request sets its flag.
#[test]
fn the_budget_and_a_newer_request_stop_it() {
    let text: String = (0..5_000)
        .map(|i| format!("export const v{i} = {{ a: [{i}, \"x\"] }};\n"))
        .collect();
    let ls = lines(&text);
    let syntax = detect("a.ts", None).unwrap();
    let cancel = AtomicBool::new(false);
    let t = Instant::now();
    let over = colour_file(
        syntax,
        &ls,
        ls.len(),
        4,
        Budget {
            // Spent before it starts: it stops at its first check, however fast the machine.
            deadline: Instant::now(),
            cancel: &cancel,
        },
    );
    assert_eq!(over.err(), Some(Stopped::OverBudget));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let cancel = AtomicBool::new(true);
    assert_eq!(
        colour_file(syntax, &ls, ls.len(), 4, budget(&cancel)).err(),
        Some(Stopped::Cancelled)
    );
}

/// What an old line is to the new file, across hunks that add and remove lines.
#[test]
fn old_lines_align_with_the_new_ones() {
    use super::engine::Align::{Removed, Same};
    let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\n";
    let new = "a\nB\nc\nd\ne\nf\ng\nh\nX\nY\ni\nj\nl\n";
    let hunks = hunks_of("t.txt", old, new);
    let align = align_of(&hunks, 12);
    assert_eq!(
        align,
        [
            Same(1),
            Removed,
            Same(3),
            Same(4),
            Same(5),
            Same(6),
            Same(7),
            Same(8),
            Same(11),
            Same(12),
            Removed,
            Same(13)
        ]
    );
}

/// The state a piece is guessed to start in is a real one: a blank first line's.
#[test]
fn states_compare_by_value() {
    let syntax = detect("a.rs", None).unwrap();
    assert_eq!(State::fresh(syntax), State::fresh(syntax));
}

/// How fast whole files colour (run with --release --ignored --nocapture).
#[test]
#[ignore]
fn timing() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let t = Instant::now();
    let _ = set();
    println!("load: {:?}", t.elapsed());
    for file in [
        "src/lib/ipc.ts",
        "src/lib/components/DiffView.svelte",
        "crates/gg-core/src/git/diff.rs",
        "src/app.css",
        "README.md",
        "src/lib/types.ts",
    ] {
        let content = std::fs::read(root.join(file)).unwrap();
        let ls = lines_of(&content).unwrap();
        let syntax = detect(file, None).unwrap();
        let cancel = AtomicBool::new(false);
        for threads in [1, 4] {
            let t = Instant::now();
            colour_file(syntax, &ls, ls.len(), threads, budget(&cancel)).unwrap();
            let first = t.elapsed();
            let t = Instant::now();
            colour_file(syntax, &ls, ls.len(), threads, budget(&cancel)).unwrap();
            println!(
                "{file} ({}): {} lines, {threads} threads: first {:?}, again {:?}",
                syntax.name,
                ls.len(),
                first,
                t.elapsed()
            );
        }
    }
}

/// Prints the scopes of GG_SCOPES_FILE's lines (as GG_SCOPES_PATH), piece by piece.
#[test]
#[ignore]
fn print_scopes() {
    let Ok(file) = std::env::var("GG_SCOPES_FILE") else {
        return;
    };
    let path = std::env::var("GG_SCOPES_PATH").unwrap_or(file.clone());
    let text = std::fs::read_to_string(&file).unwrap();
    let syntax = detect(&path, None).unwrap();
    let mut state = syntect::parsing::ParseState::new(syntax);
    let mut stack = syntect::parsing::ScopeStack::new();
    let mut c = super::classes::Classifier::default();
    for line in text.lines() {
        let l = format!("{line}\n");
        let ops = state.parse_line(&l, set()).unwrap();
        let mut at = 0;
        println!("{line}");
        for (pos, op) in ops
            .iter()
            .map(|(p, o)| (*p, o))
            .chain([(l.len(), &syntect::parsing::ScopeStackOp::Noop)])
        {
            if pos > at {
                let names: Vec<String> =
                    stack.as_slice().iter().map(|s| s.build_string()).collect();
                println!(
                    "  {:?} {:?} {}",
                    &l[at..pos],
                    c.class_of(stack.as_slice()),
                    names.join(" ")
                );
                at = pos;
            }
            let _ = stack.apply(op);
        }
    }
}

/// A pull request's lines come from GitHub, of any length and number: past the caps (one very
/// long line, or too many bytes in all) they stay plain, and nothing of them is parsed; the
/// same rule as a file's, in the parser's own way in (`within_caps`).
#[test]
fn a_pull_requests_lines_past_the_caps_stay_plain() {
    let long = format!(
        "@@ -1 +1 @@\n-let a = 1;\n+let a = \"{}\";\n",
        "x".repeat(MAX_LINE_BYTES)
    );
    let many: String = std::iter::once("@@ -0,0 +1,12000 @@\n".to_owned())
        .chain((0..12_000).map(|i| format!("+let v{i} = \"{}\";\n", "y".repeat(100))))
        .collect();
    assert!(many.len() > MAX_FILE_BYTES);
    let cancel = AtomicBool::new(false);
    for patch in [&long, &many] {
        let hunks = crate::git::diff::parse_hunks(patch);
        assert!(!within_caps(
            hunks.iter().flat_map(|h| &h.lines).map(|l| l.text.as_str())
        ));
        let job = Job {
            path: "a.ts".into(),
            hunks,
            old: None,
            new: None,
            alone: true,
        };
        // Over budget already: a guard that let it through would stop as over budget instead.
        let spent = Budget {
            deadline: Instant::now(),
            cancel: &cancel,
        };
        assert_eq!(colour(job, 4, spent, &mut |_| {}), Err(Stopped::Plain));
    }
    // The parser's ways in refuse it too, whatever path leads there.
    let syntax = detect("a.ts", None).unwrap();
    let ls = vec!["x".repeat(MAX_LINE_BYTES + 1)];
    assert_eq!(
        colour_file(syntax, &ls, 1, 1, budget(&cancel)).err(),
        Some(Stopped::Plain)
    );
    assert!(within_caps(["a", "b"]));
}

/// Every regular expression of the definitions gg ships compiles with fancy-regex: syntect
/// compiles them when first used and panics on one that does not, and the release build aborts
/// on a panic (it does not unwind), so none may be left to fail there.
#[test]
fn every_shipped_regular_expression_compiles() {
    use std::collections::BTreeMap;

    use syntect::parsing::Regex;
    use syntect::parsing::syntax_definition::{Context, Pattern};

    /// syntect's crate-private `LazyContexts`, field for field (as `examples/syntax_dump.rs`).
    #[derive(serde::Deserialize)]
    struct Lazy {
        #[allow(dead_code)]
        context_ids: BTreeMap<String, (usize, usize)>,
        contexts: Vec<Context>,
    }
    let v = serde_json::to_value(set()).unwrap();
    let mut checked = 0;
    for s in v["syntaxes"].as_array().unwrap() {
        let bytes: Vec<u8> = serde_json::from_value(s["serialized_lazy_contexts"].clone()).unwrap();
        let lazy: Lazy = syntect::dumps::from_binary(&bytes);
        for context in &lazy.contexts {
            for p in &context.patterns {
                if let Pattern::Match(m) = p {
                    // One that takes a match's captures is compiled once they are filled in (as
                    // syntect does, escaped): here with a plain letter for each.
                    let re = if m.has_captures {
                        with_captures(m.regex.regex_str())
                    } else {
                        m.regex.regex_str().to_owned()
                    };
                    assert!(Regex::try_compile(&re).is_none(), "{}: {re:?}", s["name"]);
                    // Its Unicode classes were made ASCII when the dump was written (they made
                    // the compiled patterns many times larger).
                    for class in ["\\p{L}", "\\p{N}", "\\p{Nd}", "\\w", "\\d"] {
                        assert!(!re.contains(class), "{}: {class} in {re:?}", s["name"]);
                    }
                    checked += 1;
                }
            }
        }
    }
    // The first-line matchers too (a script without an extension is told by one).
    for s in set().syntaxes() {
        if let Some(re) = &s.first_line_match {
            assert!(
                Regex::try_compile(re).is_none(),
                "{}: first line {re:?}",
                s.name
            );
        }
    }
    assert!(checked > 1000, "{checked}");
}

/// `re` with each reference to a capture (`\1`) filled in with a plain letter, as syntect fills
/// them with the captured text, escaped.
fn with_captures(re: &str) -> String {
    let mut out = String::new();
    let mut chars = re.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some(d) if d.is_ascii_digit() => out.push('x'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The old side takes the new side's state only across lines that are the same in both as
/// read: a file changed on the disk since its diff (a comment opened at its top) does not
/// lend its state to the old side's removed lines.
#[test]
fn the_old_side_leans_only_on_lines_the_same_as_read() {
    let old = "fn a() {}\nfn b() {}\nfn c() { let x = 1; }\nfn d() {}\n";
    let new = "fn a() {}\nfn b() {}\nfn c() { let x = 2; }\nfn d() {}\n";
    let hunks = hunks_of("x.rs", old, new);
    // The disk now opens a comment at the top: its states are a comment's from line 1 on.
    let disk = "/*\nfn b() {}\nfn c() { let x = 2; }\nfn d() {}\n";
    let got = colours_of("x.rs", Some(old), Some(disk), &hunks);
    let want = reference("x.rs", old, new, &hunks);
    let lines: Vec<_> = hunks.iter().flat_map(|h| &h.lines).collect();
    for ((l, g), w) in lines.iter().zip(&got).zip(&want) {
        if l.kind == DiffLineKind::Del {
            assert_eq!(g, w, "the removed line is coloured as the old file has it");
            assert!(g.contains('d'), "code, not comment: {g}");
        }
    }
}

/// Line numbers past the caps (a change far down a huge file) leave that side plain at once:
/// nothing is prepared for them.
#[test]
fn line_numbers_past_the_caps_prepare_nothing() {
    let hunks =
        crate::git::diff::parse_hunks("@@ -100000000,1 +100000000,1 @@\n-fn a() {}\n+fn b() {}\n");
    let t = Instant::now();
    let got = colours_of("x.rs", Some("fn a() {}\n"), Some("fn b() {}\n"), &hunks);
    assert!(got.iter().all(String::is_empty), "{got:?}");
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
}

/// A side whose lines grow past the caps once read lossily stays plain alone: the other side
/// is still coloured.
#[test]
fn a_side_past_the_caps_once_read_leaves_the_other_coloured() {
    let mut bad = b"fn a() { // ".to_vec();
    bad.extend(std::iter::repeat_n(0xffu8, 1_500));
    bad.extend(b"\n}\n");
    assert!(bad.len() < MAX_LINE_BYTES + 20);
    assert!(lines_of(&bad).is_none(), "4,500 bytes once read");
    let old = String::from_utf8_lossy(&bad).into_owned();
    let new = "fn b() {\n}\n";
    let hunks = hunks_of("x.rs", &old, new);
    let cancel = AtomicBool::new(false);
    let got = colour(
        Job {
            path: "x.rs".into(),
            hunks: hunks.clone(),
            old: Some(Side {
                blob: None,
                read: Box::new(move || Some(bad)),
            }),
            new: Some(side(new, None)),
            alone: false,
        },
        2,
        budget(&cancel),
        &mut |_| {},
    )
    .unwrap();
    let lines: Vec<_> = hunks.iter().flat_map(|h| &h.lines).collect();
    for (l, g) in lines.iter().zip(&got) {
        match l.kind {
            DiffLineKind::Del => assert_eq!(g, "", "the old side stays plain"),
            DiffLineKind::Add if l.text.starts_with("fn") => assert!(g.contains('d'), "{g}"),
            _ => {}
        }
    }
}

/// Content from the disk whose colours are kept is still checked against the diff's lines: a
/// line the file no longer has stays plain.
#[test]
fn kept_colours_of_the_disk_are_checked_against_the_diff() {
    let unique = format!("fn kept_{}() {{}}\n", std::process::id());
    let b = format!("{unique}fn b() {{}}\n");
    let c = format!("{unique}fn c() {{}}\n");
    // C coloured and kept.
    let hunks_c = hunks_of("k.rs", "", &c);
    colours_of("k.rs", None, Some(&c), &hunks_c);
    // A diff read when the file was B; the disk is C again when the colours are worked out.
    let hunks_b = hunks_of("k.rs", "", &b);
    let got = colours_of("k.rs", None, Some(&c), &hunks_b);
    let lines: Vec<_> = hunks_b.iter().flat_map(|h| &h.lines).collect();
    for (l, g) in lines.iter().zip(&got) {
        if l.text == "fn b() {}" {
            assert_eq!(g, "", "not the file's line: plain");
        } else {
            assert!(!g.is_empty());
        }
    }
}

/// A file changed through and through (more removed lines than kept): the old side is
/// coloured on its own, beside the new side, and both are what one thread gives.
#[test]
fn a_file_changed_through_and_through_is_coloured_on_both_sides() {
    let old: String = (0..600)
        .map(|i| format!("export const v{i} = \"{i}\"; // {i}\n"))
        .collect();
    let new: String = old.lines().map(|l| format!("  {l}\n")).collect();
    let hunks = hunks_of("t.ts", &old, &new);
    let got = colours_of("t.ts", Some(&old), Some(&new), &hunks);
    assert_eq!(got, reference("t.ts", &old, &new, &hunks));
    assert!(got.iter().all(|t| !t.is_empty()));
}

/// What colouring files leaves in memory (run with --release --ignored --nocapture).
#[test]
#[ignore]
fn memory_after_colouring() {
    let threads: usize = std::env::var("GG_THREADS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(4);
    let rss = || {
        let out = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u64>()
            .unwrap()
            / 1024
    };
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    println!("start: {} MB", rss());
    let _ = set();
    println!("set read: {} MB", rss());
    let cancel = AtomicBool::new(false);
    for file in [
        "src/lib/ipc.ts",
        "src/lib/types.ts",
        "src/lib/components/DiffView.svelte",
        "crates/gg-core/src/git/diff.rs",
        "src/app.css",
        "README.md",
    ] {
        let ls = lines_of(&std::fs::read(root.join(file)).unwrap()).unwrap();
        let syntax = detect(file, None).unwrap();
        colour_file(syntax, &ls, ls.len(), threads, budget(&cancel)).unwrap();
        println!("after {file}: {} MB", rss());
    }
}

/// Letters past ASCII (the definitions' classes are ASCII ones): the line is still coloured
/// whole, its tokens covering every character, the code around them as code.
#[test]
fn letters_past_ascii_are_coloured_around() {
    let text = "const café = \"crème\"; // déjà vu\nlet ñ = 1;\n";
    let ls = lines(text);
    let run = one_thread("a.ts", &ls);
    for (l, t) in ls.iter().zip(&run.tokens) {
        pieces(l, t);
    }
    assert_eq!(class_in("a.ts", text, 1, "const"), 'd');
    assert_eq!(class_in("a.ts", text, 1, "\"crème\""), 'c');
    assert_eq!(class_in("a.ts", text, 1, "déjà vu"), 'b');
    assert_eq!(class_in("a.ts", text, 2, "1"), 'e');
}

/// A diff of more than its first rows hands those over first (what they are in the whole
/// answer), then every row.
#[test]
fn the_first_rows_come_first() {
    let old: String = (0..400)
        .map(|i| format!("export const v{i} = {i}; // {i}\n"))
        .collect();
    let new: String = old
        .lines()
        .enumerate()
        .map(|(i, l)| {
            if i % 5 == 0 {
                format!("{l} // changed\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    let hunks = hunks_of("f.ts", &old, &new);
    let rows: usize = hunks.iter().map(|h| h.lines.len()).sum();
    assert!(rows > super::job::FIRST_ROWS);
    let cancel = AtomicBool::new(false);
    let mut firsts = Vec::new();
    let all = colour(
        Job {
            path: "f.ts".into(),
            hunks: hunks.clone(),
            old: Some(side(&old, None)),
            new: Some(side(&new, None)),
            alone: false,
        },
        4,
        budget(&cancel),
        &mut |c| firsts.push(c),
    )
    .unwrap();
    assert_eq!(firsts.len(), 1);
    assert_eq!(firsts[0].len(), super::job::FIRST_ROWS);
    assert_eq!(firsts[0][..], all[..super::job::FIRST_ROWS]);
    assert_eq!(all, reference("f.ts", &old, &new, &hunks));
    // A small diff: every row at once, nothing first.
    let small = hunks_of("g.ts", "let a = 1;\n", "let a = 2;\n");
    let mut none = 0;
    colour(
        Job {
            path: "g.ts".into(),
            hunks: small,
            old: Some(side("let a = 1;\n", None)),
            new: Some(side("let a = 2;\n", None)),
            alone: false,
        },
        1,
        budget(&cancel),
        &mut |_| none += 1,
    )
    .unwrap();
    assert_eq!(none, 0);
}

/// Without a thread to be had (the system refuses one), the colouring does the work on its own
/// thread and gives the same colours: the pieces of a long file, the old side read meanwhile,
/// the old side coloured apart. Never a panic (the release build would abort on one).
#[test]
fn without_threads_the_colours_are_the_same() {
    // Changed through and through (the old side apart), and here and there (leaning on the
    // new); content no other test colours, so nothing of it is in the cache.
    for through in [true, false] {
        let old: String = (0..600)
            .map(|i| format!("export const w{through}{i} = \"{i}\"; // {i}\n"))
            .collect();
        let new: String = old
            .lines()
            .enumerate()
            .map(|(i, l)| match (through, i % 50) {
                (true, _) => format!("  {l}\n"),
                (false, 7) => format!("{l} // changed\n"),
                _ => format!("{l}\n"),
            })
            .collect();
        let hunks = hunks_of("t.ts", &old, &new);
        super::engine::NO_THREADS.with(|c| c.set(true));
        let without = colours_of("t.ts", Some(&old), Some(&new), &hunks);
        super::engine::NO_THREADS.with(|c| c.set(false));
        assert_eq!(without, reference("t.ts", &old, &new, &hunks));
        assert!(without.iter().all(|t| !t.is_empty()));
    }
}
