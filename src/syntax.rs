//! Just enough markdown highlighting for the files in content/.
//!
//! Nothing is concealed: every character of a line ends up in exactly one span, so the
//! cursor's column is always an index into the text you see.

use crate::FILES;

#[derive(Clone, PartialEq, Debug)]
pub struct Span {
    pub text: String,
    /// highlight group, a class in styles.css
    pub hl: &'static str,
    pub href: Option<String>,
}

/// Sites that get linked without a scheme. A list rather than a pattern, since `main.rs`
/// is a valid domain name.
const SITES: &[&str] = &[
    "github.com/",
    "x.com/",
    "linkedin.com/",
    "os.phil-opp.com",
    "eprint.iacr.org/",
    "yew.rs",
];

fn link(word: &str) -> Option<String> {
    // a file by its path, or by its name alone
    let file = FILES
        .iter()
        .find(|f| **f == word || f.rsplit('/').next() == Some(word));
    if let Some(file) = file {
        Some(format!("#{file}"))
    } else if word.starts_with("https://") {
        Some(word.to_string())
    } else if SITES.iter().any(|s| word.starts_with(s)) {
        Some(format!("https://{word}"))
    } else {
        let (user, host) = word.split_once('@')?;
        (!user.is_empty() && host.contains('.')).then(|| format!("mailto:{word}"))
    }
}

fn span(text: &str, hl: &'static str) -> Span {
    Span {
        text: text.to_string(),
        hl,
        href: None,
    }
}

/// How far wrapped rows are indented ('breakindent'): past the indent and any list marker.
pub fn indent(line: &str) -> usize {
    let spaces = line.chars().take_while(|c| *c == ' ').count();
    let rest = &line[spaces..];
    let marker = ["- [x] ", "- [ ] ", "- ", "> "]
        .iter()
        .find(|m| rest.starts_with(**m))
        .map_or(0, |m| m.len());
    spaces + marker
}

/// 1 for `# `, 2 for `## `, else 0.
pub fn heading(line: &str) -> usize {
    match line.split_once(' ') {
        Some(("#", _)) => 1,
        Some(("##", _)) => 2,
        _ => 0,
    }
}

pub fn highlight(line: &str) -> Vec<Span> {
    if line.is_empty() {
        return vec![];
    }
    if heading(line) > 0 {
        let (marks, _) = line.split_once(' ').unwrap_or((line, ""));
        return vec![span(marks, "mark"), span(&line[marks.len()..], "title")];
    }
    if line.starts_with("    ") {
        return vec![span(line, "code")];
    }
    if let Some(quote) = line.strip_prefix('>') {
        return vec![span(">", "mark"), span(quote, "quote")];
    }

    let mut out = vec![];
    let mut rest = line;
    for (marker, hl) in [("- [x]", "done"), ("- [ ]", "todo"), ("-", "mark")] {
        if let Some(r) = line.strip_prefix(marker) {
            out.push(span(marker, hl));
            rest = r;
            break;
        }
    }
    // a list item that starts with a file's name, `- rias - ...`, links the name to it
    if out.first().is_some_and(|s| s.hl == "mark")
        && let Some(r) = rest.strip_prefix(' ')
    {
        let word = r.split(' ').next().unwrap_or_default();
        let file = FILES.iter().find(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            name.strip_suffix(".md") == Some(word)
        });
        if let Some(file) = file {
            out.push(span(" ", ""));
            out.push(Span {
                href: Some(format!("#{file}")),
                ..span(word, "link")
            });
            rest = &r[word.len()..];
        }
    }
    inline(rest, &mut out);
    out
}

/// `code` and links; the text between them is merged into plain spans.
fn inline(mut rest: &str, out: &mut Vec<Span>) {
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<Span>| {
        if !plain.is_empty() {
            out.push(span(&std::mem::take(plain), ""));
        }
    };
    while let Some(c) = rest.chars().next() {
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            flush(&mut plain, out);
            let (code, r) = rest.split_at(end + 2);
            out.push(span(code, "code"));
            rest = r;
        } else if c.is_whitespace() || c == '`' {
            plain.push(c);
            rest = &rest[c.len_utf8()..];
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '`')
                .unwrap_or(rest.len());
            let word = rest[..end].trim_end_matches([',', '.', ':', ';', ')']);
            match link(word) {
                Some(href) => {
                    flush(&mut plain, out);
                    out.push(Span {
                        href: Some(href),
                        ..span(word, "link")
                    });
                    rest = &rest[word.len()..];
                }
                None => {
                    plain.push_str(&rest[..end]);
                    rest = &rest[end..];
                }
            }
        }
    }
    flush(&mut plain, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_cover_the_line() {
        for line in [
            "# uttkarsh",
            "#",
            "> quoted",
            "    code `x`",
            "- [x] `riash`, a shell",
            "- see rias.md, or os.phil-opp.com.",
            "- rias - the crimson-kerneled os",
            "- rias",
            "- ",
            "stray ` backtick, señor",
            "  github.com/uttkarzsh",
        ] {
            let text: String = highlight(line).into_iter().map(|s| s.text).collect();
            assert_eq!(text, line);
        }
    }

    #[test]
    fn links() {
        let hrefs =
            |line| -> Vec<String> { highlight(line).into_iter().filter_map(|s| s.href).collect() };
        assert_eq!(hrefs("- rias.md"), ["#projects/rias.md"]);
        assert_eq!(hrefs("- projects/rias.md"), ["#projects/rias.md"]);
        assert_eq!(hrefs("at yew.rs, not main.rs"), ["https://yew.rs"]);
        assert_eq!(hrefs("- a@b.com"), ["mailto:a@b.com"]);
        // a project by its name, only at the start of a list item
        assert_eq!(hrefs("- rias - an os"), ["#projects/rias.md"]);
        assert!(hrefs("- [x] rias works").is_empty());
        assert!(hrefs("like rias, but").is_empty());
    }
}
