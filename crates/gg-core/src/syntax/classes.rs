//! The token classes the diff view colours, and which class a syntax's scopes are: a small
//! fixed set (the UI has one colour for each), never a theme. A scope names what a piece of
//! code is (`comment.line.double-slash.rust`, `entity.name.function.ts`); the innermost scope
//! with a class gives a piece its class, and a piece no scope gives one stays plain.

use std::collections::HashMap;

use syntect::parsing::Scope;

/// A token class. Its number is its letter on the wire (`a` + number) and its colour's name in
/// the UI (`src/lib/diffView.ts`, `--syn-*` in `app.css`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Class {
    /// Text of no class: the line's own colour.
    Plain = 0,
    Comment = 1,
    String = 2,
    Keyword = 3,
    Number = 4,
    Type = 5,
    Function = 6,
    Constant = 7,
    /// Operators and punctuation: quieter than the text.
    Punctuation = 8,
    /// A markup tag's name (`div`).
    Tag = 9,
    /// A markup tag's attribute (`class=`), a decorator or annotation.
    Attribute = 10,
    /// An object's key: JSON, YAML, TOML keys, CSS properties.
    Property = 11,
    /// An escape in a string (`\n`), a placeholder (`%s`, `{}`).
    Escape = 12,
    /// A regular expression literal.
    Regex = 13,
    /// A Markdown heading, a section.
    Heading = 14,
    /// A link, inline code and other marked-up text in Markdown.
    Markup = 15,
}

/// Every class, by number.
pub const CLASSES: [Class; 16] = [
    Class::Plain,
    Class::Comment,
    Class::String,
    Class::Keyword,
    Class::Number,
    Class::Type,
    Class::Function,
    Class::Constant,
    Class::Punctuation,
    Class::Tag,
    Class::Attribute,
    Class::Property,
    Class::Escape,
    Class::Regex,
    Class::Heading,
    Class::Markup,
];

impl Class {
    /// Its letter on the wire.
    pub fn letter(self) -> char {
        char::from(b'a' + self as u8)
    }
}

