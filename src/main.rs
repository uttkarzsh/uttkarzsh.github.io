mod picker;
mod syntax;
mod vim;

use gloo_events::{EventListener, EventListenerOptions};
use gloo_timers::callback::{Interval, Timeout};
use vim::{Action, Mode, Vim};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;

/// Every file, by its path under content/en and content/es, where it's plain markdown.
/// To add one, put it in both and name it here.
macro_rules! files {
    ($($path:literal),* $(,)?) => {
        const FILES: &[&str] = &[$($path),*];

        fn text(file: &str, lang: Lang) -> &'static str {
            match (file, lang) {
                $(
                    ($path, Lang::En) => include_str!(concat!("../content/en/", $path)),
                    ($path, Lang::Es) => include_str!(concat!("../content/es/", $path)),
                )*
                _ => "",
            }
        }
    };
}

files!(
    "README.md",
    "how-to-navigate.md",
    "projects/rias.md",
    "projects/laniakea.md",
    "projects/groth16.md",
    "projects/azazel.md",
    "projects/koneko.md",
    "projects/plonk.md",
);

/// Each project's repo and its default branch, for the statusline, as lualine shows it.
const BRANCHES: &[(&str, &str)] = &[
    ("projects/rias.md", "mother"),
    ("projects/laniakea.md", "mother"),
    ("projects/groth16.md", "main"),
    ("projects/azazel.md", "mother"),
    ("projects/koneko.md", "mother"),
    ("projects/plonk.md", "main"),
];

/// The repo a file's history comes from: its project's, or else this site's.
fn repo_of(file: &str) -> &'static str {
    match file
        .strip_prefix("projects/")
        .and_then(|f| f.strip_suffix(".md"))
    {
        Some("rias") => "rias",
        Some("laniakea") => "laniakea",
        Some("groth16") => "groth16",
        Some("azazel") => "azazel",
        Some("koneko") => "koneko",
        Some("plonk") => "plonk",
        _ => "uttkarzsh.github.io",
    }
}

/// A commit, as github's api has it.
#[derive(Clone, PartialEq)]
struct Commit {
    sha: String,
    /// its first line
    message: String,
    /// ms since the epoch
    date: f64,
    url: String,
}

enum Log {
    Loading,
    Done(Vec<Commit>),
    Failed(String),
}

/// How long a fetched log is reused for, before github is asked again.
const LOG_FRESH_MS: f64 = 10.0 * 60.0 * 1000.0;

/// The repo's latest commits on its default branch, from github, or from this tab's
/// session if they were fetched in the last few minutes. Unauthenticated, github allows
/// 60 requests an hour.
async fn fetch_log(repo: &'static str) -> Result<Vec<Commit>, String> {
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;
    let session = window().session_storage().ok().flatten();
    let key = format!("gitlog/{repo}");
    if let Some(cached) = session
        .as_ref()
        .and_then(|s| s.get_item(&key).ok().flatten())
        && let Some((when, rest)) = cached.split_once('\n')
        && js_sys::Date::now() - when.parse::<f64>().unwrap_or(0.0) < LOG_FRESH_MS
    {
        let commits = rest.lines().filter_map(|l| {
            let mut f = l.splitn(4, '\t');
            Some(Commit {
                sha: f.next()?.into(),
                date: f.next()?.parse().ok()?,
                url: f.next()?.into(),
                message: f.next()?.into(),
            })
        });
        return Ok(commits.collect());
    }
    let url = format!("https://api.github.com/repos/uttkarzsh/{repo}/commits?per_page=30");
    let offline = |_| "couldn't reach github".to_string();
    let resp: web_sys::Response = JsFuture::from(window().fetch_with_str(&url))
        .await
        .map_err(offline)?
        .dyn_into()
        .map_err(offline)?;
    if !resp.ok() {
        return Err(match resp.status() {
            403 | 429 => "github's rate limit: try again in a while".into(),
            n => format!("github answered {n}"),
        });
    }
    let json = JsFuture::from(resp.json().map_err(offline)?)
        .await
        .map_err(offline)?;
    let get = |v: &JsValue, path: &[&str]| {
        path.iter()
            .fold(v.clone(), |v, k| {
                js_sys::Reflect::get(&v, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
            })
            .as_string()
            .unwrap_or_default()
    };
    let commits: Vec<Commit> = js_sys::Array::from(&json)
        .iter()
        .map(|c| Commit {
            sha: get(&c, &["sha"]),
            message: get(&c, &["commit", "message"])
                .lines()
                .next()
                .unwrap_or_default()
                .to_string(),
            date: js_sys::Date::parse(&get(&c, &["commit", "author", "date"])),
            url: get(&c, &["html_url"]),
        })
        .collect();
    if let Some(session) = session {
        let rows: Vec<String> = commits
            .iter()
            .map(|c| {
                format!(
                    "{}\t{}\t{}\t{}",
                    c.sha,
                    c.date,
                    c.url,
                    c.message.replace('\t', " ")
                )
            })
            .collect();
        let _ = session.set_item(
            &key,
            &format!("{}\n{}", js_sys::Date::now(), rows.join("\n")),
        );
    }
    Ok(commits)
}

/// "3 days ago", roughly, as git log --relative-date puts it.
fn ago(ms: f64, lang: Lang) -> String {
    let s = ((js_sys::Date::now() - ms) / 1000.0).max(0.0) as u64;
    let (n, en, es) = match s {
        0..60 => return lang.t("just now", "ahora mismo").into(),
        60..3600 => (s / 60, "minute", "minuto"),
        3600..86400 => (s / 3600, "hour", "hora"),
        86400..2_592_000 => (s / 86400, "day", "día"),
        2_592_000..31_536_000 => (s / 2_592_000, "month", "mes"),
        _ => (s / 31_536_000, "year", "año"),
    };
    let plural = if n == 1 {
        ""
    } else if es == "mes" {
        "es"
    } else {
        "s"
    };
    match lang {
        Lang::En => format!("{n} {en}{} ago", if n == 1 { "" } else { "s" }),
        Lang::Es => format!("hace {n} {es}{plural}"),
    }
}

/// The explorer's folders, in order, after the files at the top. A folder holds the files
/// under it in FILES, and may hold none yet.
const DIRS: &[&str] = &["projects", "blogs"];

/// A file's name without its folder.
fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The files in `dir`.
fn children(dir: &str) -> impl Iterator<Item = usize> + '_ {
    let inside = move |f: &&str| f.strip_prefix(dir).is_some_and(|r| r.starts_with('/'));
    (0..FILES.len()).filter(move |&i| inside(&FILES[i]))
}

/// The telescope picker: which one, what's typed, and the result picked.
#[derive(Clone, Copy, PartialEq)]
enum Find {
    Files,
    Grep,
    Buffers,
}

struct Picker {
    kind: Find,
    query: String,
    sel: usize,
}

/// A result in the picker: a file, and for grep where in it, with the characters to
/// highlight in `label`.
struct Hit {
    file: usize,
    line: usize,
    col: usize,
    label: String,
    marks: Vec<usize>,
}

/// flash.nvim's jump: what's typed, and the lines on screen it labels.
struct Flash {
    pattern: String,
    first: usize,
    last: usize,
}

/// flash's labels, home row first.
const LABELS: &str = "asdfghjklqwertyuiopzxcvbnm";

/// A row of the explorer.
#[derive(Clone, Copy, PartialEq)]
enum Node {
    File(usize),
    Dir(&'static str),
}

/// The colorschemes; their colours are in styles.css. Every visit starts in the first.
const THEMES: &[&str] = &[
    "vesper",
    "tokyonight",
    "catppuccin",
    "gruvbox",
    "rose-pine",
    "kanagawa",
    "nord",
    "solarized",
];

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    En,
    Es,
}

impl Lang {
    fn code(self) -> &'static str {
        self.t("en", "es")
    }

    fn other(self) -> Lang {
        match self {
            Lang::En => Lang::Es,
            Lang::Es => Lang::En,
        }
    }

    fn t<T>(self, en: T, es: T) -> T {
        match self {
            Lang::En => en,
            Lang::Es => es,
        }
    }
}

// ── The page ────────────────────────────────────────────────────

fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}

fn root() -> Element {
    let doc = window().document().expect("document");
    doc.document_element().expect("root element")
}

fn stored(key: &str) -> Option<String> {
    window().local_storage().ok()??.get_item(key).ok()?
}

fn store(key: &str, value: &str) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.set_item(key, value);
    }
}

fn unstore(key: &str) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.remove_item(key);
    }
}

