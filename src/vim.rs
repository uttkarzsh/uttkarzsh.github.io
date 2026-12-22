//! The editor: buffers, a cursor, and the normal-mode keys. No DOM in here.

use crate::{picker, syntax};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Normal,
    Insert,
    /// `v`, characters from the anchor to the cursor
    Visual,
    /// `V`, whole lines
    VisualLine,
}

/// What a key asks of the page, beyond moving or editing.
#[derive(PartialEq, Debug)]
pub enum Action {
    /// follow a link: `#file`, `https:` or `mailto:`
    Follow(String),
    /// next (or previous) theme
    Theme(isize),
    Cmdline,
    /// open the search box, forward (`/`) or back (`?`)
    Search(bool),
    /// flash's jump (`s`)
    Flash,
    /// put the cursor's line in the middle, at the top or at the bottom (zz, zt, zb)
    Scroll(&'static str),
    /// text was yanked, for the clipboard
    Yank(String),
    /// a message, as vim prints under the statusline
    Note(String),
}

/// (line, column), the column in characters.
pub type Pos = (usize, usize);

/// How an operator treats the text a motion crosses, as vim has it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// up to the motion's end, not including it
    Exclusive,
    /// including the character the motion ends on
    Inclusive,
    /// whole lines
    Linewise,
}

/// Where the keys typed so far lead.
enum Step {
    /// a motion that isn't finished: `g`, `f`, `i` after an operator...
    More,
    /// not a motion
    No,
    To(Pos, Kind),
    /// a text object, which an operator takes from its start to its end
    Span(Pos, Pos, Kind),
}

struct Snapshot {
    lines: Vec<String>,
    line: usize,
    col: usize,
}

pub struct Buffer {
    pub name: &'static str,
    pub lines: Vec<String>,
    /// the text as last written, which `modified` compares against
    published: String,
    pub line: usize,
    /// in characters
    pub col: usize,
    /// the column j and k try to keep
    want: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Buffer {
    fn new(name: &'static str, text: &str) -> Self {
        Buffer {
            name,
            lines: text.lines().map(str::to_string).collect(),
            published: text.to_string(),
            line: 0,
            col: 0,
            want: 0,
            undo: vec![],
            redo: vec![],
        }
    }

    pub fn modified(&self) -> bool {
        !self.published.lines().eq(self.lines.iter())
    }

    pub fn text(&self) -> &str {
        &self.lines[self.line]
    }

    pub fn len(&self) -> usize {
        self.text().chars().count()
    }

    fn chars(&self, line: usize) -> usize {
        self.lines[line].chars().count()
    }

    fn first_char(&self, line: usize) -> usize {
        let text = &self.lines[line];
        text.chars().position(|c| !c.is_whitespace()).unwrap_or(0)
    }

    /// The link under or after the cursor, else the first one on the line.
    fn link(&self) -> Option<String> {
        let mut first = None;
        let mut end = 0;
        for span in syntax::highlight(self.text()) {
            end += span.text.chars().count();
            if span.href.is_some() {
                if self.col < end {
                    return span.href;
                }
                first = first.or(span.href);
            }
        }
        first
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            lines: self.lines.clone(),
            line: self.line,
            col: self.col,
        }
    }

    /// Before a change: remember the text for `u`, and forget what `C-r` could redo.
    fn save(&mut self) {
        self.undo.push(self.snapshot());
        self.redo.clear();
    }

    fn byte_at(&self, line: usize, col: usize) -> usize {
        let text = &self.lines[line];
        text.char_indices().nth(col).map_or(text.len(), |(i, _)| i)
    }

    /// Byte offset of the cursor in its line.
    fn byte(&self) -> usize {
        self.byte_at(self.line, self.col)
    }

    /// The text from `a` up to `b`, across lines.
    fn slice(&self, a: Pos, b: Pos) -> String {
        let (ba, bb) = (self.byte_at(a.0, a.1), self.byte_at(b.0, b.1));
        if a.0 == b.0 {
            return self.lines[a.0][ba..bb.max(ba)].to_string();
        }
        let mut out = self.lines[a.0][ba..].to_string();
        for line in &self.lines[a.0 + 1..b.0] {
            out.push('\n');
            out.push_str(line);
        }
        out.push('\n');
        out.push_str(&self.lines[b.0][..bb]);
        out
    }

    /// Cut the text from `a` up to `b`, joining what's either side.
    fn remove(&mut self, a: Pos, b: Pos) -> String {
        let text = self.slice(a, b);
        let (ba, bb) = (self.byte_at(a.0, a.1), self.byte_at(b.0, b.1));
        let joined = format!("{}{}", &self.lines[a.0][..ba], &self.lines[b.0][bb..]);
        self.lines.splice(a.0..=b.0, [joined]);
        text
    }

    fn blank(&self, line: usize) -> bool {
        self.lines[line].trim().is_empty()
    }

    /// 0 past the end of the line or on a space, 1 in a word, 2 on punctuation. For a
    /// WORD (`big`), anything but a space is 1.
    fn class(&self, line: usize, col: usize, big: bool) -> u8 {
        match self.lines[line].chars().nth(col) {
            None => 0,
            Some(c) if c.is_whitespace() => 0,
            Some(_) if big => 1,
            Some(c) if c.is_alphanumeric() || c == '_' => 1,
            Some(_) => 2,
        }
    }

    /// Is (line, col) where `w` / `b` (or `e`, with `end`) stops?
    fn stop(&self, line: usize, col: usize, end: bool, big: bool) -> bool {
        let here = self.class(line, col, big);
        if here == 0 {
            // an empty line counts as a word for w and b
            return !end && col == 0 && self.lines[line].is_empty();
        }
        if end {
            self.class(line, col + 1, big) != here
        } else {
            col == 0 || self.class(line, col - 1, big) != here
        }
    }

    /// Where one `w`, `b` or `e` (or `W`, `B`, `E`) from `from` lands.
    fn word(&self, from: Pos, forward: bool, end: bool, big: bool) -> Pos {
        let (mut line, mut col) = from;
        loop {
            if forward {
                if col + 1 < self.chars(line) {
                    col += 1;
                } else if line + 1 < self.lines.len() {
                    (line, col) = (line + 1, 0);
                } else {
                    break;
                }
            } else if col > 0 {
                col -= 1;
            } else if line > 0 {
                line -= 1;
                col = self.chars(line).saturating_sub(1);
            } else {
                break;
            }
            if self.stop(line, col, end, big) {
                break;
            }
        }
        (line, col)
    }

