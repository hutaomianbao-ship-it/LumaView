//! Render Markdown locally. Only our formatting codes are sent to RichEdit.
//! Destinations, HTML elements and embedded resources cannot become RTF fields.
use pulldown_cmark::{Event::*, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::fmt::Write;

fn literal(out: &mut String, text: &str) {
    for u in text.encode_utf16() {
        match u {
            10 => out.push_str("\\line "),
            9 => out.push_str("\\tab "),
            13 => (),
            92 | 123 | 125 => {
                out.push('\\');
                out.push(u as u8 as char)
            }
            32..=126 => out.push(u as u8 as char),
            _ => {
                let _ = write!(out, "\\u{}?", u as i16);
            }
        }
    }
}

pub fn render(text: &str, light: bool) -> String {
    let mut out = String::from(
        r"{\rtf1\ansi\ansicpg1252\deff0\uc1{\fonttbl{\f0\fnil Microsoft YaHei UI;}{\f1\fmodern Consolas;}}{\colortbl;",
    );
    if light {
        out.push_str(r"\red28\green40\blue53;\red0\green109\blue96;\red82\green104\blue121;\red230\green239\blue242;");
    } else {
        out.push_str(r"\red230\green234\blue242;\red105\green228\blue201;\red176\green191\blue206;\red39\green46\blue54;");
    }
    const PAR: &str = r"\pard\sa130\sl340\slmult1\cf1\f0\fs24 ";
    out.push('}');
    out.push_str(PAR);
    let mut list: Vec<Option<u64>> = vec![];
    let mut quote = 0;
    let mut cell = 0;
    let opts = Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_SMART_PUNCTUATION;
    for ev in Parser::new_ext(text, opts) {
        match ev {
            Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    let size = match level {
                        HeadingLevel::H1 => 42,
                        HeadingLevel::H2 => 34,
                        HeadingLevel::H3 => 30,
                        _ => 26,
                    };
                    let _ = write!(out, "{{\\pard\\sb180\\sa160\\b\\fs{size}\\cf1 ");
                }
                Tag::Strong => out.push_str(r"{\b "),
                Tag::Emphasis => out.push_str(r"{\i "),
                Tag::Strikethrough => out.push_str(r"{\strike "),
                Tag::BlockQuote(_) => {
                    quote += 1;
                    out.push_str(r"{\li360\cf3 ");
                    literal(&mut out, "▎  ");
                }
                Tag::Link { .. } => out.push_str(r"{\ul\cf2 "),
                Tag::Image { .. } => {
                    out.push_str(r"{\cf3 ");
                    literal(&mut out, "[图片] ")
                }
                Tag::CodeBlock(_) => {
                    out.push_str(r"{\pard\li300\sa160\sb140\f1\fs23\cf2\highlight4 ")
                }
                Tag::List(n) => list.push(n),
                Tag::Item => {
                    let _ = write!(
                        out,
                        "{{\\li{}\\fi-300\\sa90 ",
                        list.len() * 360 + quote * 360
                    );
                    if let Some(Some(n)) = list.last_mut() {
                        let _ = write!(out, "{n}.  ");
                        *n = n.saturating_add(1)
                    } else {
                        literal(&mut out, "•  ")
                    }
                }
                Tag::TableHead => {
                    cell = 0;
                    out.push_str(r"{\b\cf2 ")
                }
                Tag::TableRow => cell = 0,
                Tag::TableCell => {
                    if cell != 0 {
                        literal(&mut out, "    │    ")
                    }
                    cell += 1;
                }
                _ => (),
            },
            End(tag) => match tag {
                TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Item | TagEnd::TableHead => {
                    out.push_str(r"\par}")
                }
                TagEnd::Strong
                | TagEnd::Emphasis
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image => out.push('}'),
                TagEnd::BlockQuote(_) => {
                    quote -= 1;
                    out.push('}')
                }
                TagEnd::List(_) => {
                    list.pop();
                }
                TagEnd::Paragraph if list.is_empty() => out.push_str(r"\par "),
                TagEnd::TableRow => out.push_str(r"\par "),
                _ => (),
            },
            Text(s) | InlineMath(s) | DisplayMath(s) | Html(s) | InlineHtml(s)
            | FootnoteReference(s) => literal(&mut out, &s),
            Code(s) => {
                out.push_str(r"{\f1\highlight4\cf2 ");
                literal(&mut out, &s);
                out.push('}')
            }
            SoftBreak => out.push(' '),
            HardBreak => out.push_str(r"\line "),
            TaskListMarker(done) => literal(&mut out, if done { "☑  " } else { "☐  " }),
            Rule => {
                out.push_str(r"{\cf3 ");
                literal(&mut out, "────────────────────────");
                out.push_str(r"\par}")
            }
        }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_active_content() {
        let out = render(
            "# 中文 🪐\n\n**加粗**\n\n[link](https://example.invalid)\n\n`{\\object}`",
            false,
        );
        assert!(out.is_ascii());
        assert!(out.contains(r"\u20013?"));
        assert!(out.contains(r"\{\\object\}"));
        assert!(!out.contains("example.invalid"));
        assert!(!out.contains(r"{\object"));
    }
}
