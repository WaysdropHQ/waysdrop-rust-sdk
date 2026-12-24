//! A reader for the part of YAML that the contract uses, so that nothing has to be installed:
//! block mappings and sequences, plain and quoted scalars, `|` and `>` block scalars, flow
//! sequences and mappings, comments. Anything else is an error, never a guess. O(input).

/// One value of the file. A mapping keeps the order of its keys: the generated code follows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Yaml {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Seq(Vec<Yaml>),
    Map(Vec<(String, Yaml)>),
}

impl Yaml {
    pub fn get(&self, key: &str) -> Option<&Yaml> {
        match self {
            Yaml::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// `a/b/c` from here. A key that itself has a `/` cannot be reached this way.
    pub fn at(&self, path: &str) -> Option<&Yaml> {
        path.split('/').try_fold(self, |node, key| node.get(key))
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Yaml::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn entries(&self) -> &[(String, Yaml)] {
        match self {
            Yaml::Map(entries) => entries,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Yaml] {
        match self {
            Yaml::Seq(items) => items,
            _ => &[],
        }
    }
}

pub fn parse(text: &str) -> Result<Yaml, String> {
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut reader = Reader { lines, pos: 0 };
    let document = reader.node(0)?;
    match reader.peek() {
        None => Ok(document),
        Some(_) => Err(reader.fail("unexpected content")),
    }
}

/// A JSON file, with the order of its keys kept: JSON is a flow value over several lines.
pub fn parse_json(text: &str) -> Result<Yaml, String> {
    let joined: Vec<&str> = text.lines().map(str::trim).collect();
    let joined = joined.join(" ");
    let (value, used) = flow(&joined)?;
    if joined[used..].trim().is_empty() {
        Ok(value)
    } else {
        Err("text after the JSON value".to_owned())
    }
}

struct Reader {
    lines: Vec<String>,
    pos: usize,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The line without its comment: a `#` at the start or after a space, outside quotes.
fn without_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    let mut chars = line.char_indices();
    while let Some((i, c)) = chars.next() {
        match quote {
            Some('"') if c == '\\' => {
                chars.next();
            }
            Some(q) if c == q => quote = None,
            Some(_) => {}
            // A quote opens a quoted scalar only where a value can start.
            None if (c == '"' || c == '\'') && " :[{,-".contains(previous) => quote = Some(c),
            None if c == '#' && previous == ' ' => return line[..i].trim_end(),
            None => {}
        }
        previous = c;
    }
    line.trim_end()
}

fn is_item(body: &str) -> bool {
    body == "-" || body.starts_with("- ")
}

/// `key: rest`, split at the first mapping colon outside quotes; `None` for any other line.
fn split_key(body: &str) -> Option<(String, &str)> {
    if body.starts_with('"') || body.starts_with('\'') {
        let (key, used) = quoted(body).ok()?;
        let rest = body[used..].strip_prefix(':')?;
        return Some((key, rest.trim()));
    }
    if body.starts_with('[') || body.starts_with('{') {
        return None;
    }
    let colon = body
        .char_indices()
        .find(|&(i, c)| c == ':' && matches!(body[i + 1..].chars().next(), None | Some(' ')))?
        .0;
    Some((body[..colon].trim().to_owned(), body[colon + 1..].trim()))
}

/// The quoted scalar `text` starts with, and how many bytes it takes.
fn quoted(text: &str) -> Result<(String, usize), String> {
    let quote = text.chars().next().ok_or("empty")?;
    let mut out = String::new();
    let mut chars = text.char_indices().skip(1).peekable();
    while let Some((i, c)) = chars.next() {
        if c == quote {
            if quote == '\'' && matches!(chars.peek(), Some((_, '\''))) {
                chars.next();
                out.push('\'');
                continue;
            }
            return Ok((out, i + 1));
        }
        if quote == '"' && c == '\\' {
            let (_, escape) = chars.next().ok_or("unfinished escape")?;
            out.push(match escape {
                'n' => '\n',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                '/' => '/',
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                    u32::from_str_radix(&hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or("bad \\u escape")?
                }
                other => return Err(format!("unsupported escape \\{other}")),
            });
            continue;
        }
        out.push(c);
    }
    Err("unfinished quoted scalar".to_owned())
}

fn plain(raw: &str) -> Result<Yaml, String> {
    let s = raw.trim();
    Ok(match s {
        "" | "~" | "null" => Yaml::Null,
        "true" => Yaml::Bool(true),
        "false" => Yaml::Bool(false),
        _ if s.starts_with(['&', '*', '!', '%', '@', '`', '|', '>']) || s.contains(": ") => {
            return Err(format!("unsupported value: {s}"))
        }
        _ => {
            let number = s.starts_with(|c: char| c.is_ascii_digit() || c == '-');
            match (number, s.parse::<i64>(), s.parse::<f64>()) {
                (true, Ok(i), _) => Yaml::Int(i),
                (true, _, Ok(f)) => Yaml::Float(f),
                _ => Yaml::Str(s.to_owned()),
            }
        }
    })
}

/// One flow value (`[a, b]`, `{k: v}`, quoted or plain) and how many bytes of `text` it takes.
fn flow(text: &str) -> Result<(Yaml, usize), String> {
    let start = text.len() - text.trim_start().len();
    let body = &text[start..];
    let (value, used) = match body.chars().next() {
        Some(open @ ('[' | '{')) => {
            let close = if open == '[' { ']' } else { '}' };
            let mut at = 1;
            let mut items = Vec::new();
            let mut entries = Vec::new();
            loop {
                at += body[at..].len() - body[at..].trim_start().len();
                if body[at..].starts_with(close) {
                    at += 1;
                    break;
                }
                if open == '[' {
                    let (item, used) = flow(&body[at..])?;
                    items.push(item);
                    at += used;
                } else {
                    let (key, used) = if body[at..].starts_with(['"', '\'']) {
                        quoted(&body[at..])?
                    } else {
                        let end = body[at..].find(':').ok_or("bad flow mapping")?;
                        (body[at..at + end].trim().to_owned(), end)
                    };
                    at += used;
                    at += body[at..].len() - body[at..].trim_start().len();
                    if !body[at..].starts_with(':') {
                        return Err("bad flow mapping".to_owned());
                    }
                    at += 1;
                    let (value, used) = flow(&body[at..])?;
                    entries.push((key, value));
                    at += used;
                }
                at += body[at..].len() - body[at..].trim_start().len();
                if body[at..].starts_with(',') {
                    at += 1;
                } else if !body[at..].starts_with(close) {
                    return Err("unfinished flow value".to_owned());
                }
            }
            (
                if open == '[' {
                    Yaml::Seq(items)
                } else {
                    Yaml::Map(entries)
                },
                at,
            )
        }
        Some('"' | '\'') => {
            let (value, used) = quoted(body)?;
            (Yaml::Str(value), used)
        }
        _ => {
            let end = body.find([',', ']', '}']).unwrap_or(body.len());
            (plain(&body[..end])?, end)
        }
    };
    Ok((value, start + used))
}

impl Reader {
    fn fail(&self, why: &str) -> String {
        format!("line {}: {why}", self.pos + 1)
    }

    /// The next line with content: its indent and the text after it.
    fn peek(&mut self) -> Option<(usize, String)> {
        while let Some(line) = self.lines.get(self.pos) {
            let text = without_comment(line);
            if !text.trim().is_empty() {
                let indent = indent_of(text);
                return Some((indent, text[indent..].to_owned()));
            }
            self.pos += 1;
        }
        None
    }

    fn node(&mut self, indent: usize) -> Result<Yaml, String> {
        match self.peek() {
            Some((n, body)) if n >= indent => {
                if is_item(&body) {
                    self.sequence(n)
                } else if split_key(&body).is_some() {
                    self.mapping(n)
                } else {
                    self.pos += 1;
                    self.value(&body, n.saturating_sub(1))
                }
            }
            _ => Ok(Yaml::Null),
        }
    }

    fn mapping(&mut self, indent: usize) -> Result<Yaml, String> {
        let mut entries: Vec<(String, Yaml)> = Vec::new();
        while let Some((n, body)) = self.peek() {
            if n < indent || is_item(&body) {
                break;
            }
            if n > indent {
                return Err(self.fail("bad indentation"));
            }
            let (key, rest) = split_key(&body).ok_or_else(|| self.fail("expected `key: value`"))?;
            self.pos += 1;
            let value = if rest.is_empty() {
                match self.peek() {
                    Some((nn, next)) if nn > indent || (nn == indent && is_item(&next)) => {
                        self.node(nn)?
                    }
                    _ => Yaml::Null,
                }
            } else {
                self.value(rest, indent)?
            };
            if entries.iter().any(|(k, _)| *k == key) {
                return Err(self.fail("duplicate key"));
            }
            entries.push((key, value));
        }
        Ok(Yaml::Map(entries))
    }

    fn sequence(&mut self, indent: usize) -> Result<Yaml, String> {
        let mut items = Vec::new();
        while let Some((n, body)) = self.peek() {
            if n != indent || !is_item(&body) {
                break;
            }
            let rest = body[1..].trim_start();
            if rest.is_empty() {
                self.pos += 1;
                items.push(self.node(indent + 1)?);
            } else if is_item(rest) || split_key(rest).is_some() {
                // `- key: v`: read the line again as a block that starts at the item's column.
                let column = n + body.len() - rest.len();
                self.lines[self.pos] = format!("{}{rest}", " ".repeat(column));
                items.push(self.node(column)?);
            } else {
                self.pos += 1;
                items.push(self.value(rest, indent)?);
            }
        }
        Ok(Yaml::Seq(items))
    }

    /// The value after `key:` or `- `; it may go on over deeper lines.
    fn value(&mut self, rest: &str, indent: usize) -> Result<Yaml, String> {
        if rest.starts_with(['|', '>']) {
            return self.block(rest, indent);
        }
        let mut text = rest.to_owned();
        if rest.starts_with(['[', '{', '"', '\'']) {
            loop {
                match flow(&text) {
                    Ok((value, used)) if text[used..].trim().is_empty() => return Ok(value),
                    Ok(_) => return Err(self.fail("text after the value")),
                    Err(why) => match self.peek() {
                        Some((n, next)) if n > indent => {
                            text.push(' ');
                            text.push_str(&next);
                            self.pos += 1;
                        }
                        _ => return Err(self.fail(&why)),
                    },
                }
            }
        }
        while let Some((n, next)) = self.peek() {
            if n <= indent {
                break;
            }
            text.push(' ');
            text.push_str(&next);
            self.pos += 1;
        }
        plain(&text).map_err(|why| self.fail(&why))
    }

    fn block(&mut self, header: &str, parent: usize) -> Result<Yaml, String> {
        let (folded, chomp) = match header {
            "|" => (false, ""),
            "|-" => (false, "-"),
            ">" => (true, ""),
            ">-" => (true, "-"),
            _ => return Err(self.fail("unsupported block scalar")),
        };
        let mut body: Vec<String> = Vec::new();
        let mut inner = None;
        while let Some(line) = self.lines.get(self.pos) {
            if line.trim().is_empty() {
                body.push(String::new());
            } else {
                let n = indent_of(line);
                let inner = *inner.get_or_insert(n);
                if n <= parent || n < inner {
                    break;
                }
                body.push(line[inner..].to_owned());
            }
            self.pos += 1;
        }
        while body.last().is_some_and(String::is_empty) {
            body.pop();
        }
        let mut out = if folded {
            body.join(" ")
        } else {
            body.join("\n")
        };
        if chomp.is_empty() && !body.is_empty() {
            out.push('\n');
        }
        Ok(Yaml::Str(out))
    }
}