/// The class of one scope by its name, or `None` when it says nothing to colour (`meta.*`,
/// `source.*`, a plain variable): then the scope around it decides. The first rule whose
/// prefix the name has wins, so the narrower come first.
pub fn class_of_name(name: &str) -> Option<Class> {
    // (prefix, class); `None` stops the search at this scope: it is plain on purpose.
    const RULES: &[(&str, Option<Class>)] = &[
        // Comments, with their markers.
        ("comment", Some(Class::Comment)),
        ("punctuation.definition.comment", Some(Class::Comment)),
        // Strings: their quotes too; escapes and placeholders inside them stand out.
        ("constant.character.escape", Some(Class::Escape)),
        ("constant.other.placeholder", Some(Class::Escape)),
        ("constant.other.format-spec", Some(Class::Escape)),
        ("punctuation.definition.string", Some(Class::String)),
        ("string.regexp", Some(Class::Regex)),
        ("string.unquoted.plain", None),
        ("string", Some(Class::String)),
        ("punctuation.definition.regexp", Some(Class::Regex)),
        // Interpolation inside a string (`${x}`, `{x}`): the code's own colours.
        ("punctuation.section.interpolation", Some(Class::Escape)),
        ("punctuation.definition.interpolation", Some(Class::Escape)),
        (
            "punctuation.definition.template-expression",
            Some(Class::Escape),
        ),
        // Markdown and other markup.
        ("markup.heading", Some(Class::Heading)),
        ("punctuation.definition.heading", Some(Class::Heading)),
        ("entity.name.section", Some(Class::Heading)),
        ("markup.underline.link", Some(Class::Markup)),
        ("markup.raw", Some(Class::Markup)),
        ("markup.bold", Some(Class::Markup)),
        ("markup.italic", Some(Class::Markup)),
        ("markup.quote", Some(Class::Comment)),
        ("punctuation.definition.list_item", Some(Class::Punctuation)),
        ("punctuation.definition.list", Some(Class::Punctuation)),
        ("markup.list.numbered.bullet", Some(Class::Punctuation)),
        ("meta.link.inline.description", Some(Class::Markup)),
        ("meta.image.inline.description", Some(Class::Markup)),
        ("string.other.link", Some(Class::Markup)),
        ("markup.inserted", None),
        ("markup.deleted", None),
        ("markup.changed", None),
        ("invalid", None),
        // Numbers and constants.
        ("constant.numeric", Some(Class::Number)),
        ("constant.language", Some(Class::Constant)),
        ("constant.character", Some(Class::String)),
        ("constant.other", Some(Class::Constant)),
        ("constant", Some(Class::Constant)),
        ("support.constant", Some(Class::Constant)),
        ("variable.other.constant", Some(Class::Constant)),
        ("entity.name.constant", Some(Class::Constant)),
        ("variable.language", Some(Class::Constant)),
        // Tags and attributes (HTML, XML, JSX, Svelte, Vue), decorators and annotations.
        ("entity.name.tag.yaml", Some(Class::Property)),
        ("entity.name.tag.toml", Some(Class::Property)),
        ("meta.tag.key", Some(Class::Property)),
        ("entity.name.table", Some(Class::Heading)),
        ("entity.name.tag", Some(Class::Tag)),
        ("entity.other.attribute-name", Some(Class::Attribute)),
        ("meta.annotation", Some(Class::Attribute)),
        ("punctuation.definition.annotation", Some(Class::Attribute)),
        ("storage.type.annotation", Some(Class::Attribute)),
        ("entity.name.function.decorator", Some(Class::Attribute)),
        ("punctuation.definition.decorator", Some(Class::Attribute)),
        ("meta.decorator", Some(Class::Attribute)),
        ("punctuation.definition.tag", Some(Class::Punctuation)),
        // Keys of objects and properties.
        ("support.type.property-name", Some(Class::Property)),
        ("meta.mapping.key", Some(Class::Property)),
        ("entity.name.key", Some(Class::Property)),
        ("meta.object-literal.key", Some(Class::Property)),
        ("variable.other.key", Some(Class::Property)),
        ("meta.property-name", Some(Class::Property)),
        // Keywords (the operator ones are punctuation).
        ("keyword.operator.word", Some(Class::Keyword)),
        ("keyword.operator.logical.python", Some(Class::Keyword)),
        ("keyword.operator.new", Some(Class::Keyword)),
        ("keyword.operator.expression", Some(Class::Keyword)),
        ("keyword.operator", Some(Class::Punctuation)),
        ("keyword", Some(Class::Keyword)),
        ("storage.type.primitive", Some(Class::Type)),
        // C, C++, C#, Go: a bare `storage.type` is a type's name (`int`, `string`).
        ("storage.type.c", Some(Class::Type)),
        ("storage.type.c++", Some(Class::Type)),
        ("storage.type.cs", Some(Class::Type)),
        ("storage.type.go", Some(Class::Type)),
        ("storage.type.builtin", Some(Class::Type)),
        ("storage.type.numeric", Some(Class::Type)),
        ("storage.type.string", Some(Class::Type)),
        ("storage.type.boolean", Some(Class::Type)),
        ("storage.type.std", Some(Class::Type)),
        ("storage", Some(Class::Keyword)),
        // Types and functions, named where they are made or used.
        ("entity.name.function", Some(Class::Function)),
        ("support.function", Some(Class::Function)),
        ("variable.function", Some(Class::Function)),
        ("meta.function-call.identifier", Some(Class::Function)),
        ("entity.name.type", Some(Class::Type)),
        ("entity.name.class", Some(Class::Type)),
        ("entity.name.struct", Some(Class::Type)),
        ("entity.name.enum", Some(Class::Type)),
        ("entity.name.union", Some(Class::Type)),
        ("entity.name.trait", Some(Class::Type)),
        ("entity.name.interface", Some(Class::Type)),
        ("entity.name.impl", Some(Class::Type)),
        ("entity.name.namespace", Some(Class::Type)),
        ("entity.other.inherited-class", Some(Class::Type)),
        ("support.type", Some(Class::Type)),
        ("support.class", Some(Class::Type)),
        ("entity.name", None),
        ("support", None),
        // Punctuation.
        ("punctuation", Some(Class::Punctuation)),
        ("variable", None),
    ];
    for &(prefix, class) in RULES {
        if name.starts_with(prefix)
            && matches!(name.as_bytes().get(prefix.len()), None | Some(b'.'))
        {
            return Some(class.unwrap_or(Class::Plain));
        }
    }
    None
}

/// Classes of scope stacks, each scope's class worked out once.
#[derive(Default)]
pub struct Classifier {
    by_scope: HashMap<Scope, Option<Class>>,
}