    /// Every character with where it is, a newline at the end of each line.
    fn flat(&self) -> Vec<(Pos, char)> {
        let mut out = vec![];
        for (l, text) in self.lines.iter().enumerate() {
            out.extend(text.chars().enumerate().map(|(c, ch)| ((l, c), ch)));
            out.push(((l, text.chars().count()), '\n'));
        }
        out
    }

    /// `%`: the bracket matching the first one at or after the cursor on its line.
    fn matching(&self) -> Option<Pos> {
        let flat = self.flat();
        let here = flat.iter().position(|(p, _)| *p == (self.line, self.col))?;
        let (i, ch) = flat[here..]
            .iter()
            .enumerate()
            .take_while(|(_, (p, _))| p.0 == self.line)
            .find(|(_, (_, c))| "()[]{}".contains(*c))
            .map(|(k, (_, c))| (here + k, *c))?;
        let (open, close) = match ch {
            '(' | ')' => ('(', ')'),
            '[' | ']' => ('[', ']'),
            _ => ('{', '}'),
        };
        let mut depth = 0;
        let order: Box<dyn Iterator<Item = usize>> = if ch == open {
            Box::new(i + 1..flat.len())
        } else {
            Box::new((0..i).rev())
        };
        let (same, other) = if ch == open {
            (open, close)
        } else {
            (close, open)
        };
        for j in order {
            if flat[j].1 == same {
                depth += 1;
            } else if flat[j].1 == other {
                if depth == 0 {
                    return Some(flat[j].0);
                }
                depth -= 1;
            }
        }
        None
    }

    /// `iw` / `aw` (and `iW` / `aW`).
    fn word_object(&self, around: bool, big: bool) -> Option<(Pos, Pos)> {
        let (line, col, len) = (self.line, self.col, self.len());
        if len == 0 {
            return None;
        }
        let class = |c| self.class(line, c, big);
        let here = class(col);
        let (mut a, mut b) = (col, col + 1);
        while a > 0 && class(a - 1) == here {
            a -= 1;
        }
        while b < len && class(b) == here {
            b += 1;
        }
        if around && here != 0 {
            // the space after it, or else the space before it
            let mut e = b;
            while e < len && class(e) == 0 {
                e += 1;
            }
            if e > b {
                b = e;
            } else {
                while a > 0 && class(a - 1) == 0 {
                    a -= 1;
                }
            }
        } else if around {
            let next = class(b);
            while b < len && next != 0 && class(b) == next {
                b += 1;
            }
        }
        Some(((line, a), (line, b)))
    }

    /// `i"` / `a"`: between the pair of quotes around the cursor, or the next pair.
    fn quote_object(&self, q: char, around: bool) -> Option<(Pos, Pos)> {
        let quotes: Vec<usize> = self
            .text()
            .chars()
            .enumerate()
            .filter(|(_, c)| *c == q)
            .map(|(i, _)| i)
            .collect();
        let pair = quotes.chunks_exact(2).find(|p| self.col <= p[1])?;
        let l = self.line;
        Some(if around {
            ((l, pair[0]), (l, pair[1] + 1))
        } else {
            ((l, pair[0] + 1), (l, pair[1]))
        })
    }

    /// `i(` / `a(` and the like: inside the brackets around the cursor.
    fn pair_object(&self, open: char, close: char, around: bool) -> Option<(Pos, Pos)> {
        let flat = self.flat();
        let here = flat.iter().position(|(p, _)| *p == (self.line, self.col))?;
        let mut depth = 0;
        let mut start = None;
        for i in (0..=here).rev() {
            if flat[i].1 == close && i != here {
                depth += 1;
            } else if flat[i].1 == open {
                if depth == 0 {
                    start = Some(i);
                    break;
                }
                depth -= 1;
            }
        }
        let start = start?;
        depth = 0;
        let mut end = None;
        for (i, (_, ch)) in flat.iter().enumerate().skip(start + 1) {
            if *ch == open {
                depth += 1;
            } else if *ch == close {
                if depth == 0 {
                    end = Some(i);
                    break;
                }
                depth -= 1;
            }
        }
        let end = flat[end?].0;
        Some(if around {
            (flat[start].0, (end.0, end.1 + 1))
        } else {
            (flat[start + 1].0, end)
        })
    }
}

pub struct Vim {
    pub bufs: Vec<Buffer>,
    pub cur: usize,
    /// the buffers open as tabs, in order
    pub tabs: Vec<usize>,
    pub mode: Mode,
    count: usize,
    /// the count typed before an operator, which multiplies the motion's
    op_count: usize,
    /// the keys so far of a longer command: `g`, `z`, `[`, `r`, `f`, an operator...
    pending: String,
    /// the last delete or yank, and whether it was whole lines
    register: Option<(String, bool)>,
    /// the last search, and whether it went forward
    pub search: Option<(String, bool)>,
    /// show the last search's matches, until Escape
    pub hlsearch: bool,
    /// the last f, F, t or T, for ; and ,
    last_find: Option<(char, char)>,
    /// lines on screen, for C-d and C-f
    pub page: usize,
    /// where visual mode started
    anchor: Pos,
    message: Option<String>,
}

/// Keys normal mode answers to. Anything else is left to the browser.
pub fn handles(key: &str) -> bool {
    matches!(
        key,
        "ArrowLeft"
            | "ArrowRight"
            | "ArrowUp"
            | "ArrowDown"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "Enter"
            | "Escape"
            | "Backspace"
            | "C-d"
            | "C-u"
            | "C-f"
            | "C-b"
            | "C-r"
    ) || key.chars().count() == 1
}

impl Vim {
    pub fn new(files: impl Iterator<Item = (&'static str, &'static str)>) -> Self {
        Vim {
            bufs: files.map(|(name, text)| Buffer::new(name, text)).collect(),
            cur: 0,
            tabs: vec![0],
            mode: Mode::Normal,
            count: 0,
            op_count: 0,
            pending: String::new(),
            register: None,
            search: None,
            hlsearch: false,
            last_find: None,
            page: 30,
            anchor: (0, 0),
            message: None,
        }
    }

    pub fn buf(&self) -> &Buffer {
        &self.bufs[self.cur]
    }

    fn buf_mut(&mut self) -> &mut Buffer {
        &mut self.bufs[self.cur]
    }

    /// Nothing half-typed: no count, no pending keys.
    pub fn idle(&self) -> bool {
        self.pending.is_empty() && self.count == 0
    }

    /// Show buffer `i`, opening a tab for it if it has none.
    pub fn open(&mut self, i: usize) {
        self.normal();
        if !self.tabs.contains(&i) {
            self.tabs.push(i);
        }
        self.cur = i;
    }

