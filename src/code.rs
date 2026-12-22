//! Small, display-only lexer. No grammar loading, code execution or HTML rendering.
use crate::model::{extension, CODE};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Language {
    Source,
    Hash,
    Json,
    Markup,
    Style,
    Sql,
    Lua,
}
pub fn language(path: &Path) -> Option<Language> {
    let ext = extension(path);
    if !CODE.split_ascii_whitespace().any(|e| e == ext) {
        return None;
    }
    Some(match ext.as_str() {
        "html" | "htm" | "xhtml" | "xml" | "xaml" | "vue" | "svelte" => Language::Markup,
        "css" | "scss" | "less" | "sass" => Language::Style,
        "json" | "jsonc" | "jsonl" | "json5" => Language::Json,
        "py" | "pyw" | "pyi" | "sh" | "bash" | "zsh" | "ps1" | "r" | "rb" | "toml" | "yaml"
        | "yml" | "cmake" => Language::Hash,
        "sql" => Language::Sql,
        "lua" => Language::Lua,
        _ => Language::Source,
    })
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Tone {
    Keyword,
    String,
    Number,
    Comment,
    Name,
}
impl Tone {
    pub fn rgb(self, light: bool) -> u32 {
        use Tone::*;
        let (day, night) = match self {
            Keyword => (0x803baa, 0xc8a5ff),
            String => (0x087450, 0x92dbaa),
            Number => (0xad5203, 0xffbe80),
            Comment => (0x62717e, 0x8e9eac),
            Name => (0x006b9e, 0x7acdf4),
        };
        if light {
            day
        } else {
            night
        }
    }
}
fn keyword(word: &str) -> bool {
    matches!(
        word,
        "abstract"
            | "as"
            | "async"
            | "await"
            | "auto"
            | "base"
            | "bool"
            | "boolean"
            | "break"
            | "byte"
            | "case"
            | "catch"
            | "char"
            | "class"
            | "const"
            | "constexpr"
            | "continue"
            | "default"
            | "def"
            | "delegate"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "event"
            | "export"
            | "extends"
            | "false"
            | "False"
            | "final"
            | "finally"
            | "float"
            | "fn"
            | "for"
            | "foreach"
            | "from"
            | "func"
            | "function"
            | "if"
            | "impl"
            | "implements"
            | "import"
            | "in"
            | "inline"
            | "int"
            | "interface"
            | "internal"
            | "is"
            | "let"
            | "long"
            | "match"
            | "mod"
            | "mut"
            | "namespace"
            | "new"
            | "None"
            | "null"
            | "nullptr"
            | "object"
            | "out"
            | "override"
            | "package"
            | "private"
            | "protected"
            | "pub"
            | "public"
            | "readonly"
            | "return"
            | "self"
            | "short"
            | "signed"
            | "static"
            | "string"
            | "String"
            | "struct"
            | "switch"
            | "template"
            | "this"
            | "throw"
            | "trait"
            | "true"
            | "True"
            | "try"
            | "type"
            | "typedef"
            | "typename"
            | "uint"
            | "undefined"
            | "union"
            | "unsigned"
            | "use"
            | "using"
            | "val"
            | "var"
            | "virtual"
            | "void"
            | "while"
            | "with"
            | "yield"
    )
}

pub const LIMIT: usize = 512 * 1024;
// TOM offsets are UTF-16 code units, with a single unit per normalized newline.
pub fn spans(text: &str, lang: Language) -> Vec<(i32, i32, Tone)> {
    use Language::*;
    let mut result = Vec::new();
    let mut rest = text;
    let mut offset = 0;
    let mut tag = false;
    while !rest.is_empty() {
        let b = rest.as_bytes()[0];
        let line = || rest.find('\n').unwrap_or(rest.len());
        let until = |prefix: usize, end: &str| {
            rest[prefix..]
                .find(end)
                .map_or(rest.len(), |n| prefix + n + end.len())
        };
        let word = |s: &str| {
            s.bytes()
                .take_while(|c| {
                    c.is_ascii_alphanumeric()
                        || *c == b'_'
                        || (*c == b'-' && matches!(lang, Markup | Style))
                })
                .count()
        };
        let (len, tone) = if lang == Markup && rest.starts_with("<!--") {
            (until(4, "-->"), Some(Tone::Comment))
        } else if lang == Markup && b == b'<' {
            tag = true;
            let n = if rest.starts_with("</") || rest.starts_with("<!") || rest.starts_with("<?") {
                2
            } else {
                1
            };
            (n + word(&rest[n..]), Some(Tone::Keyword))
        } else if lang == Markup && b == b'>' {
            tag = false;
            (1, Some(Tone::Keyword))
        } else if lang == Markup && !tag {
            (rest.find('<').unwrap_or(rest.len()), None)
        } else if lang != Markup && rest.starts_with("/*") {
            (until(2, "*/"), Some(Tone::Comment))
        } else if (matches!(lang, Source | Json | Style) && rest.starts_with("//"))
            || (matches!(lang, Lua | Sql) && rest.starts_with("--"))
            || (lang == Hash && b == b'#')
        {
            (line(), Some(Tone::Comment))
        } else if b == b'#' && lang == Source {
            (1 + word(&rest[1..]), Some(Tone::Keyword))
        } else if matches!(b, b'\'' | b'"' | b'\x60') {
            let mut escaped = false;
            let mut n = rest.len();
            for (i, c) in rest.bytes().enumerate().skip(1) {
                if c == b'\n' && b != b'\x60' {
                    n = i;
                    break;
                }
                if escaped {
                    escaped = false;
                } else if c == b'\\' {
                    escaped = true;
                } else if c == b {
                    n = i + 1;
                    break;
                }
            }
            let key = rest[n..].trim_start().starts_with(':');
            (n, Some(if key { Tone::Name } else { Tone::String }))
        } else if b.is_ascii_digit() || (lang == Style && b == b'#') {
            let n = rest
                .bytes()
                .skip(1)
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'%'))
                .count();
            (1 + n, Some(Tone::Number))
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let n = word(rest);
            let s = &rest[..n];
            let next = rest[n..].trim_start().as_bytes().first().copied();
            let tone = if lang == Markup {
                Some(Tone::Name)
            } else if lang == Style {
                Some(if next == Some(b':') {
                    Tone::Name
                } else {
                    Tone::Keyword
                })
            } else if keyword(s)
                || (lang == Sql
                    && matches!(
                        s.to_ascii_lowercase().as_str(),
                        "select"
                            | "from"
                            | "where"
                            | "insert"
                            | "delete"
                            | "update"
                            | "join"
                            | "and"
                            | "or"
                            | "order"
                            | "by"
                            | "into"
                            | "values"
                            | "create"
                            | "table"
                            | "group"
                            | "limit"
                            | "set"
                            | "on"
                            | "as"
                            | "null"
                    ))
            {
                Some(Tone::Keyword)
            } else if matches!(next, Some(b'(' | b':' | b'=')) || b.is_ascii_uppercase() {
                Some(Tone::Name)
            } else {
                None
            };
            (n, tone)
        } else {
            (rest.chars().next().unwrap().len_utf8(), None)
        };
        let (part, tail) = rest.split_at(len);
        let end = offset + part.encode_utf16().count() as i32;
        if let Some(tone) = tone {
            // Avoid an expensive sequence of COM calls for generated/minified files.
            if result.len() == 6000 {
                return vec![];
            }
            result.push((offset, end, tone));
        }
        offset = end;
        rest = tail;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tone::*;
    fn tokens(text: &str, lang: Language) -> Vec<(std::string::String, Tone)> {
        let utf: Vec<_> = text.encode_utf16().collect();
        spans(text, lang)
            .into_iter()
            .map(|(a, b, t)| {
                (
                    std::string::String::from_utf16(&utf[a as usize..b as usize]).unwrap(),
                    t,
                )
            })
            .collect()
    }
    #[test]
    fn source_and_utf16() {
        let t = tokens("// 测试😀\nint main() {return 42;}", Language::Source);
        assert_eq!(
            t.iter().map(|(s, t)| (s.as_str(), *t)).collect::<Vec<_>>(),
            [
                ("// 测试😀", Comment),
                ("int", Keyword),
                ("main", Name),
                ("return", Keyword),
                ("42", Number)
            ]
        );
        assert_eq!(
            tokens("public class Test { string x = \"//\"; }", Language::Source)
                .last()
                .unwrap()
                .1,
            String
        );
    }
    #[test]
    fn web() {
        assert_eq!(
            tokens(r#"{"key":"value","ok":true}"#, Language::Json)
                .into_iter()
                .map(|x| x.1)
                .collect::<Vec<_>>(),
            [Name, String, Name, Keyword]
        );
        assert_eq!(
            tokens("<!-- hello --><p id='a'>中文</p>", Language::Markup)[2].0,
            "id"
        );
        assert_eq!(tokens(".main {color: #abc;}", Language::Style)[2].0, "#abc");
    }
}
