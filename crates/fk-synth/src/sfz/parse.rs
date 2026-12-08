//! SFZ text: headers, `name=value` opcodes, comments, `#define` and
//! `#include`, flattened into one opcode list per region. Total: any text
//! gives regions and warnings.

use std::collections::HashSet;

/// Includes nest at most this deep; a cycle stops here.
pub const MAX_INCLUDE_DEPTH: usize = 16;

/// Bad lines reported per instrument; more only repeat the news.
const MAX_BAD_LINES: usize = 64;

/// What one stored opcode costs beyond its text: two `String`s.
const ENTRY_COST: u64 = 2 * std::mem::size_of::<String>() as u64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SfzText {
    pub regions: Vec<SfzRegion>,
    /// The `<control>` opcodes, in order.
    pub control: Vec<(String, String)>,
    pub warnings: Vec<SfzWarning>,
}

/// One region's opcodes with `<control>`, `<global>`, `<master>` and
/// `<group>` values inherited; each name once, the most specific value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SfzRegion {
    pub opcodes: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SfzWarning {
    IncludeMissing(String),
    IncludeTooDeep(String),
    /// The text, includes counted, or the opcodes inheritance copies into
    /// regions passed the limit; the rest was not read.
    TooLarge,
    UnknownHeader(String),
    /// A line (counted from 1 in its own file) that is not SFZ.
    BadLine(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Control,
    Global,
    Master,
    Group,
    Region,
    Ignored,
}

type Opcodes = Vec<(String, String)>;

struct Parser<'a> {
    include: &'a mut dyn FnMut(&str) -> Option<String>,
    max_bytes: u64,
    used_bytes: u64,
    /// Bytes stored in regions so far (and grown by `$` substitution),
    /// against `4 · max_bytes`.
    stored: u64,
    seen: HashSet<SfzWarning>,
    full: bool,
    bad_lines: usize,
    defines: Vec<(String, String)>,
    scope: Scope,
    control: Opcodes,
    global: Opcodes,
    master: Opcodes,
    group: Opcodes,
    region: Option<Opcodes>,
    out: SfzText,
}

/// Parses `root`; `include` reads an `#include`d file by the path written
/// in the text. Stops reading at `max_bytes` of text in all.
pub fn parse_sfz(
    root: &str,
    include: &mut dyn FnMut(&str) -> Option<String>,
    max_bytes: u64,
) -> SfzText {
    let mut p = Parser {
        include,
        max_bytes,
        used_bytes: root.len() as u64,
        stored: 0,
        seen: HashSet::new(),
        full: false,
        bad_lines: 0,
        defines: Vec::new(),
        scope: Scope::Global,
        control: Vec::new(),
        global: Vec::new(),
        master: Vec::new(),
        group: Vec::new(),
        region: None,
        out: SfzText::default(),
    };
    if p.used_bytes > max_bytes {
        p.warn(SfzWarning::TooLarge);
        return p.out;
    }
    p.text(root, 0);
    p.flush();
    p.out.control = std::mem::take(&mut p.control);
    p.out
}