    /// Close buffer `i`'s tab and throw away its changes, as `:bd!` does. If it was the one
    /// showing, the tab to its left takes over; with no tabs left, the README opens.
    /// Returns the buffer now showing.
    pub fn close(&mut self, i: usize) -> usize {
        self.normal();
        if let Some(pos) = self.tabs.iter().position(|&t| t == i) {
            self.tabs.remove(pos);
            let buf = &mut self.bufs[i];
            *buf = Buffer::new(buf.name, &buf.published.clone());
            if self.tabs.is_empty() {
                self.tabs.push(0);
            }
            if i == self.cur {
                self.cur = self.tabs[pos.saturating_sub(1).min(self.tabs.len() - 1)];
            }
        }
        self.cur
    }

    /// `:w`: what's in buffer `i` becomes its text. Returns it.
    pub fn write(&mut self, i: usize) -> String {
        let buf = &mut self.bufs[i];
        buf.published = buf.lines.join("\n");
        buf.published.clone()
    }

    /// Load buffer `i` as written before, on another visit.
    pub fn restore(&mut self, i: usize, text: &str) {
        let name = self.bufs[i].name;
        self.bufs[i] = Buffer::new(name, text);
    }

    /// Throw away the buffer's changes (`:e!`).
    pub fn revert(&mut self) {
        let buf = self.buf_mut();
        buf.save();
        buf.lines = buf.published.lines().map(str::to_string).collect();
        self.go(self.buf().line, self.buf().col);
    }

    /// Put the cursor somewhere, or as near to it as the text allows.
    pub fn go(&mut self, line: usize, col: usize) {
        let past_end = self.mode == Mode::Insert;
        let buf = self.buf_mut();
        buf.line = line.min(buf.lines.len() - 1);
        let len = buf.len();
        buf.col = col.min(if past_end { len } else { len.saturating_sub(1) });
        buf.want = col;
    }

    /// What visual mode has selected, first to last character, and whether it's whole
    /// lines.
    pub fn selection(&self) -> Option<(Pos, Pos, bool)> {
        let cur = (self.buf().line, self.buf().col);
        let (a, b) = if self.anchor <= cur {
            (self.anchor, cur)
        } else {
            (cur, self.anchor)
        };
        match self.mode {
            Mode::Visual => Some((a, b, false)),
            Mode::VisualLine => Some((a, b, true)),
            _ => None,
        }
    }

    pub fn normal(&mut self) {
        if self.mode == Mode::Normal {
            return;
        }
        if self.mode != Mode::Insert {
            self.mode = Mode::Normal;
            return;
        }
        self.mode = Mode::Normal;
        let buf = self.buf_mut();
        if buf.undo.last().is_some_and(|s| s.lines == buf.lines) {
            buf.undo.pop();
        }
        let (line, col) = (buf.line, buf.col.saturating_sub(1));
        self.go(line, col);
    }

    pub fn insert(&mut self) {
        if self.mode == Mode::Normal {
            self.buf_mut().save();
            self.mode = Mode::Insert;
        }
    }

    pub fn type_text(&mut self, text: &str) {
        let buf = self.buf_mut();
        for c in text.chars() {
            let at = buf.byte();
            if c == '\n' {
                let rest = buf.lines[buf.line].split_off(at);
                buf.line += 1;
                buf.lines.insert(buf.line, rest);
                buf.col = 0;
            } else {
                buf.lines[buf.line].insert(at, c);
                buf.col += 1;
            }
        }
        buf.want = buf.col;
    }

    pub fn backspace(&mut self) {
        let buf = self.buf_mut();
        if buf.col > 0 {
            buf.col -= 1;
            let at = buf.byte();
            buf.lines[buf.line].remove(at);
        } else if buf.line > 0 {
            let text = buf.lines.remove(buf.line);
            buf.line -= 1;
            buf.col = buf.len();
            buf.lines[buf.line].push_str(&text);
        }
        buf.want = buf.col;
    }

    /// Arrow keys in insert mode.
    pub fn arrow(&mut self, key: &str, n: usize) {
        if let Step::To((line, col), _) = self.target(key, n, 0, false) {
            self.go(line, col);
            if matches!(key, "ArrowUp" | "ArrowDown") {
                self.buf_mut().want = col;
            }
        }
    }

    /// Search for `pattern`, or the last one if it's empty, and jump to the next match.
    pub fn search(&mut self, pattern: &str, forward: bool) -> Option<Action> {
        if !pattern.is_empty() {
            self.search = Some((pattern.to_string(), forward));
        } else if let Some((_, dir)) = &mut self.search {
            *dir = forward;
        }
        if let Some((line, col)) = self.next_match(true) {
            self.go(line, col);
        }
        self.message.take().map(Action::Note)
    }

    /// The next match of the last search: the same way it went, or the other way for N.
    fn next_match(&mut self, same_way: bool) -> Option<Pos> {
        let Some((pattern, dir)) = self.search.clone() else {
            self.message = Some("E35: No previous regular expression".into());
            return None;
        };
        self.hlsearch = true;
        let forward = same_way == dir;
        let buf = self.buf();
        let all: Vec<Pos> = buf
            .lines
            .iter()
            .enumerate()
            .flat_map(|(l, text)| {
                picker::matches(&pattern, text)
                    .into_iter()
                    .map(move |c| (l, c))
            })
            .collect();
        let (Some(&first), Some(&last)) = (all.first(), all.last()) else {
            self.message = Some(format!("E486: Pattern not found: {pattern}"));
            return None;
        };
        let here = (buf.line, buf.col);
        let next = if forward {
            all.iter().find(|p| **p > here)
        } else {
            all.iter().rev().find(|p| **p < here)
        };
        let to = next.copied().unwrap_or(if forward { first } else { last });
        let i = all.iter().position(|p| *p == to).unwrap_or(0) + 1;
        let slash = if dir { '/' } else { '?' };
        self.message = Some(match next {
            None if forward => "search hit BOTTOM, continuing at TOP".to_string(),
            None => "search hit TOP, continuing at BOTTOM".to_string(),
            Some(_) => format!("{slash}{pattern} [{i}/{}]", all.len()),
        });
        Some(to)
    }