impl Classifier {
    /// The class of text under `stack` (outermost first): its innermost scope that has one
    /// (a rule that says plain counts), else plain. A string's or comment's own scope wins
    /// over what it is inside of, and a key's string is a key.
    pub fn class_of(&mut self, stack: &[Scope]) -> Class {
        let mut found = Class::Plain;
        let mut at = None;
        for (i, scope) in stack.iter().enumerate().rev() {
            let class = *self
                .by_scope
                .entry(*scope)
                .or_insert_with(|| class_of_name(&scope.build_string()));
            if let Some(c) = class {
                found = c;
                at = Some(i);
                break;
            }
        }
        // A string that is a key (JSON's, a YAML key in quotes) reads as a key.
        if found == Class::String
            && let Some(i) = at
            && stack[..i].iter().any(|s| {
                self.by_scope
                    .get(s)
                    .copied()
                    .flatten()
                    .is_some_and(|c| c == Class::Property)
                    || class_of_name(&s.build_string()) == Some(Class::Property)
            })
        {
            return Class::Property;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_map_to_their_classes() {
        for (scope, class) in [
            ("comment.line.double-slash.rust", Some(Class::Comment)),
            ("punctuation.definition.comment.ts", Some(Class::Comment)),
            ("string.quoted.double.json", Some(Class::String)),
            (
                "punctuation.definition.string.begin.ts",
                Some(Class::String),
            ),
            ("constant.character.escape.rust", Some(Class::Escape)),
            ("keyword.control.flow.ts", Some(Class::Keyword)),
            ("keyword.operator.assignment.ts", Some(Class::Punctuation)),
            ("keyword.operator.word.python", Some(Class::Keyword)),
            ("storage.type.function.ts", Some(Class::Keyword)),
            ("storage.type.primitive.ts", Some(Class::Type)),
            ("constant.numeric.integer.decimal.rust", Some(Class::Number)),
            ("constant.language.boolean.true.ts", Some(Class::Constant)),
            ("entity.name.function.rust", Some(Class::Function)),
            ("support.function.builtin.python", Some(Class::Function)),
            ("entity.name.type.class.ts", Some(Class::Type)),
            ("support.type.property-name.css", Some(Class::Property)),
            ("entity.name.tag.html", Some(Class::Tag)),
            ("entity.name.tag.yaml", Some(Class::Property)),
            ("entity.other.attribute-name.html", Some(Class::Attribute)),
            ("markup.heading.1.markdown", Some(Class::Heading)),
            ("markup.raw.inline.markdown", Some(Class::Markup)),
            ("string.regexp.js", Some(Class::Regex)),
            ("punctuation.separator.comma.ts", Some(Class::Punctuation)),
            ("invalid.illegal.ts", Some(Class::Plain)),
            ("markup.inserted.diff", Some(Class::Plain)),
            ("variable.other.readwrite.ts", Some(Class::Plain)),
            ("meta.block.rust", None),
            ("source.rust", None),
            // A prefix matches whole parts only.
            ("stringly.typed", None),
            ("commentary", None),
        ] {
            assert_eq!(class_of_name(scope), class, "{scope}");
        }
    }

    #[test]
    fn the_innermost_scope_with_a_class_decides() {
        let stack = |names: &[&str]| -> Vec<Scope> {
            names.iter().map(|n| Scope::new(n).unwrap()).collect()
        };
        let mut c = Classifier::default();
        assert_eq!(
            c.class_of(&stack(&["source.ts", "meta.block.ts", "string.quoted.ts"])),
            Class::String
        );
        assert_eq!(
            c.class_of(&stack(&[
                "source.ts",
                "string.quoted.ts",
                "constant.character.escape.ts"
            ])),
            Class::Escape
        );
        assert_eq!(
            c.class_of(&stack(&["source.ts", "meta.block.ts"])),
            Class::Plain
        );
        // A key's string is a key.
        assert_eq!(
            c.class_of(&stack(&[
                "source.json",
                "meta.mapping.json",
                "meta.mapping.key.json",
                "string.quoted.double.json"
            ])),
            Class::Property
        );
        assert_eq!(
            c.class_of(&stack(&[
                "source.json",
                "meta.mapping.value.json",
                "string.quoted.double.json"
            ])),
            Class::String
        );
        assert_eq!(c.class_of(&[]), Class::Plain);
        assert_eq!(Class::Plain.letter(), 'a');
        assert_eq!(Class::Markup.letter(), 'p');
        for (i, c) in CLASSES.iter().enumerate() {
            assert_eq!(*c as usize, i);
        }
    }
}