impl Parser<'_> {
    fn warn(&mut self, w: SfzWarning) {
        if let SfzWarning::BadLine(_) = w {
            if self.bad_lines >= MAX_BAD_LINES {
                return;
            }
            self.bad_lines += 1;
        } else if !self.seen.insert(w.clone()) {
            return;
        }
        self.out.warnings.push(w);
    }

    fn text(&mut self, text: &str, depth: usize) {
        let clean = strip_comments(text);
        for (n, line) in clean.lines().enumerate() {
            if self.full {
                return;
            }
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("#define") {
                self.define(rest);
            } else if let Some(rest) = t.strip_prefix("#include") {
                self.include_file(rest, depth);
            } else {
                let Some(line) = self.substitute(line) else {
                    self.full = true;
                    self.warn(SfzWarning::TooLarge);
                    return;
                };
                self.tokens(&line, n + 1);
            }
        }
    }

    fn define(&mut self, rest: &str) {
        let rest = rest.trim();
        let name = rest.split_whitespace().next().unwrap_or("");
        let Some(name) = name.strip_prefix('$').filter(|n| !n.is_empty()) else {
            return;
        };
        let value = rest.get(name.len() + 1..).unwrap_or("").trim();
        self.defines.push((name.to_owned(), value.to_owned()));
    }

    fn include_file(&mut self, rest: &str, depth: usize) {
        let rest = rest.trim();
        let path = rest
            .strip_prefix('"')
            .and_then(|r| r.split('"').next())
            .unwrap_or(rest)
            .to_owned();
        if depth + 1 > MAX_INCLUDE_DEPTH {
            self.warn(SfzWarning::IncludeTooDeep(path));
            return;
        }
        let Some(text) = (self.include)(&path) else {
            self.warn(SfzWarning::IncludeMissing(path));
            return;
        };
        let used = self.used_bytes.saturating_add(text.len() as u64);
        if used > self.max_bytes {
            self.warn(SfzWarning::TooLarge);
            return;
        }
        self.used_bytes = used;
        self.text(&text, depth + 1);
    }

    fn budget(&self) -> u64 {
        self.max_bytes.saturating_mul(4)
    }

    /// Replaces each defined `$NAME` (the whole identifier); others stay.
    /// `None` when the expansion would pass what is left of the budget.
    fn substitute(&self, line: &str) -> Option<String> {
        if self.defines.is_empty() || !line.contains('$') {
            return Some(line.to_owned());
        }
        let room = self.budget().saturating_sub(self.stored);
        let limit = usize::try_from(room)
            .unwrap_or(usize::MAX)
            .saturating_add(line.len());
        let mut out = String::with_capacity(line.len());
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '$' {
                out.push(c);
                continue;
            }
            let mut name = String::new();
            while let Some(&n) = chars.peek().filter(|n| is_name(**n)) {
                name.push(n);
                chars.next();
            }
            match self.defines.iter().rev().find(|(d, _)| *d == name) {
                Some((_, value)) => out.push_str(value),
                None => {
                    out.push('$');
                    out.push_str(&name);
                }
            }
            if out.len() > limit {
                return None;
            }
        }
        Some(out)
    }

    fn tokens(&mut self, line: &str, n: usize) {
        let markers = markers(line);
        let mut bad = markers.is_none();
        let markers = markers.unwrap_or_default();
        let first = markers.first().map_or(line.len(), Marker::start);
        bad |= !blank(line.get(..first));
        for (k, m) in markers.iter().enumerate() {
            let end = markers.get(k + 1).map_or(line.len(), Marker::start);
            match *m {
                Marker::Header {
                    name_start, close, ..
                } => {
                    bad |= !blank(line.get(close + 1..end));
                    let name = line.get(name_start..close).unwrap_or("").trim();
                    self.header(name);
                }
                Marker::Opcode { start, eq } => {
                    let name = line.get(start..eq).unwrap_or("");
                    let value = line.get(eq + 1..end).unwrap_or("").trim();
                    self.opcode(name, value);
                }
            }
        }
        if bad {
            self.warn(SfzWarning::BadLine(n));
        }
    }

    fn header(&mut self, name: &str) {
        self.flush();
        self.scope = match name {
            "control" => Scope::Control,
            "global" => {
                self.global.clear();
                self.master.clear();
                self.group.clear();
                Scope::Global
            }
            "master" => {
                self.master.clear();
                self.group.clear();
                Scope::Master
            }
            "group" => {
                self.group.clear();
                Scope::Group
            }
            "region" => {
                self.region = Some(Vec::new());
                Scope::Region
            }
            other => {
                self.warn(SfzWarning::UnknownHeader(other.to_owned()));
                Scope::Ignored
            }
        };
    }

    fn opcode(&mut self, name: &str, value: &str) {
        let list = match self.scope {
            Scope::Control => &mut self.control,
            Scope::Global => &mut self.global,
            Scope::Master => &mut self.master,
            Scope::Group => &mut self.group,
            Scope::Region => match &mut self.region {
                Some(r) => r,
                None => return,
            },
            Scope::Ignored => return,
        };
        list.push((name.to_owned(), value.to_owned()));
    }

    /// Ends the open region: its opcodes after the inherited ones, each
    /// name kept once at its last (most specific) value.
    fn flush(&mut self) {
        let Some(own) = self.region.take() else {
            return;
        };
        let all = self
            .control
            .iter()
            .chain(&self.global)
            .chain(&self.master)
            .chain(&self.group)
            .chain(&own);
        let mut seen = HashSet::new();
        let mut opcodes: Opcodes = all
            .rev()
            .filter(|(name, _)| seen.insert(name.as_str()))
            .cloned()
            .collect();
        opcodes.reverse();
        let bytes: u64 = opcodes
            .iter()
            .map(|(n, v)| (n.len() + v.len()) as u64 + ENTRY_COST)
            .sum();
        let stored = self.stored.saturating_add(bytes);
        if stored > self.budget() {
            self.full = true;
            self.warn(SfzWarning::TooLarge);
            return;
        }
        self.stored = stored;
        self.out.regions.push(SfzRegion { opcodes });
    }
}

#[derive(Clone, Copy)]
enum Marker {
    /// `<name>`: `start` at `<`, `close` at `>`.
    Header {
        start: usize,
        name_start: usize,
        close: usize,
    },
    /// `name=`: `start` at the name, `eq` at `=`.
    Opcode { start: usize, eq: usize },
}

impl Marker {
    fn start(&self) -> usize {
        match *self {
            Marker::Header { start, .. } | Marker::Opcode { start, .. } => start,
        }
    }
}

/// Headers and opcode names on a line, or `None` for an unclosed `<`.
/// An opcode name starts the line or follows a space or a header.
fn markers(line: &str) -> Option<Vec<Marker>> {
    let b = line.as_bytes();
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = at(i);
        if c == b'<' {
            let close = i + 1 + b.get(i + 1..)?.iter().position(|&x| x == b'>')?;
            out.push(Marker::Header {
                start: i,
                name_start: i + 1,
                close,
            });
            i = close + 1;
            continue;
        }
        let starts = i == 0 || at(i - 1).is_ascii_whitespace() || at(i - 1) == b'>';
        if starts && is_name(char::from(c)) {
            let mut j = i;
            while j < b.len() && is_name(char::from(at(j))) {
                j += 1;
            }
            if at(j) == b'=' {
                out.push(Marker::Opcode { start: i, eq: j });
                i = j + 1;
            } else {
                i = j;
            }
            continue;
        }
        i += 1;
    }
    Some(out)
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn blank(s: Option<&str>) -> bool {
    s.is_none_or(|s| s.trim().is_empty())
}

/// Removes `//` line comments and `/* */` block comments, keeping line
/// breaks so line numbers stay right.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut block = false;
    while let Some(c) = chars.next() {
        if block {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block = false;
                out.push(' ');
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            block = true;
        } else if c == '/' && chars.peek() == Some(&'/') {
            while chars.peek().is_some_and(|&n| n != '\n') {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}