    /// `f`, `t`, `F` or `T` for `c`, `n` times, on the cursor's line. `again` is for ; and
    /// , which mustn't get stuck on the character a `t` stopped before.
    fn find_char(&self, kind: char, c: char, n: usize, again: bool) -> Option<usize> {
        let chars: Vec<char> = self.buf().text().chars().collect();
        let col = self.buf().col;
        let skip = (again && matches!(kind, 't' | 'T')) as usize;
        match kind {
            'f' | 't' => {
                let from = col + 1 + skip;
                let at = (from..chars.len()).filter(|&i| chars[i] == c).nth(n - 1)?;
                Some(if kind == 't' { at - 1 } else { at })
            }
            _ => {
                let at = (0..col.saturating_sub(skip))
                    .rev()
                    .filter(|&i| chars[i] == c)
                    .nth(n - 1)?;
                Some(if kind == 'T' { at + 1 } else { at })
            }
        }
    }

    /// Where a motion goes: `keys` without any operator. With `op`, text objects work and
    /// `w` stops at the end of its line, as it does after d, c and y.
    fn target(&mut self, keys: &str, n: usize, count: usize, op: bool) -> Step {
        use Kind::*;
        let buf = self.buf();
        let (line, col, want) = (buf.line, buf.col, buf.want);
        let last = buf.lines.len() - 1;
        let len = buf.len();
        let half = (self.page / 2).max(1);
        let to = |l: usize, c: usize, k: Kind| Step::To((l, c), k);
        let first = |l: usize| buf.first_char(l);
        match keys {
            "h" | "ArrowLeft" | "Backspace" => to(line, col.saturating_sub(n), Exclusive),
            "l" | "ArrowRight" => to(line, (col + n).min(len), Exclusive),
            "j" | "ArrowDown" => to((line + n).min(last), want, Linewise),
            "k" | "ArrowUp" => to(line.saturating_sub(n), want, Linewise),
            "C-d" => to((line + half * n).min(last), want, Linewise),
            "C-u" => to(line.saturating_sub(half * n), want, Linewise),
            "C-f" | "PageDown" => to((line + self.page * n).min(last), 0, Linewise),
            "C-b" | "PageUp" => to(line.saturating_sub(self.page * n), 0, Linewise),
            "0" | "Home" => to(line, 0, Exclusive),
            "^" | "_" => to(line, first(line), Exclusive),
            "$" | "End" => to((line + n - 1).min(last), usize::MAX, Inclusive),
            "gg" => to((n - 1).min(last), first((n - 1).min(last)), Linewise),
            "G" => {
                let l = if count > 0 {
                    (count - 1).min(last)
                } else {
                    last
                };
                to(l, first(l), Linewise)
            }
            "w" | "W" | "b" | "B" | "e" | "E" => {
                let big = keys.chars().all(char::is_uppercase);
                let (forward, end) = (!matches!(keys, "b" | "B"), matches!(keys, "e" | "E"));
                let mut p = (line, col);
                for _ in 0..n {
                    p = buf.word(p, forward, end, big);
                }
                if op && forward && !end && p.0 > line {
                    p = (line, len);
                }
                to(p.0, p.1, if end { Inclusive } else { Exclusive })
            }
            "}" => {
                let mut l = line;
                for _ in 0..n {
                    l = (l + 1..last)
                        .find(|&i| buf.blank(i) && !buf.blank(i - 1))
                        .unwrap_or(last);
                }
                to(l, 0, Exclusive)
            }
            "{" => {
                let mut l = line;
                for _ in 0..n {
                    l = (0..l)
                        .rev()
                        .find(|&i| buf.blank(i) && !buf.blank(i + 1))
                        .unwrap_or(0);
                }
                to(l, 0, Exclusive)
            }
            "%" => match buf.matching() {
                Some((l, c)) => to(l, c, Inclusive),
                None => Step::No,
            },
            "n" | "N" => {
                let mut p = None;
                for _ in 0..n {
                    p = self.next_match(keys == "n");
                    if let Some((l, c)) = p {
                        let buf = self.buf_mut();
                        (buf.line, buf.col) = (l, c);
                    }
                }
                let buf = self.buf_mut();
                (buf.line, buf.col) = (line, col);
                p.map_or(Step::No, |(l, c)| to(l, c, Exclusive))
            }
            "*" | "#" => {
                let Some((a, b)) = buf
                    .word_object(false, false)
                    .filter(|_| buf.class(line, col, false) == 1)
                else {
                    self.message = Some("E348: No string under cursor".into());
                    return Step::No;
                };
                let word = buf.slice(a, b);
                self.search = Some((word, keys == "*"));
                self.target("n", n, count, op)
            }
            ";" | "," => match self.last_find {
                Some((kind, c)) => {
                    let kind = if keys == "," { flip(kind) } else { kind };
                    self.find_to(kind, c, n, true)
                }
                None => Step::No,
            },
            "g" | "f" | "F" | "t" | "T" => Step::More,
            "i" | "a" if op => Step::More,
            _ => {
                let mut chars = keys.chars();
                match (chars.next(), chars.next(), chars.next()) {
                    (Some(kind @ ('f' | 'F' | 't' | 'T')), Some(c), None) => {
                        self.last_find = Some((kind, c));
                        self.find_to(kind, c, n, false)
                    }
                    (Some(io @ ('i' | 'a')), Some(obj), None) if op => {
                        let around = io == 'a';
                        let span = match obj {
                            'w' | 'W' => buf.word_object(around, obj == 'W'),
                            '"' | '\'' | '`' => buf.quote_object(obj, around),
                            '(' | ')' | 'b' => buf.pair_object('(', ')', around),
                            '[' | ']' => buf.pair_object('[', ']', around),
                            '{' | '}' | 'B' => buf.pair_object('{', '}', around),
                            '<' | '>' => buf.pair_object('<', '>', around),
                            'p' => {
                                let para = |i: usize| buf.blank(i) == buf.blank(line);
                                let a = (0..line).rev().find(|&i| !para(i)).map_or(0, |i| i + 1);
                                let b = (line + 1..=last)
                                    .find(|&i| !para(i))
                                    .map_or(last, |i| i - 1);
                                return Step::Span((a, 0), (b, 0), Linewise);
                            }
                            _ => None,
                        };
                        span.map_or(Step::No, |(a, b)| Step::Span(a, b, Exclusive))
                    }
                    _ => Step::No,
                }
            }
        }
    }

    fn find_to(&self, kind: char, c: char, n: usize, again: bool) -> Step {
        let kind_of = if matches!(kind, 'f' | 't') {
            Kind::Inclusive
        } else {
            Kind::Exclusive
        };
        match self.find_char(kind, c, n, again) {
            Some(col) => Step::To((self.buf().line, col), kind_of),
            None => Step::No,
        }
    }

