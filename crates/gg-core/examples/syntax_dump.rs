//! Writes `assets/syntaxes.bin`, the syntax definitions the diff view colours code with: the
//! languages gg covers (and what they embed), taken from two-face (the definitions the bat
//! project curates), with every other language dropped so the app stays small. Run it again
//! after moving to another two-face or syntect release:
//!
//!   cargo run -p gg-core --example syntax_dump --features syntax-dump
//!
//! `--list` prints every syntax of two-face's set (name, scope, extensions) and the licence
//! files of those kept, and writes nothing.
//!
//! two-face's set is already linked: each reference between contexts is a (syntax, context)
//! pair of numbers. A subset is made by keeping some syntaxes, numbering them afresh and
//! renumbering every reference; one to a syntax that is dropped (a Markdown fence in a language
//! gg does not cover, say) leads to Plain Text instead, as syntect does itself for an `embed`
//! of a syntax it does not have. Every regular expression kept is compiled once here with
//! fancy-regex (the app's engine), so one it cannot take is found now, not in the app.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use syntect::parsing::syntax_definition::{Context, Pattern};
use syntect::parsing::{Regex, SyntaxSet};

/// The syntaxes kept, by name: the languages gg covers. What they embed or include is kept
/// too only when listed here (a language a Markdown fence names, say, otherwise reads as
/// plain text).
const KEEP: &[&str] = &[
    "Plain Text",
    "Rust",
    "TypeScript",
    "TypeScriptReact",
    "JavaScript",
    "Regular Expressions (Javascript)",
    "Svelte",
    "Vue Component",
    "JSON",
    "YAML",
    "TOML",
    "Markdown",
    "HTML",
    "CSS",
    "SCSS",
    "Sass",
    "Python",
    "Regular Expressions (Python)",
    "Go",
    "Java",
    "Kotlin",
    "Swift",
    "C",
    "C++",
    "C#",
    "Ruby",
    "PHP",
    "PHP Source",
    "Bourne Again Shell (bash)",
    "Shell-Unix-Generic",
    "commands-builtin-shell-bash",
    "SQL",
    "Dockerfile",
    "Makefile",
];

/// The folders of two-face's licence files for the definitions kept (`--licences`); those of
/// sublimehq's Packages (the rest) are under that repository's own licence.
const LICENCES: &[&str] = &[
    "01_Packages/Rust/",
    "02_Extra/Docker/",
    "02_Extra/SCSS_Sass/",
    "02_Extra/Svelte/",
    "02_Extra/Swift/",
    "02_Extra/TOML/",
    "02_Extra/TypeScript/",
    "02_Extra/Vue/",
];

/// syntect's `LazyContexts` (crate-private), field for field: what each syntax's
/// `serialized_lazy_contexts` holds. The names in order, so the dump is the same each time.
#[derive(Serialize, Deserialize)]
struct Lazy {
    context_ids: BTreeMap<String, Id>,
    contexts: Vec<Context>,
}

/// syntect's `ContextId` (its fields are crate-private), field for field.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Id {
    syntax_index: usize,
    context_index: usize,
}