/// FNV-1a, to tell whether a file has changed on the site since it was written over.
fn fingerprint(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

/// Where `:w` keeps a file, for this browser.
fn saved_key(file: &str, lang: Lang) -> String {
    format!("written/{}/{file}", lang.code())
}

/// The file as written with `:w`, unless the site's own copy has changed since: then the
/// new one wins, rather than an old edit hiding it for good.
fn written(file: &str, lang: Lang) -> Option<String> {
    let value = stored(&saved_key(file, lang))?;
    let (mark, text) = value.split_once('\n')?;
    (mark == fingerprint(self::text(file, lang))).then(|| text.to_string())
}

/// Too narrow for the explorer to sit beside the text, so it goes over it.
fn is_narrow() -> bool {
    window()
        .match_media("(max-width: 900px)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// A phone or tablet, most likely without a keyboard.
fn is_touch() -> bool {
    window()
        .match_media("(hover: none) and (pointer: coarse)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// The file named in the url's hash, else the README.
fn routed_file() -> usize {
    hashed_file().unwrap_or(0)
}

/// The file the url's hash names, if any.
fn hashed_file() -> Option<usize> {
    let hash = window().location().hash().unwrap_or_default();
    let name = hash.strip_prefix('#').unwrap_or_default();
    FILES.iter().position(|f| *f == name || base(f) == name)
}

fn follow(href: &str) {
    if href.starts_with("https:") {
        let _ = window().open_with_url_and_target_and_features(href, "_blank", "noopener");
    } else {
        let _ = window().location().set_href(href);
    }
}

/// Minutes into the day in india, utc+5:30.
fn ist() -> u32 {
    ((js_sys::Date::now() / 60_000.0 + 330.0) % 1440.0) as u32
}

/// The (line, column) of a click, or None if it was on a link or selected some text.
fn clicked(e: &MouseEvent) -> Option<(usize, usize)> {
    let target: Element = e.target()?.dyn_into().ok()?;
    let sel = window().get_selection().ok()??;
    if target.closest("a").ok()?.is_some() || !sel.is_collapsed() {
        return None;
    }
    let line = target.closest(".line").ok()??;
    let i = line.get_attribute("data-i")?.parse().ok()?;
    let text = line.query_selector(".text").ok()??;
    // the browser has already put a caret where the click landed: count up to it
    let col = sel
        .anchor_node()
        .filter(|node| text.contains(Some(node)))
        .and_then(|node| {
            let range = window().document()?.create_range().ok()?;
            range.set_start(&text, 0).ok()?;
            range.set_end(&node, sel.anchor_offset()).ok()?;
            Some(String::from(range.to_string()).chars().count())
        });
    Some((i, col.unwrap_or(0)))
}

// ── App ─────────────────────────────────────────────────────────

/// What's in the insert-mode textarea between keystrokes: typing adds to it and backspace
/// removes it, which is how phone keyboards, that don't send real key events, are read.
const SENTINEL: &str = "x";

struct App {
    vim: Vim,
    theme: usize,
    lang: Lang,
    /// the `:` box, when open: what's typed, and the completion picked with tab
    cmd: Option<(String, Option<usize>)>,
    help: bool,
    /// keys typed after <space>, while which-key waits for the rest
    leader: Option<String>,
    /// the explorer: open, has the focus, its cursor row, its expanded folders
    tree: bool,
    tree_focus: bool,
    tree_cur: usize,
    folds: Vec<&'static str>,
    picker: Option<Picker>,
    finder: NodeRef,
    preview: NodeRef,
    /// what the preview shows, file and line, so it's scrolled into place once per change
    previewed: Option<(usize, usize)>,
    /// the `:` box is a search, forward or back
    searching: Option<bool>,
    flash: Option<Flash>,
    /// git log's popup: the repo, and the commit picked
    gitlog: Option<(&'static str, usize)>,
    logs: std::collections::HashMap<&'static str, Log>,
    /// zz, zt or zb asked for, to do after rendering
    align: Option<&'static str>,
    /// the last message, and the timer that clears it
    note: Option<(String, Timeout)>,
    /// the message is a warning, not just news
    warning: bool,
    /// the file last checked for having been written over, to warn once per opening
    checked: Option<usize>,
    minute: u32,
    /// the cursor moved, so scroll to it after rendering
    moved: bool,
    scroller: NodeRef,
    keyboard: NodeRef,
    cmdline: NodeRef,
    /// the end of a dead key or an ime's word, which yew has no attribute for
    composed: Option<EventListener>,
    _listeners: [EventListener; 2],
    _clock: Interval,
}

enum Msg {
    /// a key in normal mode
    Key(String),
    /// an arrow key in insert mode
    Arrow(String),
    /// the textarea changed
    Typed,
    Insert,
    Normal,
    Click(usize, usize),
    Route,
    CloseTab(usize),
    /// a row of the explorer, clicked
    TreeClick(usize),
    /// telescope: type, move, open
    PickQuery(String),
    PickMove(isize),
    PickOpen(Option<usize>),
    /// half a page down (1) or up (-1) in the preview
    PickScroll(i32),
    /// open git log for the file showing
    GitLog,
    GitLoaded(&'static str, Result<Vec<Commit>, String>),
    /// a commit in git log, clicked
    GitOpen(usize),
    Theme(isize),
    Lang,
    /// open the `:` box, or change what's in it
    Cmd(String),
    CmdKey(String),
    /// run this, or complete it if it still needs an argument
    CmdPick(String),
    Close,
    ClearNote,
    /// a file came into view: warn if it's been written over
    Opened(usize),
    Tick,
}

/// Every file, as the site has it or as written over with `:w` in this browser.
fn load(lang: Lang) -> Vim {
    let mut vim = Vim::new(FILES.iter().map(|f| (*f, text(f, lang))));
    for (i, file) in FILES.iter().enumerate() {
        if let Some(text) = written(file, lang) {
            vim.restore(i, &text);
        }
    }
    vim
}

impl App {
    fn note(&mut self, ctx: &Context<Self>, text: impl Into<String>) {
        self.say(ctx, text.into(), 3500);
        self.warning = false;
    }

    /// A message that stays a while longer, in the warning colour.
    fn warn(&mut self, ctx: &Context<Self>, text: impl Into<String>) {
        self.say(ctx, text.into(), 8000);
        self.warning = true;
    }

    fn say(&mut self, ctx: &Context<Self>, text: String, ms: u32) {
        let link = ctx.link().clone();
        let timer = Timeout::new(ms, move || link.send_message(Msg::ClearNote));
        self.note = Some((text, timer));
    }

    fn open_gitlog(&mut self, ctx: &Context<Self>) {
        let repo = repo_of(FILES[self.vim.cur]);
        self.gitlog = Some((repo, 0));
        self.help = false;
        self.tree_focus = false;
        if matches!(self.logs.get(repo), None | Some(Log::Failed(_))) {
            self.logs.insert(repo, Log::Loading);
            let link = ctx.link().clone();
            yew::platform::spawn_local(async move {
                let log = fetch_log(repo).await;
                link.send_message(Msg::GitLoaded(repo, log));
            });
        }
    }

    fn gitlog_commits(&self) -> &[Commit] {
        match self.gitlog.and_then(|(repo, _)| self.logs.get(repo)) {
            Some(Log::Done(commits)) => commits,
            _ => &[],
        }
    }

    /// Keys in git log's popup.
    fn gitlog_key(&mut self, key: &str) {
        let n = self.gitlog_commits().len();
        let Some((repo, sel)) = self.gitlog else {
            return;
        };
        let sel = match key {
            "j" | "ArrowDown" => (sel + 1).min(n.saturating_sub(1)),
            "k" | "ArrowUp" => sel.saturating_sub(1),
            "g" | "Home" => 0,
            "G" | "End" => n.saturating_sub(1),
            "Enter" | "o" => {
                if let Some(c) = self.gitlog_commits().get(sel) {
                    follow(&c.url);
                }
                sel
            }
            "q" | "Escape" => {
                self.gitlog = None;
                return;
            }
            _ => sel,
        };
        self.gitlog = Some((repo, sel));
    }

    /// `:restart`: the file back as the site has it, forgetting what `:w` kept.
    fn restart(&mut self, ctx: &Context<Self>) {
        let (i, file) = (self.vim.cur, FILES[self.vim.cur]);
        unstore(&saved_key(file, self.lang));
        self.vim.restore(i, text(file, self.lang));
        self.moved = true;
        self.note(ctx, format!("\"{file}\" is back to the original"));
    }

    fn set_theme(&mut self, i: usize) {
        self.theme = i;
        // data-theming crossfades the colours, just for the switch
        let _ = root().set_attribute("data-theming", "");
        let _ = root().set_attribute("data-theme", THEMES[i]);
        Timeout::new(700, || {
            let _ = root().remove_attribute("data-theming");
        })
        .forget();
    }

    /// Swap every buffer for its other language. Edits go with the old text.
    fn set_lang(&mut self, lang: Lang) {
        let (tabs, cur) = (self.vim.tabs.clone(), self.vim.cur);
        self.lang = lang;
        self.checked = None;
        self.vim = load(lang);
        self.vim.tabs = tabs;
        self.vim.cur = cur;
        store("lang", lang.code());
        let _ = root().set_attribute("lang", lang.code());
    }

    /// The first and last lines on screen, at least partly.
    fn visible(&self) -> Option<(usize, usize)> {
        let scroller = self.scroller.cast::<Element>()?;
        let lines = scroller.query_selector_all(".line").ok()?;
        let view = scroller.get_bounding_client_rect();
        let shown = |i: &usize| {
            lines
                .item(*i as u32)
                .and_then(|l| l.dyn_into::<Element>().ok())
                .map(|l| l.get_bounding_client_rect())
                .is_some_and(|r| r.bottom() > view.top() + 1.0 && r.top() < view.bottom() - 1.0)
        };
        let all = 0..self.vim.buf().lines.len();
        Some((all.clone().find(shown)?, all.rev().find(shown)?))
    }

    /// Lines that fit on screen, for C-d and C-f: the `~` rows are one row each.
    fn page(&self) -> Option<usize> {
        let scroller = self.scroller.cast::<Element>()?;
        let eob = scroller.query_selector(".eob").ok()??;
        let row = eob.get_bounding_client_rect().height() / 80.0;
        (row > 0.0).then(|| (scroller.client_height() as f64 / row) as usize)
    }

    /// If the cursor was left behind by the scroll wheel, bring it to the nearest line in
    /// view, as vim does.
    fn catch_up(&mut self) {
        let (line, col) = (self.vim.buf().line, self.vim.buf().col);
        if let Some((first, last)) = self.visible()
            && !(first..=last).contains(&line)
        {
            self.vim.go(line.clamp(first, last), col);
        }
    }

    fn open_cmd(&mut self, search: Option<bool>) {
        self.cmd = Some((String::new(), None));
        self.searching = search;
    }

    fn close_cmd(&mut self) {
        self.cmd = None;
        self.searching = None;
    }

    /// What to highlight as a search: what's being typed in the search box, or the last
    /// search, until Escape.
    fn hl_pattern(&self) -> Option<&str> {
        match (&self.cmd, self.searching) {
            (Some((typed, _)), Some(_)) if !typed.is_empty() => Some(typed),
            _ if self.vim.hlsearch => self.vim.search.as_ref().map(|(p, _)| p.as_str()),
            _ => None,
        }
    }

    /// flash's matches on screen, and the labels for them, nearest the cursor first. A
    /// label is never a letter that could carry on the pattern.
    fn flash_targets(&self, f: &Flash) -> (Vec<vim::Pos>, Vec<(vim::Pos, char)>) {
        let buf = self.vim.buf();
        if f.pattern.is_empty() {
            return (vec![], vec![]);
        }
        let n = f.pattern.chars().count();
        let last = f.last.min(buf.lines.len() - 1);
        let mut found: Vec<vim::Pos> = (f.first..=last)
            .flat_map(|l| {
                picker::matches(&f.pattern, &buf.lines[l])
                    .into_iter()
                    .map(move |c| (l, c))
            })
            .collect();
        let next: Vec<char> = found
            .iter()
            .filter_map(|&(l, c)| buf.lines[l].chars().nth(c + n))
            .flat_map(char::to_lowercase)
            .collect();
        found.sort_by_key(|&(l, c)| (l.abs_diff(buf.line), c.abs_diff(buf.col)));
        let labels = LABELS.chars().filter(|c| !next.contains(c));
        let labelled = found.iter().copied().zip(labels).collect();
        (found, labelled)
    }

    fn flash_key(&mut self, key: &str) {
        let Some(f) = &self.flash else {
            return;
        };
        let (_, labels) = self.flash_targets(f);
        let jump = |labels: &[(vim::Pos, char)], c: char| {
            labels.iter().find(|(_, l)| *l == c).map(|(p, _)| *p)
        };
        match key {
            "Escape" => self.flash = None,
            "Backspace" => {
                if let Some(f) = &mut self.flash
                    && f.pattern.pop().is_none()
                {
                    self.flash = None;
                }
            }
            "Enter" => {
                if let Some(&((l, c), _)) = labels.first() {
                    self.vim.go(l, c);
                }
                self.flash = None;
            }
            k if k.chars().count() == 1 => {
                let c = k.chars().next().unwrap_or(' ');
                if let Some((l, col)) = jump(&labels, c) {
                    self.vim.go(l, col);
                    self.flash = None;
                    return;
                }
                if let Some(f) = &mut self.flash {
                    f.pattern.push(c);
                }
                // nothing left to jump to: done, like flash
                if let Some(f) = &self.flash
                    && self.flash_targets(f).0.is_empty()
                {
                    self.flash = None;
                }
            }
            _ => {}
        }
    }

    fn act(&mut self, ctx: &Context<Self>, action: Action) {
        match action {
            Action::Follow(href) => follow(&href),
            Action::Theme(by) => {
                let n = THEMES.len() as isize;
                self.set_theme((self.theme as isize + by).rem_euclid(n) as usize);
                self.note(ctx, format!(":colorscheme {}", THEMES[self.theme]));
            }
            Action::Cmdline => self.open_cmd(None),
            Action::Search(forward) => self.open_cmd(Some(forward)),
            Action::Flash => {
                let last = self.vim.buf().lines.len() - 1;
                let (first, last) = self.visible().unwrap_or((0, last));
                self.flash = Some(Flash {
                    pattern: String::new(),
                    first,
                    last,
                });
            }
            Action::Scroll(at) => self.align = Some(at),
            Action::Yank(text) => {
                let _ = window().navigator().clipboard().write_text(&text);
                let n = text.lines().count();
                if n > 2 {
                    self.note(ctx, format!("{n} lines yanked"));
                }
            }
            Action::Note(text) => self.note(ctx, text),
        }
    }

    /// `:w`: keep buffer `i` as it is now, in this browser. Written back to the site's own
    /// text, it stops being kept.
    fn write(&mut self, ctx: &Context<Self>, i: usize) {
        let file = FILES[i];
        let original = text(file, self.lang);
        let now = self.vim.write(i);
        let key = saved_key(file, self.lang);
        if now == original.trim_end_matches('\n') {
            unstore(&key);
        } else {
            store(&key, &format!("{}\n{now}", fingerprint(original)));
        }
        let lines = now.lines().count();
        let bytes = now.len() + 1;
        self.note(ctx, format!("\"{file}\" {lines}L, {bytes}B written"));
    }

    /// Close buffer `i`'s tab, unless it has changes and `force` isn't set.
    fn close_tab(&mut self, ctx: &Context<Self>, i: usize, force: bool) {
        if !force && self.vim.bufs[i].modified() {
            let n = i + 1;
            self.note(
                ctx,
                format!("E89: No write since last change for buffer {n} (add ! to override)"),
            );
            return;
        }
        let showing = self.vim.cur;
        let now = self.vim.close(i);
        if i == showing {
            // replaced, not pushed: going back shouldn't reopen what was just closed
            let _ = window().location().replace(&format!("#{}", FILES[now]));
            self.moved = true;
        }
    }

    /// Close every tab but this one, keeping any with changes (`<space>bo`).
    fn close_others(&mut self, ctx: &Context<Self>) {
        let others: Vec<usize> = self
            .vim
            .tabs
            .iter()
            .copied()
            .filter(|&t| t != self.vim.cur)
            .collect();
        let (kept, closing): (Vec<usize>, Vec<usize>) = others
            .into_iter()
            .partition(|&t| self.vim.bufs[t].modified());
        for t in closing {
            self.vim.close(t);
        }
        if !kept.is_empty() {
            self.note(
                ctx,
                format!("{} buffer(s) with changes kept open", kept.len()),
            );
        }
    }

    /// The explorer's rows: (depth, node).
    fn rows(&self) -> Vec<(usize, Node)> {
        let top = (0..FILES.len()).filter(|&i| !FILES[i].contains('/'));
        let mut rows: Vec<(usize, Node)> = top.map(|i| (0, Node::File(i))).collect();
        for dir in DIRS {
            rows.push((0, Node::Dir(dir)));
            if self.folds.contains(dir) {
                rows.extend(children(dir).map(|i| (1, Node::File(i))));
            }
        }
        rows
    }

    fn toggle_tree(&mut self) {
        if self.tree {
            self.tree = false;
            self.tree_focus = false;
            return;
        }
        // open where the current file is, its folder expanded
        let file = FILES[self.vim.cur];
        if let Some((dir, _)) = file.split_once('/')
            && let Some(dir) = DIRS.iter().find(|d| **d == dir)
            && !self.folds.contains(dir)
        {
            self.folds.push(dir);
        }
        let here = Node::File(self.vim.cur);
        self.tree_cur = self
            .rows()
            .iter()
            .position(|(_, n)| *n == here)
            .unwrap_or(0);
        self.tree = true;
        self.tree_focus = true;
    }

    /// Enter on a row: a folder opens or closes, a file opens.
    fn tree_open(&mut self, row: usize) {
        match self.rows().get(row).map(|(_, n)| *n) {
            Some(Node::Dir(dir)) => {
                match self.folds.iter().position(|d| *d == dir) {
                    Some(i) => {
                        self.folds.remove(i);
                    }
                    None => self.folds.push(dir),
                }
                self.tree_cur = row;
            }
            Some(Node::File(i)) => {
                follow(&format!("#{}", FILES[i]));
                self.tree_cur = row;
                self.tree_focus = false;
                if is_narrow() {
                    self.tree = false;
                }
            }
            None => {}
        }
    }

    /// A key while the explorer has the focus, neo-tree's keys.
    fn tree_key(&mut self, key: &str) {
        let rows = self.rows();
        let last = rows.len() - 1;
        let cur = self.tree_cur.min(last);
        match key {
            "j" | "ArrowDown" => self.tree_cur = (cur + 1).min(last),
            "k" | "ArrowUp" => self.tree_cur = cur.saturating_sub(1),
            "g" | "Home" => self.tree_cur = 0,
            "G" | "End" => self.tree_cur = last,
            "Enter" | "o" | "l" | "ArrowRight" => self.tree_open(cur),
            // close the folder, or go up to it
            "h" | "ArrowLeft" => match rows[cur] {
                (_, Node::Dir(dir)) if self.folds.contains(&dir) => self.tree_open(cur),
                (1, _) => {
                    let up = rows[..cur].iter().rposition(|(d, _)| *d == 0);
                    self.tree_cur = up.unwrap_or(0);
                }
                _ => {}
            },
            "q" => self.toggle_tree(),
            "Escape" => self.tree_focus = false,
            ":" => self.cmd = Some((String::new(), None)),
            "?" => self.help = true,
            _ => {}
        }
    }

    fn open_picker(&mut self, kind: Find) {
        self.picker = Some(Picker {
            kind,
            query: String::new(),
            sel: 0,
        });
        self.tree_focus = false;
        self.help = false;
    }

    /// The picker's results, best first: file paths matched fuzzily, or every line holding
    /// what's typed.
    fn hits(&self, p: &Picker) -> Vec<Hit> {
        if p.kind == Find::Buffers {
            // like :ls, the buffer's number, %a for the one showing, + for changes
            let mut hits: Vec<(i32, Hit)> = self
                .vim
                .tabs
                .iter()
                .filter_map(|&i| {
                    let buf = &self.vim.bufs[i];
                    let flag = if i == self.vim.cur { "%a" } else { "  " };
                    let plus = if buf.modified() { "+" } else { " " };
                    let head = format!("{:>2} {flag}{plus} ", i + 1);
                    let (score, marks) = picker::fuzzy(&p.query, FILES[i])?;
                    let skip = head.chars().count();
                    let label = format!("{head}{}:{}", FILES[i], buf.line + 1);
                    let marks = marks.into_iter().map(|m| m + skip).collect();
                    let (line, col) = (buf.line, buf.col);
                    Some((
                        score,
                        Hit {
                            file: i,
                            line,
                            col,
                            label,
                            marks,
                        },
                    ))
                })
                .collect();
            hits.sort_by(|a, b| b.0.cmp(&a.0));
            return hits.into_iter().map(|(_, h)| h).collect();
        }
        if p.kind == Find::Files {
            let mut hits: Vec<(i32, Hit)> = (0..FILES.len())
                .filter_map(|i| {
                    let (score, marks) = picker::fuzzy(&p.query, FILES[i])?;
                    let label = FILES[i].to_string();
                    Some((
                        score,
                        Hit {
                            file: i,
                            line: 0,
                            col: 0,
                            label,
                            marks,
                        },
                    ))
                })
                .collect();
            // stable, so with nothing typed they stay in the explorer's order
            hits.sort_by(|a, b| b.0.cmp(&a.0));
            return hits.into_iter().map(|(_, h)| h).collect();
        }
        if p.query.is_empty() {
            return vec![];
        }
        let n = p.query.chars().count();
        let mut hits = vec![];
        for (file, buf) in self.vim.bufs.iter().enumerate() {
            for (line, text) in buf.lines.iter().enumerate() {
                let Some(col) = picker::find(&p.query, text) else {
                    continue;
                };
                let head = format!("{}:{}:{}: ", base(FILES[file]), line + 1, col + 1);
                let at = head.chars().count() + col;
                let label = format!("{head}{}", text.trim_end());
                hits.push(Hit {
                    file,
                    line,
                    col,
                    label,
                    marks: (at..at + n).collect(),
                });
            }
        }
        hits.truncate(200);
        hits
    }

    fn pick_open(&mut self, i: Option<usize>) {
        let Some(p) = self.picker.take() else {
            return;
        };
        let Some(hit) = self.hits(&p).into_iter().nth(i.unwrap_or(p.sel)) else {
            return;
        };
        self.vim.open(hit.file);
        if p.kind == Find::Grep {
            self.vim.go(hit.line, hit.col);
        }
        self.moved = true;
        if is_narrow() {
            self.tree = false;
        }
        let hash = format!("#{}", FILES[hit.file]);
        if window().location().hash().ok().as_deref() != Some(hash.as_str()) {
            let _ = window().location().set_hash(&hash);
        }
    }

    /// Completions for a half-typed command. Ones that take an argument end in a space or
    /// an `=`, and their arguments only show once you've got that far.
    fn complete(&self, typed: &str) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut add = |cmd: &str, args: &[&str]| {
            if cmd.starts_with(typed) && cmd != typed {
                out.push(cmd.to_string());
            }
            if typed.starts_with(cmd) {
                let full = args.iter().map(|a| format!("{cmd}{a}"));
                out.extend(full.filter(|c| c.starts_with(typed) && c != typed));
            }
        };
        add("colorscheme ", THEMES);
        add("bdelete", &[]);
        add("edit ", FILES);
        add("help", &[]);
        add("quit", &[]);
        add("restart", &[]);
        add("qall", &[]);
        add("language ", &["english", "spanish"]);
        add("set spelllang=", &["en", "es"]);
        add("Git ", &["log"]);
        add("Neotree", &[]);
        add("nohlsearch", &[]);
        add("Telescope ", &["buffers", "find_files", "live_grep"]);
        add("write", &[]);
        out
    }

    fn run(&mut self, ctx: &Context<Self>, line: &str) {
        let line = line.trim().trim_start_matches(':');
        let (cmd, arg) = line.split_once([' ', '=']).unwrap_or((line, ""));
        let arg = arg.trim();
        if let Ok(n) = cmd.parse::<usize>() {
            self.vim.go(n.saturating_sub(1), 0);
            self.moved = true;
            return;
        }
        match cmd {
            "" => {}
            "h" | "help" => self.help = true,
            "e!" | "edit!" => {
                self.vim.revert();
                self.moved = true;
            }
            "e" | "edit" | "b" | "buffer" => {
                match FILES.iter().find(|f| **f == arg || base(f) == arg) {
                    Some(file) => follow(&format!("#{file}")),
                    None => self.note(ctx, format!("E484: Can't open file {arg}")),
                }
            }
            "bd" | "bdelete" | "bd!" | "bdelete!" => {
                let file = FILES.iter().position(|f| *f == arg || base(f) == arg);
                match (arg.is_empty(), file) {
                    (true, _) => self.close_tab(ctx, self.vim.cur, cmd.ends_with('!')),
                    (_, Some(i)) if self.vim.tabs.contains(&i) => {
                        self.close_tab(ctx, i, cmd.ends_with('!'))
                    }
                    _ => self.note(ctx, format!("E94: No matching buffer for {arg}")),
                }
            }
            "colo" | "colorscheme" if arg.is_empty() => self.note(ctx, THEMES[self.theme]),
            "colo" | "colorscheme" => match THEMES.iter().position(|t| *t == arg) {
                Some(i) => self.set_theme(i),
                None => self.note(ctx, format!("E185: Cannot find color scheme '{arg}'")),
            },
            "lan" | "lang" | "language" => match arg.to_lowercase().as_str() {
                "" => self.note(ctx, self.lang.t("english", "spanish")),
                "english" | "en" => self.set_lang(Lang::En),
                "spanish" | "español" | "espanol" | "es" => self.set_lang(Lang::Es),
                _ => self.note(ctx, format!("E197: Cannot set language to \"{arg}\"")),
            },
            "set" => match arg {
                "spelllang=en" => self.set_lang(Lang::En),
                "spelllang=es" => self.set_lang(Lang::Es),
                _ => self.note(ctx, format!("E474: Invalid argument: {arg}")),
            },
            "Neotree" => self.toggle_tree(),
            "Git" | "G" if matches!(arg, "log" | "") => self.open_gitlog(ctx),
            "Gclog" | "Gllog" => self.open_gitlog(ctx),
            "restart" | "restart!" | "refresh" | "refresh!" => self.restart(ctx),
            "noh" | "nohlsearch" => self.vim.hlsearch = false,
            "Telescope" => match arg {
                "find_files" | "" => self.open_picker(Find::Files),
                "live_grep" => self.open_picker(Find::Grep),
                "buffers" => self.open_picker(Find::Buffers),
                _ => self.note(ctx, format!("[telescope] not a valid picker: {arg}")),
            },
            "w" | "write" | "w!" | "write!" | "up" | "update" => self.write(ctx, self.vim.cur),
            "wa" | "wall" => {
                for t in self.vim.tabs.clone() {
                    self.write(ctx, t);
                }
            }
            "wq" | "x" | "wq!" | "x!" | "xit" | "exit" => {
                self.write(ctx, self.vim.cur);
                self.close_tab(ctx, self.vim.cur, true);
            }
            // there's no quitting a web page, so :q closes the tab, and :qa all of them
            "q" | "quit" | "clo" | "close" if self.vim.buf().modified() => {
                self.note(ctx, "E37: No write since last change (add ! to override)")
            }
            "q" | "quit" | "clo" | "close" | "q!" | "quit!" | "clo!" | "close!" => {
                self.close_tab(ctx, self.vim.cur, true)
            }
            "qa" | "qall" | "qa!" | "qall!" => {
                let force = cmd.ends_with('!');
                let changed = self.vim.tabs.iter().find(|&&t| self.vim.bufs[t].modified());
                if let Some(&t) = changed.filter(|_| !force) {
                    let name = FILES[t];
                    self.note(
                        ctx,
                        format!("E162: No write since last change for buffer \"{name}\""),
                    );
                } else {
                    for t in self.vim.tabs.clone() {
                        self.vim.close(t);
                    }
                    let _ = window()
                        .location()
                        .replace(&format!("#{}", FILES[self.vim.cur]));
                    self.moved = true;
                }
            }
            _ => self.note(ctx, format!("E492: Not an editor command: {line}")),
        }
    }
}

impl Component for App {
    type Message = Msg;
    type Properties = ();

    fn create(ctx: &Context<Self>) -> Self {
        let lang = match stored("lang").as_deref() {
            Some("es") => Lang::Es,
            _ => Lang::En,
        };
        let _ = root().set_attribute("lang", lang.code());
        let theme = 0;
        let mut vim = load(lang);
        // the tabs open last time, or the README with the guide beside it; then the file
        // the link asks for, or else the one that was showing
        let mut tabs: Vec<usize> = vec![];
        for path in stored("tabs").unwrap_or_default().split(',') {
            if let Some(i) = FILES.iter().position(|f| *f == path)
                && !tabs.contains(&i)
            {
                tabs.push(i);
            }
        }
        vim.tabs = if tabs.is_empty() { vec![0, 1] } else { tabs };
        let last = stored("file").and_then(|p| FILES.iter().position(|f| *f == p));
        vim.open(hashed_file().or(last).unwrap_or(vim.tabs[0]));

        let link = ctx.link().clone();
        let options = EventListenerOptions::enable_prevent_default();
        let on_key = EventListener::new_with_options(&window(), "keydown", options, move |e| {
            let Some(e) = e.dyn_ref::<KeyboardEvent>() else {
                return;
            };
            let key = e.key();
            let on = |selector: &str| {
                e.target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .is_some_and(|t| t.matches(selector).unwrap_or(false))
            };
            // the textarea and the `:` box read their own keys, and enter and space still
            // work whatever link or button has focus
            if on("input, textarea") || e.meta_key() || e.alt_key() {
                return;
            }
            if e.ctrl_key() {
                if matches!(key.as_str(), "d" | "u" | "f" | "b" | "r") {
                    e.prevent_default();
                    link.send_message(Msg::Key(format!("C-{key}")));
                }
                return;
            }
            if matches!(key.as_str(), "Enter" | " ") && on("a, button") {
                return;
            }
            if vim::handles(&key) {
                e.prevent_default();
                link.send_message(Msg::Key(key));
            }
        });
        let on_hash = {
            let link = ctx.link().clone();
            EventListener::new(&window(), "hashchange", move |_| {
                link.send_message(Msg::Route)
            })
        };
        let link = ctx.link().clone();
        App {
            vim,
            theme,
            lang,
            cmd: None,
            help: false,
            leader: None,
            tree: false,
            tree_focus: false,
            tree_cur: 0,
            folds: vec!["projects"],
            picker: None,
            finder: NodeRef::default(),
            preview: NodeRef::default(),
            previewed: None,
            searching: None,
            gitlog: None,
            logs: Default::default(),
            flash: None,
            align: None,
            note: None,
            warning: false,
            checked: None,
            minute: ist(),
            moved: false,
            scroller: NodeRef::default(),
            keyboard: NodeRef::default(),
            cmdline: NodeRef::default(),
            composed: None,
            _listeners: [on_key, on_hash],
            _clock: Interval::new(1000, move || link.send_message(Msg::Tick)),
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Msg) -> bool {
        match msg {
            Msg::Key(key) => {
                // any key puts the help away; these two do nothing else
                let helping = std::mem::take(&mut self.help);
                if self.cmd.is_some() || self.picker.is_some() {
                    if key == "Escape" {
                        self.close_cmd();
                        self.picker = None;
                    }
                    return true;
                }
                if self.gitlog.is_some() {
                    self.gitlog_key(&key);
                    return true;
                }
                if helping && key == "Escape" {
                    return true;
                }
                if self.flash.is_some() {
                    self.flash_key(&key);
                    self.moved = true;
                    return true;
                }
                // <space> is the leader, as in lazyvim
                if let Some(keys) = self.leader.take() {
                    match (keys.as_str(), key.as_str()) {
                        ("", "e") => self.toggle_tree(),
                        ("", "b") => self.leader = Some("b".into()),
                        ("", "f") => self.leader = Some("f".into()),
                        ("", " ") | ("f", "f") => self.open_picker(Find::Files),
                        ("", "/") | ("f", "g") => self.open_picker(Find::Grep),
                        ("", ",") | ("f", "b") => self.open_picker(Find::Buffers),
                        ("", "?") => self.help = true,
                        ("b", "d") => self.close_tab(ctx, self.vim.cur, false),
                        ("b", "o") => self.close_others(ctx),
                        ("", "g") => self.leader = Some("g".into()),
                        ("g", "l") => self.open_gitlog(ctx),
                        _ => {}
                    }
                    return true;
                }
                if key == " " && (self.vim.idle() || self.tree_focus) {
                    self.leader = Some(String::new());
                    return true;
                }
                if self.tree_focus {
                    self.tree_key(&key);
                    return true;
                }
                self.catch_up();
                if let Some(page) = self.page() {
                    self.vim.page = page.max(2);
                }
                self.moved = true;
                if let Some(action) = self.vim.key(&key) {
                    self.act(ctx, action);
                }
                if self.vim.mode == Mode::Insert {
                    self.focus_keyboard();
                }
            }
            Msg::Arrow(key) => {
                self.vim.arrow(&key, 1);
                self.moved = true;
            }
            Msg::Typed => {
                let Some(input) = self.keyboard.cast::<HtmlTextAreaElement>() else {
                    return false;
                };
                let value = input.value();
                input.set_value(SENTINEL);
                if self.vim.mode != Mode::Insert {
                    return false;
                }
                match value.strip_prefix(SENTINEL) {
                    Some(text) => self.vim.type_text(text),
                    None => {
                        self.vim.backspace();
                        self.vim.type_text(&value);
                    }
                }
                self.moved = true;
            }
            Msg::Insert => self.vim.insert(),
            Msg::Normal => {
                self.vim.normal();
                if let Some(input) = self.keyboard.cast::<HtmlElement>() {
                    let _ = input.blur();
                }
            }
            Msg::Click(line, col) => {
                self.vim.go(line, col);
                self.tree_focus = false;
            }
            Msg::CloseTab(i) => self.close_tab(ctx, i, false),
            Msg::PickQuery(query) => {
                if let Some(p) = &mut self.picker {
                    p.query = query;
                    p.sel = 0;
                }
            }
            Msg::PickMove(by) => {
                let Some(p) = &self.picker else {
                    return false;
                };
                let n = self.hits(p).len().max(1) as isize;
                let sel = (p.sel as isize + by).rem_euclid(n) as usize;
                if let Some(p) = &mut self.picker {
                    p.sel = sel;
                }
            }
            Msg::PickOpen(i) => self.pick_open(i),
            Msg::GitLog => self.open_gitlog(ctx),
            Msg::GitLoaded(repo, log) => {
                let log = match log {
                    Ok(commits) => Log::Done(commits),
                    Err(e) => Log::Failed(e),
                };
                self.logs.insert(repo, log);
            }
            Msg::GitOpen(i) => {
                if let Some(c) = self.gitlog_commits().get(i) {
                    follow(&c.url);
                }
                if let Some((repo, _)) = self.gitlog {
                    self.gitlog = Some((repo, i));
                }
            }
            Msg::PickScroll(by) => {
                if let Some(el) = self.preview.cast::<Element>() {
                    let half = el.client_height() / 2;
                    el.set_scroll_top(el.scroll_top() + by * half);
                }
                return false;
            }
            Msg::TreeClick(row) => {
                self.tree_focus = true;
                self.tree_open(row);
            }
            Msg::Route => {
                self.vim.open(routed_file());
                if let Some(scroller) = self.scroller.cast::<Element>() {
                    scroller.set_scroll_top(0);
                }
                self.moved = true;
            }
            Msg::Theme(by) => self.act(ctx, Action::Theme(by)),
            Msg::Lang => self.set_lang(self.lang.other()),
            Msg::Cmd(text) => {
                if self.cmd.is_none() {
                    self.searching = None;
                }
                self.cmd = Some((text, None));
            }
            Msg::CmdKey(key) => {
                let Some((typed, sel)) = self.cmd.clone() else {
                    return false;
                };
                let items = self.complete(&typed);
                match key.as_str() {
                    "Enter" if self.searching.is_some() => {
                        let forward = self.searching.unwrap_or(true);
                        self.close_cmd();
                        self.moved = true;
                        if let Some(Action::Note(text)) = self.vim.search(&typed, forward) {
                            self.note(ctx, text);
                        }
                    }
                    "Enter" => {
                        let line = sel.and_then(|i| items.get(i).cloned()).unwrap_or(typed);
                        return Component::update(self, ctx, Msg::CmdPick(line));
                    }
                    // like vim, backspacing past the start leaves the command line
                    "Backspace" if typed.is_empty() => self.close_cmd(),
                    "Next" | "Prev" if !items.is_empty() => {
                        let n = items.len();
                        let sel = match (key.as_str(), sel) {
                            ("Next", None) => 0,
                            ("Next", Some(i)) => (i + 1) % n,
                            (_, None) => n - 1,
                            (_, Some(i)) => (i + n - 1) % n,
                        };
                        self.cmd = Some((typed, Some(sel)));
                    }
                    _ => return false,
                }
            }
            Msg::CmdPick(line) => {
                let unfinished = line.ends_with([' ', '=']) && !self.complete(&line).is_empty();
                if unfinished {
                    self.cmd = Some((line, None));
                } else {
                    self.cmd = None;
                    self.run(ctx, &line);
                }
            }
            Msg::Close => {
                self.gitlog = None;
                self.close_cmd();
                self.picker = None;
                self.help = false;
                self.leader = None;
            }
            Msg::ClearNote => self.note = None,
            Msg::Opened(i) => {
                if written(FILES[i], self.lang).is_some() {
                    let l = self.lang;
                    self.warn(
                        ctx,
                        l.t(
                            "this file has been changed. run :restart to go back to the original file",
                            "este archivo ha cambiado. ejecuta :restart para volver al original",
                        ),
                    );
                }
            }
            Msg::Tick => {
                let now = ist();
                return std::mem::replace(&mut self.minute, now) != now;
            }
        }
        true
    }

    fn rendered(&mut self, ctx: &Context<Self>, first: bool) {
        if self.checked != Some(self.vim.cur) {
            self.checked = Some(self.vim.cur);
            ctx.link().send_message(Msg::Opened(self.vim.cur));
        }
        // the tab showing, scrolled into the tabline if there are more than fit
        if let Some(doc) = window().document()
            && let Ok(Some(tab)) = doc.query_selector(".tab.on")
            && let Some(tabs) = tab.parent_element()
        {
            let (t, bar) = (
                tab.get_bounding_client_rect(),
                tabs.get_bounding_client_rect(),
            );
            if t.left() < bar.left() || t.right() > bar.right() {
                let middle = (t.left() + t.right() - bar.left() - bar.right()) / 2.0;
                tabs.set_scroll_left(tabs.scroll_left() + middle as i32);
            }
        }
        // git log's picked commit, kept in view
        if self.gitlog.is_some()
            && let Some(doc) = window().document()
            && let Ok(Some(row)) = doc.query_selector(".commits .on")
        {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
            row.scroll_into_view_with_scroll_into_view_options(&options);
        }
        // remember the tabs, for the next visit
        let tabs: Vec<&str> = self.vim.tabs.iter().map(|&t| FILES[t]).collect();
        let tabs = tabs.join(",");
        if stored("tabs").as_deref() != Some(&tabs) {
            store("tabs", &tabs);
        }
        if stored("file").as_deref() != Some(FILES[self.vim.cur]) {
            store("file", FILES[self.vim.cur]);
        }
        if first && let Some(input) = self.keyboard.cast::<HtmlElement>() {
            let link = ctx.link().clone();
            let typed = move |_: &Event| link.send_message(Msg::Typed);
            self.composed = Some(EventListener::new(&input, "compositionend", typed));
        }
        if std::mem::take(&mut self.moved)
            && let Some(scroller) = self.scroller.cast::<Element>()
            && let Ok(Some(line)) = scroller.query_selector(".line.cur")
        {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
            line.scroll_into_view_with_scroll_into_view_options(&options);
        }
        if let Some(at) = self.align.take()
            && let Some(scroller) = self.scroller.cast::<Element>()
            && let Ok(Some(line)) = scroller.query_selector(".line.cur")
        {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(match at {
                "start" => web_sys::ScrollLogicalPosition::Start,
                "end" => web_sys::ScrollLogicalPosition::End,
                _ => web_sys::ScrollLogicalPosition::Center,
            });
            line.scroll_into_view_with_scroll_into_view_options(&options);
        }
        // a new file or line in the preview: start at the top, or with the line a third
        // of the way down
        let shown = self.picker.as_ref().and_then(|p| {
            let hits = self.hits(p);
            let hit = hits.get(p.sel.min(hits.len().saturating_sub(1)))?;
            Some((hit.file, if p.kind == Find::Files { 0 } else { hit.line }))
        });
        if shown != self.previewed {
            self.previewed = shown;
            if let Some(el) = self.preview.cast::<Element>() {
                let top = match el.query_selector(".pline.hit") {
                    Ok(Some(hit)) => {
                        let (a, b) = (
                            hit.get_bounding_client_rect(),
                            el.get_bounding_client_rect(),
                        );
                        (a.top() - b.top()) as i32 + el.scroll_top() - el.client_height() / 3
                    }
                    _ => 0,
                };
                el.set_scroll_top(top.max(0));
            }
        }
        if self.picker.is_some()
            && let Some(input) = self.finder.cast::<HtmlElement>()
        {
            let _ = input.focus();
            if let Some(doc) = window().document()
                && let Ok(Some(sel)) = doc.query_selector(".results .on")
            {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                sel.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }
        // on a phone the completions are there to tap, so leave the keyboard down
        if self.cmd.is_some()
            && !is_touch()
            && let Some(input) = self.cmdline.cast::<HtmlElement>()
        {
            let _ = input.focus();
        }
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let l = self.lang;
        html! {
            <>
                <div class="nvim">
                    { self.view_tabs(ctx) }
                    <div class="panes">
                        if self.tree {
                            { self.view_tree(ctx) }
                        }
                        { self.view_buffer(ctx) }
                    </div>
                    { self.view_status(ctx) }
                </div>
                { self.view_keyboard(ctx) }
                if let Some((typed, sel)) = &self.cmd {
                    { self.view_cmdline(ctx, typed, *sel) }
                }
                if self.help {
                    { self.view_help(ctx) }
                }
                if let Some(p) = &self.picker {
                    { self.view_picker(ctx, p) }
                }
                if let Some((repo, sel)) = self.gitlog {
                    { self.view_gitlog(ctx, repo, sel) }
                }
                if let Some(keys) = &self.leader {
                    { self.view_leader(ctx, keys) }
                }
                <div class="notes" role="status">
                    if let Some((text, _)) = &self.note {
                        <p class={classes!(
                            "float",
                            "note",
                            is_error(text).then_some("error"),
                            self.warning.then_some("warning"),
                        )}>{ text }</p>
                    }
                </div>
                <h1 class="sr-only">{ l.t("uttkarsh's website", "la web de uttkarsh") }</h1>
            </>
        }
    }
}

/// Vim's errors are all an E and a number.
fn is_error(note: &str) -> bool {
    note.strip_prefix('E')
        .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
}

// ── Views ───────────────────────────────────────────────────────

impl App {
    fn focus_keyboard(&self) {
        if let Some(input) = self.keyboard.cast::<HtmlElement>() {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = input.focus_with_options(&options);
        }
    }

    /// bufferline: a tab per open buffer, with ● in place of × while it has changes.
    fn view_tabs(&self, ctx: &Context<Self>) -> Html {
        let l = self.lang;
        html! {
            <header class="tabline">
                if self.tree {
                    <span class="offset">{ "Neo-tree" }</span>
                }
                <nav class="tabs">
                    { for self.vim.tabs.iter().map(|&i| {
                        let b = &self.vim.bufs[i];
                        let on = i == self.vim.cur;
                        let name = base(b.name);
                        html! {
                            <div class={classes!("tab", on.then_some("on"))}>
                                <span class="ind" aria-hidden="true">{ "▎" }</span>
                                <a href={format!("#{}", b.name)} aria-current={on.then_some("page")}>
                                    { name }
                                </a>
                                <button
                                    type="button"
                                    class={classes!("x", b.modified().then_some("mod"))}
                                    aria-label={format!("{} {name}", l.t("close", "cerrar"))}
                                    onclick={ctx.link().callback(move |_| Msg::CloseTab(i))}
                                >
                                    { if b.modified() { "●" } else { "×" } }
                                </button>
                            </div>
                        }
                    }) }
                </nav>
                <div class="hints">
                    <button
                        type="button"
                        class="hint"
                        aria-label={l.t("open the command line", "abrir la línea de comandos")}
                        onclick={ctx.link().callback(|_| Msg::Cmd(String::new()))}
                    >
                        <kbd>{ ":" }</kbd>
                        <span class="hint-words">{ l.t(" commands", " comandos") }</span>
                    </button>
                </div>
            </header>
        }
    }

    /// neo-tree, as set up in the dotfiles: ▸ ▾ for folders, no indent markers.
    fn view_tree(&self, ctx: &Context<Self>) -> Html {
        let rows = self.rows();
        let cur = self.tree_cur.min(rows.len() - 1);
        html! {
            <aside
                class={classes!("tree", self.tree_focus.then_some("focused"))}
                aria-label={self.lang.t("files", "archivos")}
            >
                <p class="tree-root">{ "~/uttkarzsh" }</p>
                <ul>
                    { for rows.into_iter().enumerate().map(|(r, (depth, node))| {
                        let indent = "  ".repeat(depth);
                        let onclick = ctx.link().callback(move |e: MouseEvent| {
                            e.prevent_default();
                            Msg::TreeClick(r)
                        });
                        let here = (r == cur).then_some("cur");
                        match node {
                            Node::Dir(dir) => {
                                let open = self.folds.contains(&dir) && children(dir).next().is_some();
                                html! {
                                    <li class={classes!("row", "dir", here)}>
                                        <button type="button" {onclick} aria-expanded={open.to_string()}>
                                            { indent }{ if open { "▾ " } else { "▸ " } }{ dir }
                                        </button>
                                    </li>
                                }
                            }
                            Node::File(i) => {
                                let active = (i == self.vim.cur).then_some("active");
                                html! {
                                    <li class={classes!("row", here, active)}>
                                        <a href={format!("#{}", FILES[i])} {onclick}>
                                            { indent }{ "  " }{ base(FILES[i]) }
                                        </a>
                                    </li>
                                }
                            }
                        }
                    }) }
                </ul>
            </aside>
        }
    }

    fn view_buffer(&self, ctx: &Context<Self>) -> Html {
        let buf = self.vim.buf();
        let onclick = ctx
            .link()
            .batch_callback(|e: MouseEvent| clicked(&e).map(|(line, col)| Msg::Click(line, col)));
        let search = self.hl_pattern();
        let search_len = search.map_or(0, |p| p.chars().count());
        let flash = self
            .flash
            .as_ref()
            .map(|f| (f.pattern.chars().count(), self.flash_targets(f)));
        let selection = self.vim.selection();
        html! {
            <main
                class={classes!("window", flash.is_some().then_some("flashing"))}
                ref={self.scroller.clone()}
                data-file={buf.name}
                {onclick}
            >
                { for buf.lines.iter().enumerate().map(|(i, line)| {
                    let here = i == buf.line;
                    let number = if here { i + 1 } else { i.abs_diff(buf.line) };
                    let level = syntax::heading(line);
                    let mut marks: Vec<(usize, usize, &'static str)> = vec![];
                    let mut labels: Vec<(usize, char)> = vec![];
                    if let Some(p) = search {
                        marks.extend(picker::matches(p, line).into_iter().map(|c| (c, c + search_len, "search")));
                    }
                    if let Some((n, (found, labelled))) = &flash {
                        marks.extend(found.iter().filter(|p| p.0 == i).map(|p| (p.1, p.1 + n, "flash-match")));
                        labels.extend(labelled.iter().filter(|(p, _)| p.0 == i).map(|(p, c)| (p.1 + n, *c)));
                    }
                    // visual mode's selection, over the rest; past the end of a line, it
                    // takes the newline too
                    let mut eol = false;
                    if let Some((a, b, whole)) = selection
                        && (a.0..=b.0).contains(&i)
                    {
                        let len = line.chars().count();
                        let from = if whole || i > a.0 { 0 } else { a.1 };
                        let to = if whole || i < b.0 { len } else { (b.1 + 1).min(len) };
                        marks.push((from, to, "selected"));
                        eol = whole || i < b.0;
                    }
                    let cursor = here.then_some(buf.col).filter(|_| !self.tree_focus);
                    html! {
                        <div class={classes!("line", here.then_some("cur"))} data-i={i.to_string()}>
                            <span class="nr" aria-hidden="true">{ number }</span>
                            <div
                                class="text"
                                style={format!("--indent: {}ch", syntax::indent(line))}
                                role={(level > 0).then_some("heading")}
                                aria-level={(level > 0).then(|| (level + 1).to_string())}
                            >
                                { self.view_line(line, cursor, &marks, &labels, eol) }
                            </div>
                        </div>
                    }
                }) }
                <div class="eob" aria-hidden="true">{ str::repeat("~\n", 80) }</div>
            </main>
        }
    }

    /// A highlighted line, with the cursor over the character at `cursor`, `marks` (search
    /// matches) behind characters, and flash's `labels` over them.
    fn view_line(
        &self,
        line: &str,
        cursor: Option<usize>,
        marks: &[(usize, usize, &'static str)],
        labels: &[(usize, char)],
        eol: bool,
    ) -> Html {
        fn flush(run: &mut String, mark: Option<&'static str>, parts: &mut Vec<Html>) {
            if run.is_empty() {
                return;
            }
            let text = std::mem::take(run);
            parts.push(match mark {
                Some(class) => html! { <span {class}>{ text }</span> },
                None => html! { { text } },
            });
        }
        let insert = self.vim.mode == Mode::Insert;
        let cell = |c: String| html! { <span class={classes!("cursor", insert.then_some("bar"))}>{ c }</span> };
        let label = |c: char| html! { <span class="flash-label">{ c }</span> };
        let mark_at = |i: usize| {
            marks
                .iter()
                .rev()
                .find(|(a, b, _)| (*a..*b).contains(&i))
                .map(|m| m.2)
        };
        let label_at = |i: usize| labels.iter().find(|(c, _)| *c == i).map(|l| l.1);
        let mut at = 0;
        let mut spans: Vec<Html> = vec![];
        for s in syntax::highlight(line) {
            let mut parts: Vec<Html> = vec![];
            let (mut run, mut run_mark) = (String::new(), None);
            for ch in s.text.chars() {
                let (mark, lab) = (mark_at(at), label_at(at));
                if lab.is_some() || cursor == Some(at) {
                    flush(&mut run, run_mark, &mut parts);
                    parts.push(lab.map_or_else(|| cell(ch.to_string()), label));
                } else {
                    if mark != run_mark {
                        flush(&mut run, run_mark, &mut parts);
                        run_mark = mark;
                    }
                    run.push(ch);
                }
                at += 1;
            }
            flush(&mut run, run_mark, &mut parts);
            let inner = html! { <>{ for parts }</> };
            spans.push(match s.href {
                Some(href) if href.starts_with("https:") => html! {
                    <a class={s.hl} {href} target="_blank" rel="noopener noreferrer">{ inner }</a>
                },
                Some(href) => html! { <a class={s.hl} {href}>{ inner }</a> },
                None => html! { <span class={s.hl}>{ inner }</span> },
            });
        }
        html! {
            <>
                { for spans }
                // past the last character: a label, an empty line, or appending
                if let Some(c) = label_at(at) {
                    { label(c) }
                } else if cursor.is_some_and(|c| c >= at) {
                    { cell(" ".into()) }
                } else if eol {
                    <span class="selected">{ " " }</span>
                }
            </>
        }
    }

    fn view_status(&self, ctx: &Context<Self>) -> Html {
        let l = self.lang;
        let buf = self.vim.buf();
        let mode = self.vim.mode;
        let toggle = {
            let keyboard = self.keyboard.clone();
            ctx.link().callback(move |_| {
                if mode != Mode::Normal {
                    return Msg::Normal;
                }
                // focused here, inside the tap, or ios won't bring its keyboard up
                if let Some(input) = keyboard.cast::<HtmlElement>() {
                    let _ = input.focus();
                }
                Msg::Insert
            })
        };
        let progress = match buf.line {
            0 => l.t("Top", "Arriba").to_string(),
            i if i + 1 == buf.lines.len() => l.t("Bot", "Abajo").to_string(),
            i => format!("{}%", (i + 1) * 100 / buf.lines.len()),
        };
        html! {
            <footer class="statusline">
                // keeping focus where it is, so pressing it in insert mode isn't a blur first
                <button
                    type="button"
                    class={classes!("mode", match mode {
                        Mode::Insert => Some("insert"),
                        Mode::Visual | Mode::VisualLine => Some("visual"),
                        Mode::Normal => None,
                    })}
                    onmousedown={|e: MouseEvent| e.prevent_default()}
                    onclick={toggle}
                >
                    { match mode {
                        Mode::Insert => l.t("INSERT", "INSERTAR"),
                        Mode::Visual => "VISUAL",
                        Mode::VisualLine => "V-LINE",
                        Mode::Normal => "NORMAL",
                    } }
                </button>
                if let Some((_, branch)) = BRANCHES.iter().find(|(f, _)| *f == buf.name).filter(|_| !self.tree_focus) {
                    <button
                        type="button"
                        class="branch"
                        title={l.t("git log (space g l)", "git log (space g l)")}
                        onclick={ctx.link().callback(|_| Msg::GitLog)}
                    >
                        // octicons' git-branch
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <path d="M9.5 3.25a2.25 2.25 0 1 1 3 2.122V6A2.5 2.5 0 0 1 10 8.5H6a1 1 0 0 0-1 1v1.128a2.251 2.251 0 1 1-1.5 0V5.372a2.25 2.25 0 1 1 1.5 0v1.836A2.493 2.493 0 0 1 6 7h4a1 1 0 0 0 1-1v-.628A2.25 2.25 0 0 1 9.5 3.25Zm-6 0a.75.75 0 1 0 1.5 0 .75.75 0 0 0-1.5 0Zm8.25-.75a.75.75 0 1 0 0 1.5.75.75 0 0 0 0-1.5ZM4.25 12a.75.75 0 1 0 0 1.5.75.75 0 0 0 0-1.5Z" />
                        </svg>
                        { *branch }
                    </button>
                }
                if self.tree_focus {
                    <span class="file">{ "neo-tree" }</span>
                } else {
                    <span class="file">{ buf.name }{ if buf.modified() { " [+]" } else { "" } }</span>
                }
                <span class="fill"></span>
                <button
                    type="button"
                    title={l.t("next theme (n)", "siguiente tema (n)")}
                    onclick={ctx.link().callback(|_| Msg::Theme(1))}
                >
                    { THEMES[self.theme] }
                </button>
                <button
                    type="button"
                    title={l.t("en español", "in english")}
                    onclick={ctx.link().callback(|_| Msg::Lang)}
                >
                    { l.code() }
                </button>
                <span class="wide ruler">{ format!("{progress} {:>3}:{:<2}", buf.line + 1, buf.col + 1) }</span>
                <span class="wide clock">{ format!("{:02}:{:02} ist", self.minute / 60, self.minute % 60) }</span>
            </footer>
        }
    }

    /// The textarea that insert mode types into, off screen. A real one, so dead keys,
    /// paste and phone keyboards all work.
    fn view_keyboard(&self, ctx: &Context<Self>) -> Html {
        let onkeydown = ctx.link().batch_callback(|e: KeyboardEvent| {
            let key = e.key();
            match key.as_str() {
                "Escape" => Some(Msg::Normal),
                k if k.starts_with("Arrow") => {
                    e.prevent_default();
                    Some(Msg::Arrow(key))
                }
                _ => None,
            }
        });
        html! {
            <textarea
                ref={self.keyboard.clone()}
                class="keyboard"
                tabindex="-1"
                aria-label={self.lang.t("insert mode", "modo inserción")}
                autocapitalize="off"
                autocomplete="off"
                spellcheck="false"
                {onkeydown}
                onfocus={|e: FocusEvent| {
                    if let Some(input) = e.target_dyn_into::<HtmlTextAreaElement>() {
                        input.set_value(SENTINEL);
                    }
                }}
                oninput={ctx.link().batch_callback(|e: InputEvent| {
                    (!e.is_composing()).then_some(Msg::Typed)
                })}
                onblur={ctx.link().callback(|_| Msg::Normal)}
            />
        }
    }

    fn view_cmdline(&self, ctx: &Context<Self>, typed: &str, sel: Option<usize>) -> Html {
        let searching = self.searching;
        let items = if searching.is_some() {
            vec![]
        } else {
            self.complete(typed)
        };
        let onkeydown = ctx.link().batch_callback(|e: KeyboardEvent| {
            let msg = match e.key().as_str() {
                "Escape" => Msg::Close,
                "Enter" => Msg::CmdKey("Enter".into()),
                "Tab" if e.shift_key() => Msg::CmdKey("Prev".into()),
                "Tab" | "ArrowDown" => Msg::CmdKey("Next".into()),
                "ArrowUp" => Msg::CmdKey("Prev".into()),
                // not prevented: it has text to delete, unless there's none
                "Backspace" => return Some(Msg::CmdKey("Backspace".into())),
                _ => return None,
            };
            e.prevent_default();
            Some(msg)
        });
        html! {
            <div class="backdrop" onclick={ctx.link().callback(|_| Msg::Close)}>
                <div class="cmdline" onclick={|e: MouseEvent| e.stop_propagation()}>
                    <label class="float cmd-box">
                        <span class="float-title">{ if searching.is_some() { "search" } else { "karzsh" } }</span>
                        <span class="cmd-icon">{ match searching { Some(true) => "/", Some(false) => "?", None => ":" } }</span>
                        <input
                            ref={self.cmdline.clone()}
                            value={typed.to_string()}
                            aria-label={self.lang.t("command", "comando")}
                            autocapitalize="off"
                            autocomplete="off"
                            spellcheck="false"
                            {onkeydown}
                            oninput={ctx.link().batch_callback(|e: InputEvent| {
                                let input = e.target_dyn_into::<HtmlInputElement>()?;
                                Some(Msg::Cmd(input.value()))
                            })}
                        />
                    </label>
                    if !items.is_empty() {
                        <ul class="float menu">
                            { for items.into_iter().enumerate().map(|(i, item)| {
                                let label = item.clone();
                                let onclick = ctx.link().callback(move |_| Msg::CmdPick(item.clone()));
                                html! {
                                    <li>
                                        <button
                                            type="button"
                                            class={classes!((sel == Some(i)).then_some("on"))}
                                            {onclick}
                                        >
                                            { label }
                                        </button>
                                    </li>
                                }
                            }) }
                        </ul>
                    }
                </div>
            </div>
        }
    }

    fn view_help(&self, ctx: &Context<Self>) -> Html {
        let l = self.lang;
        let keys = [
            ("h j k l", l.t("move", "mover")),
            ("w b e W B E", l.t("by word", "por palabras")),
            ("{ } %", l.t("paragraph, bracket", "párrafo, paréntesis")),
            (
                "gg G C-d C-u",
                l.t("top, bottom, half page", "inicio, final, media página"),
            ),
            ("f t F T ; ,", l.t("to a character", "hasta un carácter")),
            ("/ ? n N * #", l.t("search", "buscar")),
            (
                "s",
                l.t("flash: jump anywhere", "flash: saltar a cualquier sitio"),
            ),
            ("enter", l.t("open link", "abrir enlace")),
            (
                "H L",
                l.t("previous, next tab", "pestaña anterior, siguiente"),
            ),
            ("i a o", l.t("insert mode", "modo inserción")),
            (
                "v V",
                l.t("visual mode, then d c y", "modo visual, luego d c y"),
            ),
            (
                "d c y + motion",
                l.t("delete, change, yank", "borrar, cambiar, copiar"),
            ),
            (
                "iw i( i\"",
                l.t(
                    "inside a word, ( ), quotes",
                    "dentro de palabra, ( ), comillas",
                ),
            ),
            (
                "x p J r ~",
                l.t(
                    "cut, paste, join, replace, case",
                    "cortar, pegar, unir, reemplazar, mayúsculas",
                ),
            ),
            ("u C-r", l.t("undo, redo", "deshacer, rehacer")),
            ("zz", l.t("center the line", "centrar la línea")),
            ("space e", l.t("file explorer", "explorador")),
            (
                "space ff fg fb",
                l.t("find file, text, buffer", "buscar archivo, texto, buffer"),
            ),
            ("space bd", l.t("close tab", "cerrar pestaña")),
            (
                "space gl",
                l.t(
                    "the repo's recent commits",
                    "los commits recientes del repo",
                ),
            ),
            (":", l.t("command line", "línea de comandos")),
            ("space ?", l.t("this", "esto")),
        ];
        html! {
            <dl class="float help" onclick={ctx.link().callback(|_| Msg::Close)}>
                { for keys.iter().map(|(key, what)| html! {
                    <div><dt>{ *key }</dt><dd>{ *what }</dd></div>
                }) }
            </dl>
        }
    }
}

impl App {
    /// which-key: what can follow the keys typed after <space>.
    fn view_leader(&self, ctx: &Context<Self>, keys: &str) -> Html {
        let l = self.lang;
        let next = match keys {
            "" => vec![
                ("space", l.t("find files", "buscar archivos")),
                (",", l.t("buffers", "buffers")),
                ("/", "grep"),
                ("?", l.t("keys", "teclas")),
                ("e", l.t("explorer", "explorador")),
                ("b", "+buffer"),
                ("f", l.t("+find", "+buscar")),
                ("g", "+git"),
            ],
            "g" => vec![("l", "git log")],
            "f" => vec![
                ("f", l.t("find files", "buscar archivos")),
                ("g", "grep"),
                ("b", l.t("buffers", "buffers")),
            ],
            _ => vec![
                ("d", l.t("delete buffer", "cerrar buffer")),
                ("o", l.t("delete other buffers", "cerrar los demás")),
            ],
        };
        html! {
            <dl class="float help" onclick={ctx.link().callback(|_| Msg::Close)}>
                <p class="wk-head">{ format!("<space>{keys}") }</p>
                { for next.into_iter().map(|(key, what)| html! {
                    <div><dt>{ key }</dt><dd>{ what }</dd></div>
                }) }
            </dl>
        }
    }
}

impl App {
    /// telescope, laid out as lazyvim has it: the prompt on top, results under it, and a
    /// preview on the right.
    fn view_picker(&self, ctx: &Context<Self>, p: &Picker) -> Html {
        let hits = self.hits(p);
        let sel = p.sel.min(hits.len().saturating_sub(1));
        let total = match p.kind {
            Find::Files => FILES.len(),
            Find::Buffers => self.vim.tabs.len(),
            Find::Grep => hits.len(),
        };
        let at_line = p.kind != Find::Files;
        let title = match p.kind {
            Find::Files => "Find Files",
            Find::Grep => "Live Grep",
            Find::Buffers => "Buffers",
        };
        let onkeydown = ctx.link().batch_callback(|e: KeyboardEvent| {
            let ctrl = e.ctrl_key();
            let msg = match e.key().as_str() {
                "Escape" => Msg::Close,
                "Enter" => Msg::PickOpen(None),
                "Tab" if e.shift_key() => Msg::PickMove(-1),
                "ArrowDown" | "Tab" => Msg::PickMove(1),
                "ArrowUp" => Msg::PickMove(-1),
                "n" | "j" if ctrl => Msg::PickMove(1),
                "p" | "k" if ctrl => Msg::PickMove(-1),
                // telescope's keys for scrolling the preview
                "d" | "f" if ctrl => Msg::PickScroll(1),
                "u" | "b" if ctrl => Msg::PickScroll(-1),
                _ => return None,
            };
            e.prevent_default();
            Some(msg)
        });
        let preview = hits.get(sel).map(|hit| {
            let lines = &self.vim.bufs[hit.file].lines;
            html! {
                <section class="float pane preview">
                    <span class="float-title">{ FILES[hit.file] }</span>
                    <div class="preview-text" ref={self.preview.clone()}>
                        { for lines.iter().enumerate().map(|(i, line)| {
                            let here = at_line && i == hit.line;
                            html! {
                                <div class={classes!("pline", here.then_some("hit"))}>
                                    { for syntax::highlight(line).into_iter().map(|s| html! {
                                        <span class={s.hl}>{ s.text }</span>
                                    }) }
                                </div>
                            }
                        }) }
                    </div>
                </section>
            }
        });
        html! {
            <div class="backdrop" onclick={ctx.link().callback(|_| Msg::Close)}>
                <div class="picker" onclick={|e: MouseEvent| e.stop_propagation()}>
                    <div class="picker-left">
                        <label class="float pane prompt">
                            <span class="float-title">{ title }</span>
                            <span class="prompt-prefix">{ "> " }</span>
                            <input
                                ref={self.finder.clone()}
                                value={p.query.clone()}
                                aria-label={title}
                                autocapitalize="off"
                                autocomplete="off"
                                spellcheck="false"
                                {onkeydown}
                                oninput={ctx.link().batch_callback(|e: InputEvent| {
                                    let input = e.target_dyn_into::<HtmlInputElement>()?;
                                    Some(Msg::PickQuery(input.value()))
                                })}
                            />
                            <span class="count">{ format!("{} / {total}", hits.len()) }</span>
                        </label>
                        <section class="float pane results-pane">
                            <span class="float-title">{ "Results" }</span>
                            <ul class="results">
                            { for hits.iter().enumerate().map(|(i, hit)| {
                                let on = i == sel;
                                let onclick = ctx.link().callback(move |_| Msg::PickOpen(Some(i)));
                                html! {
                                    <li>
                                        <button type="button" class={classes!(on.then_some("on"))} {onclick}>
                                            <span class="caret">{ if on { "> " } else { "  " } }</span>
                                            { for hit.label.chars().enumerate().map(|(c, ch)| {
                                                if hit.marks.contains(&c) {
                                                    html! { <span class="match">{ ch }</span> }
                                                } else {
                                                    html! { { ch } }
                                                }
                                            }) }
                                        </button>
                                    </li>
                                }
                            }) }
                            </ul>
                        </section>
                    </div>
                    { preview.unwrap_or_else(|| html! { <section class="float pane preview"></section> }) }
                </div>
            </div>
        }
    }
}

impl App {
    /// git log, as a float: the repo's recent commits, newest first.
    fn view_gitlog(&self, ctx: &Context<Self>, repo: &str, sel: usize) -> Html {
        let l = self.lang;
        let body = match self.logs.get(repo) {
            None | Some(Log::Loading) => {
                html! { <p class="log-msg">{ l.t("asking github…", "preguntando a github…") }</p> }
            }
            Some(Log::Failed(e)) => html! { <p class="log-msg error">{ e }</p> },
            Some(Log::Done(commits)) if commits.is_empty() => {
                html! { <p class="log-msg">{ l.t("no commits", "sin commits") }</p> }
            }
            Some(Log::Done(commits)) => html! {
                <ol class="commits">
                    { for commits.iter().enumerate().map(|(i, c)| {
                        let onclick = ctx.link().callback(move |_| Msg::GitOpen(i));
                        html! {
                            <li>
                                <button type="button" class={classes!((i == sel).then_some("on"))} {onclick}>
                                    <span class="sha">{ c.sha.get(..7).unwrap_or(&c.sha) }</span>
                                    <span class="when">{ ago(c.date, l) }</span>
                                    <span class="msg">{ &c.message }</span>
                                </button>
                            </li>
                        }
                    }) }
                </ol>
            },
        };
        html! {
            <div class="backdrop" onclick={ctx.link().callback(|_| Msg::Close)}>
                <section class="float gitlog" onclick={|e: MouseEvent| e.stop_propagation()}>
                    <span class="float-title">{ format!("git log · uttkarzsh/{repo}") }</span>
                    { body }
                    <p class="log-hint">{ l.t("j k move · enter opens on github · q closes", "j k mover · enter abre en github · q cierra") }</p>
                </section>
            </div>
        }
    }
}

fn main() {
    yew::Renderer::<App>::new().render();
}