    /// d, c or y over `a` to `b`.
    fn operate(&mut self, op: char, a: Pos, b: Pos, kind: Kind) -> Option<Action> {
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let last = self.buf().lines.len() - 1;
        if kind == Kind::Linewise {
            let (l1, l2) = (a.0, b.0.min(last));
            let text = self.buf().lines[l1..=l2].join("\n");
            self.register = Some((text.clone(), true));
            match op {
                'y' => {
                    if self.buf().line != l1 {
                        self.go(l1, self.buf().col);
                    }
                    return Some(Action::Yank(text));
                }
                'd' => {
                    let buf = self.buf_mut();
                    buf.save();
                    buf.lines.drain(l1..=l2);
                    if buf.lines.is_empty() {
                        buf.lines.push(String::new());
                    }
                    let l = l1.min(buf.lines.len() - 1);
                    let c = buf.first_char(l);
                    self.go(l, c);
                }
                _ => {
                    let buf = self.buf_mut();
                    buf.save();
                    buf.lines.splice(l1..=l2, [String::new()]);
                    self.mode = Mode::Insert;
                    self.go(l1, 0);
                }
            }
            return None;
        }
        let mut end = match kind {
            Kind::Inclusive => (b.0, b.1.saturating_add(1)),
            _ => b,
        };
        end.1 = end.1.min(self.buf().chars(end.0));
        // an exclusive motion that ends at the start of a line stops at the end of the last
        if kind == Kind::Exclusive && end.1 == 0 && end.0 > a.0 {
            end = (end.0 - 1, self.buf().chars(end.0 - 1));
        }
        let text = self.buf().slice(a, end);
        if op == 'y' {
            self.register = Some((text.clone(), false));
            self.go(a.0, a.1);
            return Some(Action::Yank(text));
        }
        let buf = self.buf_mut();
        buf.save();
        if a < end {
            let cut = buf.remove(a, end);
            self.register = Some((cut, false));
        }
        if op == 'c' {
            self.mode = Mode::Insert;
        }
        self.go(a.0, a.1);
        None
    }

    fn paste(&mut self, after: bool, n: usize) {
        let Some((text, linewise)) = self.register.clone() else {
            self.message = Some("E353: Nothing in register \"".into());
            return;
        };
        let (line, col, len) = (self.buf().line, self.buf().col, self.buf().len());
        let buf = self.buf_mut();
        buf.save();
        if linewise {
            let at = if after { line + 1 } else { line };
            let lines: Vec<String> = (0..n)
                .flat_map(|_| text.split('\n').map(str::to_string))
                .collect();
            buf.lines.splice(at..at, lines);
            let c = buf.first_char(at);
            self.go(at, c);
        } else {
            buf.line = line;
            buf.col = if after && len > 0 { col + 1 } else { col };
            self.type_text(&text.repeat(n));
            let (l, c) = (self.buf().line, self.buf().col);
            self.go(l, c.saturating_sub(1));
        }
    }

    /// `J`, `times - 1` times: the next line onto this one, its indent swapped for a space.
    fn join(&mut self, line: usize, times: usize) {
        let buf = self.buf_mut();
        if line + 1 >= buf.lines.len() {
            return;
        }
        buf.save();
        let mut at = 0;
        for _ in 0..times.max(2) - 1 {
            if line + 1 >= buf.lines.len() {
                break;
            }
            let next = buf.lines.remove(line + 1);
            let next = next.trim_start();
            let cur = buf.lines[line].trim_end().to_string();
            at = cur.chars().count();
            let space = if next.is_empty() || cur.is_empty() || next.starts_with(')') {
                ""
            } else {
                " "
            };
            buf.lines[line] = format!("{cur}{space}{next}");
        }
        self.go(line, at);
    }

    /// Put each character from `a` up to `b` through `f`: for ~, u, U and r in visual mode.
    fn rewrite(&mut self, a: Pos, b: Pos, f: impl Fn(char) -> String) {
        let buf = self.buf_mut();
        buf.save();
        let text = buf.remove(a, b);
        let new: String = text
            .chars()
            .map(|c| if c == '\n' { "\n".into() } else { f(c) })
            .collect();
        (buf.line, buf.col) = a;
        self.type_text(&new);
        self.go(a.0, a.1);
    }

    /// A key in visual mode: motions move the cursor, and the rest act on the selection.
    fn visual_key(&mut self, key: &str) -> Option<Action> {
        let lines = self.mode == Mode::VisualLine;
        if key == "Escape" {
            self.pending.clear();
            self.count = 0;
            self.normal();
            return None;
        }
        let wants_char = self.pending.ends_with(['f', 'F', 't', 'T', 'r'])
            || matches!(self.pending.as_str(), "i" | "a");
        if !wants_char
            && let Some(d) = key
                .parse::<usize>()
                .ok()
                .filter(|d| *d > 0 || self.count > 0)
        {
            self.count = (self.count * 10 + d).min(9999);
            return None;
        }
        let seq = format!("{}{key}", std::mem::take(&mut self.pending));
        let count = std::mem::take(&mut self.count);
        let n = count.max(1);
        let (start, end, _) = self.selection()?;
        let (line, col) = (self.buf().line, self.buf().col);
        // the selection as an operator takes it: up to just past its last character
        let past = |v: &Vim| {
            if lines {
                ((start.0, 0), (end.0, v.buf().chars(end.0)))
            } else {
                (start, (end.0, (end.1 + 1).min(v.buf().chars(end.0))))
            }
        };
        let kind = if lines {
            Kind::Linewise
        } else {
            Kind::Inclusive
        };
        match seq.as_str() {
            "v" if lines => self.mode = Mode::Visual,
            "V" if !lines => self.mode = Mode::VisualLine,
            "v" | "V" => self.normal(),
            "o" => {
                let other = self.anchor;
                self.anchor = (line, col);
                self.go(other.0, other.1);
            }
            "g" | "z" | "[" | "]" | "r" | "i" | "a" => {
                self.pending = seq.clone();
                self.count = count;
            }
            "d" | "x" | "y" | "c" => {
                self.mode = Mode::Normal;
                let op = if seq == "x" {
                    'd'
                } else {
                    seq.chars().next().unwrap_or('d')
                };
                return self.operate(op, start, end, kind);
            }
            "D" | "X" | "Y" | "C" | "S" | "R" => {
                self.mode = Mode::Normal;
                let op = match seq.as_str() {
                    "D" | "X" => 'd',
                    "Y" => 'y',
                    _ => 'c',
                };
                return self.operate(op, start, end, Kind::Linewise);
            }
            "~" | "u" | "U" => {
                let (a, b) = past(self);
                self.mode = Mode::Normal;
                let how = seq.clone();
                self.rewrite(a, b, |c| match how.as_str() {
                    "u" => c.to_lowercase().collect(),
                    "U" => c.to_uppercase().collect(),
                    _ if c.is_uppercase() => c.to_lowercase().collect(),
                    _ => c.to_uppercase().collect(),
                });
                self.go(start.0, if lines { 0 } else { start.1 });
            }
            "J" => {
                self.mode = Mode::Normal;
                self.join(start.0, end.0 - start.0 + 1);
            }
            "p" | "P" => {
                // the selection is replaced by what was yanked
                let yanked = self.register.clone();
                self.mode = Mode::Normal;
                self.operate('d', start, end, kind);
                self.register = yanked;
                self.paste(false, n);
            }
            ":" => {
                self.normal();
                return Some(Action::Cmdline);
            }
            "/" => return Some(Action::Search(true)),
            "?" => return Some(Action::Search(false)),
            "s" => return Some(Action::Flash),
            _ if seq.starts_with('r') && seq.chars().count() == 2 => {
                let c = seq.chars().nth(1).unwrap_or(' ');
                let (a, b) = past(self);
                self.mode = Mode::Normal;
                self.rewrite(a, b, |_| c.to_string());
            }
            // a text object: the selection becomes it
            _ if seq.starts_with(['i', 'a']) && seq.chars().count() == 2 => {
                if let Step::Span(a, b, k) = self.target(&seq, n, count, true) {
                    if k == Kind::Linewise {
                        self.mode = Mode::VisualLine;
                        self.anchor = a;
                        self.go(b.0, 0);
                    } else {
                        self.anchor = a;
                        let (l, c) = if b.1 == 0 && b.0 > a.0 {
                            (b.0 - 1, usize::MAX)
                        } else {
                            (b.0, b.1.saturating_sub(1))
                        };
                        self.go(l, c);
                    }
                }
            }
            motion => match self.target(motion, n, count, false) {
                Step::More => {
                    self.pending = seq.clone();
                    self.count = count;
                }
                Step::To((l, c), _) => {
                    let keep_want =
                        matches!(motion, "j" | "k" | "ArrowDown" | "ArrowUp" | "C-d" | "C-u");
                    self.go(l, c);
                    if !keep_want && motion != "$" && motion != "End" {
                        let buf = self.buf_mut();
                        buf.want = buf.col;
                    }
                }
                Step::No | Step::Span(..) => {}
            },
        }
        None
    }