fn main() {
    let list = std::env::args().any(|a| a == "--list");
    let full = two_face::syntax::extra_newlines();
    let mut set = serde_json::to_value(&full).expect("the set serializes");
    let syntaxes = set["syntaxes"].as_array().expect("syntaxes").clone();
    let name_of = |s: &Value| s["name"].as_str().unwrap_or_default().to_owned();

    if list {
        for s in &syntaxes {
            println!(
                "{:40} {:28} {}",
                name_of(s),
                format!("{}", s["scope"]),
                s["file_extensions"]
            );
        }
    }

    // Which syntaxes stay, and their new numbers.
    let mut kept: Vec<usize> = Vec::new();
    for want in KEEP {
        let at = syntaxes
            .iter()
            .position(|s| name_of(s) == *want)
            .unwrap_or_else(|| panic!("no syntax named {want:?} in two-face's set"));
        kept.push(at);
    }
    kept.sort_unstable();
    let new_index: BTreeMap<usize, usize> = kept.iter().enumerate().map(|(n, &o)| (o, n)).collect();

    let lazies: Vec<Lazy> = syntaxes
        .iter()
        .map(|s| {
            let bytes: Vec<u8> =
                serde_json::from_value(s["serialized_lazy_contexts"].clone()).expect("bytes");
            syntect::dumps::from_binary(&bytes)
        })
        .collect();
    let plain_old = syntaxes
        .iter()
        .position(|s| name_of(s) == "Plain Text")
        .expect("Plain Text");
    let plain = Id {
        syntax_index: new_index[&plain_old],
        context_index: lazies[plain_old].context_ids["main"].context_index,
    };

    let mut dropped_refs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut new_syntaxes = Vec::new();
    for &old in &kept {
        let mut syntax = syntaxes[old].clone();
        let lazy = &lazies[old];
        let mut contexts = Vec::with_capacity(lazy.contexts.len());
        for context in &lazy.contexts {
            let mut v = serde_json::to_value(context).expect("a context serializes");
            ascii_classes(&mut v);
            renumber(&mut v, &new_index, plain, &mut |to| {
                dropped_refs
                    .entry(name_of(&syntaxes[old]))
                    .or_default()
                    .insert(name_of(&syntaxes[to]));
            });
            let context: Context = serde_json::from_value(v).expect("a context reads back");
            check_regexes(&name_of(&syntaxes[old]), &context);
            contexts.push(context);
        }
        let context_ids = lazy
            .context_ids
            .iter()
            .map(|(name, id)| {
                (
                    name.clone(),
                    Id {
                        syntax_index: new_index[&id.syntax_index],
                        context_index: id.context_index,
                    },
                )
            })
            .collect();
        let bytes = syntect::dumps::dump_binary(&Lazy {
            context_ids,
            contexts,
        });
        syntax["serialized_lazy_contexts"] = serde_json::to_value(bytes).expect("bytes");
        new_syntaxes.push(syntax);
    }
    set["syntaxes"] = Value::Array(new_syntaxes);
    let paths: Vec<(String, usize)> =
        serde_json::from_value(set["path_syntaxes"].clone()).expect("paths");
    let paths: Vec<(String, usize)> = paths
        .into_iter()
        .filter_map(|(p, i)| new_index.get(&i).map(|&n| (p, n)))
        .collect();
    set["path_syntaxes"] = serde_json::to_value(paths).expect("paths");

    let subset: SyntaxSet = serde_json::from_value(set).expect("the subset reads back");
    // The first-line matchers (a script without an extension is told by one) compile too.
    for s in subset.syntaxes() {
        if let Some(re) = &s.first_line_match
            && let Some(e) = Regex::try_compile(re)
        {
            panic!("{}: first line {re:?} does not compile: {e}", s.name);
        }
    }
    for s in subset.syntaxes() {
        println!("kept: {} ({:?})", s.name, s.file_extensions);
    }
    for (from, to) in &dropped_refs {
        println!(
            "{from}: references to dropped syntaxes lead to Plain Text: {}",
            to.iter().cloned().collect::<Vec<_>>().join(", ")
        );
    }
    if list {
        for l in two_face::acknowledgement::listing().for_syntaxes() {
            println!("licence: {} ({:?})", l.rel_path.display(), l.ty);
        }
        return;
    }
    if std::env::args().any(|a| a == "--licences") {
        // The licence texts of the definitions kept that come with one (for THIRD_PARTY_NOTICES.md).
        for l in two_face::acknowledgement::listing().for_syntaxes() {
            let path = l.rel_path.display().to_string();
            if LICENCES.iter().any(|f| path.contains(f)) {
                println!("=== {path} ({:?})\n{}\n", l.ty, l.text.trim_end());
            }
        }
        return;
    }
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/syntaxes.bin");
    std::fs::create_dir_all(out.parent().expect("a folder")).expect("assets/");
    let bytes = syntect::dumps::dump_binary(&subset);
    std::fs::write(&out, &bytes).expect("written");
    println!("wrote {} ({} bytes)", out.display(), bytes.len());
}

/// Renumbers every context id in `v` (a context as JSON: its prototype, and each reference
/// of its patterns): to the kept syntax's new number, or to Plain Text when its syntax is
/// dropped (`dropped` is told which).
fn renumber(
    v: &mut Value,
    new_index: &BTreeMap<usize, usize>,
    plain: Id,
    dropped: &mut impl FnMut(usize),
) {
    match v {
        Value::Object(map) => {
            if map.len() == 2
                && map.contains_key("syntax_index")
                && map.contains_key("context_index")
            {
                let id: Id = serde_json::from_value(Value::Object(map.clone())).expect("an id");
                let to = match new_index.get(&id.syntax_index) {
                    Some(&n) => Id {
                        syntax_index: n,
                        context_index: id.context_index,
                    },
                    None => {
                        dropped(id.syntax_index);
                        plain
                    }
                };
                *v = serde_json::to_value(to).expect("an id");
                return;
            }
            for (_, inner) in map.iter_mut() {
                renumber(inner, new_index, plain, dropped);
            }
        }
        Value::Array(items) => {
            for inner in items {
                renumber(inner, new_index, plain, dropped);
            }
        }
        _ => {}
    }
}