    /// A key in normal mode.
    pub fn key(&mut self, key: &str) -> Option<Action> {
        let action = self.command(key);
        action.or_else(|| self.message.take().map(Action::Note))
    }

    fn command(&mut self, key: &str) -> Option<Action> {
        if matches!(self.mode, Mode::Visual | Mode::VisualLine) {
            return self.visual_key(key);
        }
        if key == "Escape" {
            self.pending.clear();
            (self.count, self.op_count) = (0, 0);
            self.hlsearch = false;
            return None;
        }
        // after f, t, r or i: any key is just a character, digits too
        let op_first = self.pending.starts_with(['d', 'c', 'y']);
        let after_op = if op_first { &self.pending[1..] } else { "" };
        let wants_char = self.pending.ends_with(['f', 'F', 't', 'T', 'r'])
            || (op_first && matches!(after_op, "i" | "a"));
        if !wants_char
            && let Some(d) = key
                .parse::<usize>()
                .ok()
                .filter(|d| *d > 0 || self.count > 0)
        {
            self.count = (self.count * 10 + d).min(9999);
            return None;
        }
        let seq = format!("{}{key}", std::mem::take(&mut self.pending));
        let count = std::mem::take(&mut self.count);
        let op_count = std::mem::take(&mut self.op_count);
        let given = count.max(1) * op_count.max(1) * (count > 0 || op_count > 0) as usize;
        let n = given.max(1);
        let (line, col) = (self.buf().line, self.buf().col);

        if let Some(op) = seq.chars().next().filter(|c| matches!(c, 'd' | 'c' | 'y')) {
            let motion = &seq[1..];
            if motion.is_empty() {
                self.pending = seq;
                self.op_count = count;
                return None;
            }
            // dd, cc, yy: whole lines
            if motion.len() == 1 && motion.starts_with(op) {
                let end = (line + n - 1).min(self.buf().lines.len() - 1);
                return self.operate(op, (line, 0), (end, 0), Kind::Linewise);
            }
            let motion = motion.to_string();
            return match self.target(&motion, n, given, true) {
                Step::More => {
                    self.pending = seq;
                    self.op_count = op_count;
                    self.count = count;
                    None
                }
                Step::No => None,
                Step::To(to, kind) => {
                    // cw changes to the end of the word, like ce
                    let e = motion.replace('w', "e").replace('W', "E");
                    if op == 'c'
                        && matches!(motion.as_str(), "w" | "W")
                        && self.buf().class(line, col, false) != 0
                        && let Step::To(to, kind) = self.target(&e, n, given, true)
                    {
                        return self.operate(op, (line, col), to, kind);
                    }
                    self.operate(op, (line, col), to, kind)
                }
                Step::Span(a, b, kind) => self.operate(op, a, b, kind),
            };
        }

        match seq.as_str() {
            "g" | "z" | "[" | "]" | "r" => {
                self.pending = seq.clone();
                self.count = count;
                return None;
            }
            "gf" => return self.buf().link().map(Action::Follow),
            "gt" | "]b" => return self.neighbour(1),
            "gT" | "[b" => return self.neighbour(-1),
            "zz" => return Some(Action::Scroll("center")),
            "zt" => return Some(Action::Scroll("start")),
            "zb" => return Some(Action::Scroll("end")),
            "Enter" => match self.buf().link() {
                Some(href) => return Some(Action::Follow(href)),
                None => {
                    let l = (line + n).min(self.buf().lines.len() - 1);
                    let c = self.buf().first_char(l);
                    self.go(l, c);
                }
            },
            "L" => return self.neighbour(1),
            "H" => return self.neighbour(-1),
            ":" => return Some(Action::Cmdline),
            "/" => return Some(Action::Search(true)),
            "?" => return Some(Action::Search(false)),
            "s" => return Some(Action::Flash),
            "v" | "V" => {
                self.anchor = (line, col);
                self.mode = if seq == "v" {
                    Mode::Visual
                } else {
                    Mode::VisualLine
                };
            }
            "i" => self.insert(),
            "I" => {
                self.insert();
                let c = self.buf().first_char(line);
                self.go(line, c);
            }
            "a" => {
                self.insert();
                self.go(line, col + 1);
            }
            "A" => {
                self.insert();
                self.go(line, usize::MAX);
            }
            "o" => {
                self.insert();
                self.go(line, usize::MAX);
                self.type_text("\n");
            }
            "O" => {
                self.insert();
                self.go(line, 0);
                self.type_text("\n");
                self.go(line, 0);
            }
            "x" | "X" | "D" | "C" | "S" | "Y" => {
                let (op, motion) = match seq.as_str() {
                    "x" => ('d', "l"),
                    "X" => ('d', "h"),
                    "D" => ('d', "$"),
                    "C" => ('c', "$"),
                    "S" => ('c', ""),
                    _ => ('y', "$"),
                };
                if motion.is_empty() {
                    let end = (line + n - 1).min(self.buf().lines.len() - 1);
                    return self.operate(op, (line, 0), (end, 0), Kind::Linewise);
                }
                if let Step::To(to, kind) = self.target(motion, n, given, true) {
                    return self.operate(op, (line, col), to, kind);
                }
            }
            "p" => self.paste(true, n),
            "P" => self.paste(false, n),
            "J" => self.join(line, n),
            "~" => {
                let buf = self.buf_mut();
                if buf.len() > 0 {
                    buf.save();
                    let flipped: String = buf.lines[line]
                        .chars()
                        .enumerate()
                        .map(|(i, c)| {
                            if (col..col + n).contains(&i) {
                                if c.is_uppercase() {
                                    c.to_lowercase().collect::<String>()
                                } else {
                                    c.to_uppercase().collect()
                                }
                            } else {
                                c.to_string()
                            }
                        })
                        .collect();
                    buf.lines[line] = flipped;
                    self.go(line, col + n);
                }
            }
            "u" => {
                let buf = self.buf_mut();
                match buf.undo.pop() {
                    Some(s) => {
                        let now = buf.snapshot();
                        buf.redo.push(now);
                        buf.lines = s.lines;
                        self.go(s.line, s.col);
                    }
                    None => self.message = Some("Already at oldest change".into()),
                }
            }
            "C-r" => {
                let buf = self.buf_mut();
                match buf.redo.pop() {
                    Some(s) => {
                        let now = buf.snapshot();
                        buf.undo.push(now);
                        buf.lines = s.lines;
                        self.go(s.line, s.col);
                    }
                    None => self.message = Some("Already at newest change".into()),
                }
            }
            _ if seq.starts_with('r') && seq.chars().count() == 2 => {
                let c = seq.chars().nth(1).unwrap_or(' ');
                let buf = self.buf_mut();
                if col + n <= buf.len() {
                    buf.save();
                    let replaced: String = buf.lines[line]
                        .chars()
                        .enumerate()
                        .map(|(i, ch)| if (col..col + n).contains(&i) { c } else { ch })
                        .collect();
                    buf.lines[line] = replaced;
                    self.go(line, col + n - 1);
                }
            }
            motion => match self.target(motion, n, given, false) {
                Step::More => {
                    self.pending = seq.clone();
                    self.count = count;
                }
                Step::To((l, c), _) => {
                    let keep_want =
                        matches!(motion, "j" | "k" | "ArrowDown" | "ArrowUp" | "C-d" | "C-u");
                    self.go(l, c);
                    if !keep_want && motion != "$" && motion != "End" {
                        let buf = self.buf_mut();
                        buf.want = buf.col;
                    }
                }
                Step::No | Step::Span(..) => {}
            },
        }
        None
    }

    /// The tab `by` along from this one, wrapping round.
    fn neighbour(&self, by: isize) -> Option<Action> {
        let pos = self.tabs.iter().position(|&t| t == self.cur).unwrap_or(0);
        let next = (pos as isize + by).rem_euclid(self.tabs.len() as isize) as usize;
        Some(Action::Follow(format!(
            "#{}",
            self.bufs[self.tabs[next]].name
        )))
    }
}

/// f and F, t and T, the other way round, for `,`.
fn flip(kind: char) -> char {
    match kind {
        'f' => 'F',
        'F' => 'f',
        't' => 'T',
        _ => 't',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vim(text: &'static str) -> Vim {
        Vim::new([("README.md", text), ("projects/rias.md", "x")].into_iter())
    }

    fn keys(v: &mut Vim, keys: &str) {
        for k in keys.chars() {
            v.key(&k.to_string());
        }
    }

    fn at(v: &Vim) -> (usize, usize) {
        (v.buf().line, v.buf().col)
    }

    fn lines(v: &Vim) -> Vec<&str> {
        v.buf().lines.iter().map(String::as_str).collect()
    }

    #[test]
    fn motions() {
        let mut v = vim("one two, señor\n\nlast line\nx");
        keys(&mut v, "w");
        assert_eq!(at(&v), (0, 4));
        keys(&mut v, "ww");
        assert_eq!(at(&v), (0, 9));
        keys(&mut v, "e");
        assert_eq!(at(&v), (0, 13));
        keys(&mut v, "w");
        assert_eq!(at(&v), (1, 0));
        keys(&mut v, "b");
        assert_eq!(at(&v), (0, 9));
        keys(&mut v, "$jj");
        assert_eq!(at(&v), (2, 8));
        keys(&mut v, "gg2j");
        assert_eq!(at(&v), (2, 0));
        keys(&mut v, "10k3G");
        assert_eq!(at(&v), (2, 0));
        keys(&mut v, "G}{");
        assert_eq!(at(&v), (1, 0));
    }

    #[test]
    fn words_and_finds() {
        let mut v = vim("a.b c-d (e [f]) g");
        keys(&mut v, "W");
        assert_eq!(at(&v), (0, 4));
        keys(&mut v, "E");
        assert_eq!(at(&v), (0, 6));
        keys(&mut v, "B");
        assert_eq!(at(&v), (0, 4));
        keys(&mut v, "0w");
        assert_eq!(at(&v), (0, 1));
        keys(&mut v, "0fe");
        assert_eq!(at(&v), (0, 9));
        keys(&mut v, "0t(");
        assert_eq!(at(&v), (0, 7));
        keys(&mut v, "0f ;");
        assert_eq!(at(&v), (0, 7));
        keys(&mut v, ",");
        assert_eq!(at(&v), (0, 3));
        keys(&mut v, "0f(%");
        assert_eq!(at(&v), (0, 14));
        keys(&mut v, "%");
        assert_eq!(at(&v), (0, 8));
    }

    #[test]
    fn operators() {
        let mut v = vim("one two three\nfour (five six) seven\n\"quoted words\" end");
        keys(&mut v, "dw");
        assert_eq!(lines(&v)[0], "two three");
        keys(&mut v, "wD");
        assert_eq!(lines(&v)[0], "two ");
        keys(&mut v, "u0cw");
        v.type_text("TWO");
        v.normal();
        assert_eq!(lines(&v)[0], "TWO three");
        keys(&mut v, "jfidi(");
        assert_eq!(lines(&v)[1], "four () seven");
        keys(&mut v, "u");
        assert_eq!(lines(&v)[1], "four (five six) seven");
        keys(&mut v, "0fida(");
        assert_eq!(lines(&v)[1], "four  seven");
        keys(&mut v, "jlci\"");
        v.type_text("x");
        v.normal();
        assert_eq!(lines(&v)[2], "\"x\" end");
        keys(&mut v, "ggyiwP");
        assert_eq!(lines(&v)[0], "TWOTWO three");
        keys(&mut v, "$diw");
        assert_eq!(lines(&v)[0], "TWOTWO ");
        keys(&mut v, "gg2yyGp");
        assert_eq!(v.buf().lines.len(), 5);
        assert_eq!(at(&v), (3, 0));
        keys(&mut v, "dj");
        assert_eq!(v.buf().lines.len(), 3);
        keys(&mut v, "ggdG");
        assert_eq!(lines(&v), [""]);
    }

    #[test]
    fn editing() {
        let mut v = vim("añb\ntwo\nthree");
        keys(&mut v, "lx");
        assert_eq!(v.buf().lines[0], "ab");
        keys(&mut v, "u");
        assert_eq!(v.buf().lines[0], "añb");
        assert!(!v.buf().modified());
        v.key("C-r");
        assert_eq!(v.buf().lines[0], "ab");
        keys(&mut v, "u");
        keys(&mut v, "gg2ddp");
        assert_eq!(v.buf().lines, ["three", "añb", "two"]);
        keys(&mut v, "uu");
        assert!(!v.buf().modified());
        keys(&mut v, "ggo");
        v.type_text("hi\nyo");
        v.backspace();
        v.normal();
        assert_eq!(v.buf().lines, ["añb", "hi", "y", "two", "three"]);
        keys(&mut v, "u");
        assert!(!v.buf().modified());
        keys(&mut v, "J");
        assert_eq!(lines(&v)[0], "añb two");
        keys(&mut v, "0~~rZ");
        assert_eq!(lines(&v)[0], "AÑZ two");
        keys(&mut v, "9dd");
        assert_eq!(v.buf().lines, [""]);
        keys(&mut v, "xjkwbe$}{");
        assert_eq!(at(&v), (0, 0));
    }

    #[test]
    fn visual() {
        let mut v = vim("one two three\nfour five\nsix");
        keys(&mut v, "wvey");
        assert_eq!(v.mode, Mode::Normal);
        keys(&mut v, "$p");
        assert_eq!(lines(&v)[0], "one two threetwo");
        keys(&mut v, "u0vlld");
        assert_eq!(lines(&v)[0], " two three");
        keys(&mut v, "jVjd");
        assert_eq!(lines(&v), [" two three"]);
        keys(&mut v, "uu");
        assert!(!v.buf().modified());
        keys(&mut v, "ggwviwU");
        assert_eq!(lines(&v)[0], "one TWO three");
        keys(&mut v, "0vjJ");
        assert_eq!(lines(&v)[0], "one TWO three four five");
        keys(&mut v, "0velc");
        v.type_text("1");
        v.normal();
        assert_eq!(lines(&v)[0], "1TWO three four five");
        // o swaps ends, and Esc leaves without changing anything
        keys(&mut v, "$vbo");
        assert_eq!(at(&v), (0, 19));
        v.key("Escape");
        assert_eq!(v.mode, Mode::Normal);
        keys(&mut v, "0vrx");
        assert_eq!(lines(&v)[0], "xTWO three four five");
    }

    #[test]
    fn writing() {
        let mut v = vim("one\ntwo");
        keys(&mut v, "dd");
        assert!(v.buf().modified());
        assert_eq!(v.write(0), "two");
        assert!(!v.buf().modified());
        // closing keeps what was written, and :e! goes back to it
        keys(&mut v, "x");
        v.close(0);
        assert_eq!(lines(&v), ["two"]);
        v.restore(1, "saved\ntext");
        v.open(1);
        assert_eq!(lines(&v), ["saved", "text"]);
        assert!(!v.buf().modified());
    }

    #[test]
    fn search() {
        let mut v = vim("alpha beta\ngamma Beta\nbeta");
        assert_eq!(
            v.key("n"),
            Some(Action::Note("E35: No previous regular expression".into()))
        );
        assert_eq!(
            v.search("beta", true),
            Some(Action::Note("/beta [1/3]".into()))
        );
        assert_eq!(at(&v), (0, 6));
        keys(&mut v, "n");
        assert_eq!(at(&v), (1, 6));
        keys(&mut v, "nn");
        assert_eq!(at(&v), (0, 6));
        keys(&mut v, "N");
        assert_eq!(at(&v), (2, 0));
        v.search("Beta", true);
        assert_eq!(at(&v), (1, 6));
        assert!(matches!(v.search("zzz", true), Some(Action::Note(m)) if m.starts_with("E486")));
        keys(&mut v, "gg*");
        assert_eq!(at(&v), (0, 0));
        keys(&mut v, "w*");
        assert_eq!(at(&v), (1, 6));
        keys(&mut v, "ggdnx");
        assert_eq!(lines(&v)[0], "eta");
    }

    #[test]
    fn links() {
        let mut v = vim("see rias.md or yew.rs now");
        let follow = |s: &str| Some(Action::Follow(s.to_string()));
        assert_eq!(v.key("Enter"), follow("#projects/rias.md"));
        keys(&mut v, "15l");
        assert_eq!(v.key("Enter"), follow("https://yew.rs"));
        assert_eq!(v.key("H"), follow("#README.md"));
        v.open(1);
        assert_eq!(v.key("H"), follow("#README.md"));
        assert_eq!(v.key("L"), follow("#README.md"));
        v.open(0);
        assert_eq!(v.key("L"), follow("#projects/rias.md"));
    }

    #[test]
    fn tabs() {
        let mut v = vim("hello");
        v.open(1);
        keys(&mut v, "x");
        assert!(v.buf().modified());
        assert_eq!(v.tabs, [0, 1]);
        // closing the one showing moves left, and its edits are gone
        assert_eq!(v.close(1), 0);
        assert_eq!(v.tabs, [0]);
        assert!(!v.bufs[1].modified());
        // closing the last tab leaves the README
        assert_eq!(v.close(0), 0);
        assert_eq!(v.tabs, [0]);
    }
}