/// Compiles each regular expression of `context` with fancy-regex, as the app will: one that
/// does not compile would panic there (syntect compiles them lazily and expects them to).
/// Those that take a match's captures (`\1`, filled in when pushed, escaped) are compiled with
/// a plain letter for each.
fn check_regexes(syntax: &str, context: &Context) {
    for p in &context.patterns {
        if let Pattern::Match(m) = p {
            let re = if m.has_captures {
                with_captures(m.regex.regex_str())
            } else {
                m.regex.regex_str().to_owned()
            };
            if let Some(e) = Regex::try_compile(&re) {
                panic!("{syntax}: {re:?} does not compile: {e}");
            }
        }
    }
}

/// `re` with each reference to a capture (`\1`) filled in with a plain letter.
fn with_captures(re: &str) -> String {
    let mut out = String::new();
    let mut chars = re.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(d) if d.is_ascii_digit() => out.push('x'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Each regular expression in `v` (a context as JSON) with its Unicode classes made ASCII
/// ones: `\p{L}` letters A to Z, `\w` `[0-9A-Za-z_]`, `\d` digits, `\s` ASCII white space, and
/// the marks and letter-numbers that only follow letters dropped from the classes they are in.
/// A Unicode class compiles to a large automaton (a hundred or more states for `\p{L}` alone,
/// in each of thousands of patterns) that the matching engine then keeps, per thread: about
/// 180 MB after one TypeScript file. Code is written in ASCII but for its strings and
/// comments, which their own patterns take whole; an identifier with a letter past ASCII is
/// coloured up to it.
fn ascii_classes(v: &mut Value) {
    match v {
        Value::Object(map) => {
            if let Some(Value::String(re)) = map.get_mut("regex") {
                *re = ascii_pattern(re);
            }
            for (_, inner) in map.iter_mut() {
                ascii_classes(inner);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(ascii_classes),
        _ => {}
    }
}

/// `re` with its Unicode classes made ASCII (see [`ascii_classes`]); what has no ASCII form
/// where it stands is left as it is.
fn ascii_pattern(re: &str) -> String {
    // (escape, inside a class, outside one); `None`: no ASCII form there.
    fn ascii(esc: &str, inside: bool) -> Option<&'static str> {
        Some(match (esc, inside) {
            ("p{L}", true) => "A-Za-z",
            ("p{L}", false) => "[A-Za-z]",
            ("p{Lu}", true) => "A-Z",
            ("p{Lu}", false) => "[A-Z]",
            ("p{Ll}", true) => "a-z",
            ("p{Ll}", false) => "[a-z]",
            ("p{N}" | "p{Nd}", true) => "0-9",
            ("p{N}" | "p{Nd}", false) => "[0-9]",
            ("p{Pc}", true) => "_",
            ("p{Pc}", false) => "_",
            ("p{S}", true) => "$+<=>^`|~",
            ("p{S}", false) => "[$+<=>^`|~]",
            ("p{M}" | "p{Mn}" | "p{Mc}" | "p{Nl}", true) => "",
            ("w", true) => "0-9A-Za-z_",
            ("w", false) => "[0-9A-Za-z_]",
            ("W", false) => "[^0-9A-Za-z_]",
            ("d", true) => "0-9",
            ("d", false) => "[0-9]",
            ("s", true) => "\\t\\n\\x0B\\f\\r ",
            ("s", false) => "[\\t\\n\\x0B\\f\\r ]",
            ("S", false) => "[^\\t\\n\\x0B\\f\\r ]",
            _ => return None,
        })
    }
    let chars: Vec<char> = re.chars().collect();
    let mut out = String::with_capacity(re.len());
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            // The escape: `\p{..}`, or one letter.
            let (esc, len) = if chars[i + 1] == 'p' && chars.get(i + 2) == Some(&'{') {
                let end = chars[i..].iter().position(|&c| c == '}').map(|e| i + e);
                match end {
                    Some(end) => (chars[i + 1..=end].iter().collect::<String>(), end - i + 1),
                    None => (String::new(), 2),
                }
            } else {
                (chars[i + 1].to_string(), 2)
            };
            match ascii(&esc, depth > 0) {
                Some(a) => out.push_str(a),
                None => out.extend(&chars[i..i + len]),
            }
            i += len;
            continue;
        }
        if c == '[' {
            // `[:alpha:]` inside a class is a POSIX class: left as it is.
            if depth > 0 && chars.get(i + 1) == Some(&':') {
                out.push(c);
                i += 1;
                continue;
            }
            depth += 1;
            out.push(c);
            // A `]` (or `^]`) first in a class is the character itself.
            if chars.get(i + 1) == Some(&'^') {
                out.push('^');
                i += 1;
            }
            if chars.get(i + 1) == Some(&']') {
                out.push(']');
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == ']' && depth > 0 {
            depth -= 1;
        }
        out.push(c);
        i += 1;
    }
    out
}
