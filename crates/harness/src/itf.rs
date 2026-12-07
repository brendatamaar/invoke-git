//! F6 (`docs/DECISIONS.md` 2026-12-07, Q2 = A): a minimal, pure Rust reader
//! for the ITF JSON traces Quint writes (`quint run --mbt --out-itf`,
//! `quint verify --out-itf`; <https://apalache-mc.org/docs/adr/015adr-trace.html>).
//!
//! No new crate and no `unsafe`: a small recursive-descent JSON parser plus
//! the ITF encodings on top of it (`#bigint`, `#set`, `#tup`, `#map`, Quint
//! sum types as `{ "tag", "value" }`). It does no IO; the caller hands it the
//! file's text. [`to_json`] writes the canonical form back, which the
//! property tests use for round trips.

use std::collections::BTreeMap;
use std::fmt;

/// One ITF value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Itf {
    Null,
    Bool(bool),
    /// A JSON integer or `{ "#bigint": "<decimal>" }`.
    Int(i128),
    Str(String),
    List(Vec<Itf>),
    /// `{ "#set": [ ... ] }`, in file order.
    Set(Vec<Itf>),
    /// `{ "#tup": [ ... ] }`.
    Tuple(Vec<Itf>),
    /// `{ "#map": [ [k, v], ... ] }`.
    Map(Vec<(Itf, Itf)>),
    /// A plain JSON object (a Quint record).
    Record(BTreeMap<String, Itf>),
    /// A Quint sum type value: an object with exactly `tag` (a string) and
    /// `value`.
    Variant {
        tag: String,
        value: Box<Itf>,
    },
}

/// Where and why parsing failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItfError {
    /// Byte offset into the input.
    pub pos: usize,
    pub msg: String,
}

impl fmt::Display for ItfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ITF parse error at byte {}: {}", self.pos, self.msg)
    }
}

impl std::error::Error for ItfError {}

/// A whole ITF trace: the variable names and one record per state. The
/// `#meta` of the trace and of every state is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItfTrace {
    pub vars: Vec<String>,
    pub states: Vec<BTreeMap<String, Itf>>,
}

/// The variable `quint run --mbt` writes the taken action's name into.
pub const MBT_ACTION: &str = "mbt::actionTaken";
/// The ghost variable F6's `verify` witness wrappers write it into.
pub const REPLAY_ACTION: &str = "replayAction";

/// The name of the action that led to `state` (`"init"` on the first one):
/// `mbt::actionTaken`, else the `replayAction` ghost of a witness wrapper.
/// An empty `mbt::actionTaken` (Quint 0.25.1 writes `""` for an action whose
/// body is `nondet` + `any`, e.g. `notices_core.qnt` `userCancel`) counts as
/// absent.
pub fn action_taken(state: &BTreeMap<String, Itf>) -> Option<&str> {
    let named = |var: &str| {
        state
            .get(var)
            .and_then(Itf::as_str)
            .filter(|s| !s.is_empty())
    };
    named(MBT_ACTION).or_else(|| named(REPLAY_ACTION))
}

impl Itf {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Itf::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i128> {
        match self {
            Itf::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Itf::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The elements of a list, set or tuple.
    pub fn as_seq(&self) -> Option<&[Itf]> {
        match self {
            Itf::List(items) | Itf::Set(items) | Itf::Tuple(items) => Some(items),
            _ => None,
        }
    }

    /// A record field.
    pub fn get(&self, field: &str) -> Option<&Itf> {
        match self {
            Itf::Record(fields) => fields.get(field),
            _ => None,
        }
    }

    /// A sum type's tag.
    pub fn tag(&self) -> Option<&str> {
        match self {
            Itf::Variant { tag, .. } => Some(tag),
            _ => None,
        }
    }

    /// A sum type's payload.
    pub fn payload(&self) -> Option<&Itf> {
        match self {
            Itf::Variant { value, .. } => Some(value),
            _ => None,
        }
    }

    /// Follows a dotted record path, e.g. `"core.notice.tag"` (a segment
    /// named `tag` on a variant reads its tag as a string is not supported:
    /// use [`Itf::tag`]).
    pub fn path(&self, path: &str) -> Option<&Itf> {
        path.split('.')
            .try_fold(self, |value, field| value.get(field))
    }
}

/// Parses one ITF value from JSON text.
pub fn parse_value(text: &str) -> Result<Itf, ItfError> {
    let mut parser = Parser {
        src: text.as_bytes(),
        pos: 0,
    };
    let json = parser.value(0)?;
    parser.ws();
    if parser.pos != parser.src.len() {
        return Err(parser.err("trailing characters after the value"));
    }
    from_json(json, 0)
}

/// Parses a whole ITF trace file.
pub fn parse_trace(text: &str) -> Result<ItfTrace, ItfError> {
    let mut parser = Parser {
        src: text.as_bytes(),
        pos: 0,
    };
    let json = parser.value(0)?;
    parser.ws();
    if parser.pos != parser.src.len() {
        return Err(parser.err("trailing characters after the trace"));
    }
    let Json::Object(top) = json else {
        return Err(ItfError {
            pos: 0,
            msg: "an ITF trace is a JSON object".into(),
        });
    };
    let mut vars = None;
    let mut states = None;
    for (key, value) in top {
        match key.as_str() {
            "vars" => {
                let Json::Array(items) = value else {
                    return Err(top_err("`vars` must be an array"));
                };
                let names = items
                    .into_iter()
                    .map(|item| match item {
                        Json::Str(name) => Ok(name),
                        _ => Err(top_err("`vars` holds strings only")),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                vars = Some(names);
            }
            "states" => {
                let Json::Array(items) = value else {
                    return Err(top_err("`states` must be an array"));
                };
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    let Json::Object(fields) = item else {
                        return Err(top_err("every state is a JSON object"));
                    };
                    let mut state = BTreeMap::new();
                    for (name, value) in fields {
                        if name == "#meta" {
                            continue;
                        }
                        state.insert(name, from_json(value, 1)?);
                    }
                    out.push(state);
                }
                states = Some(out);
            }
            // `#meta`, `params`, `loop`: not needed to replay a trace.
            _ => {}
        }
    }
    let (Some(vars), Some(states)) = (vars, states) else {
        return Err(top_err("an ITF trace needs `vars` and `states`"));
    };
    for (i, state) in states.iter().enumerate() {
        for var in &vars {
            if !state.contains_key(var) {
                return Err(top_err(&format!("state {i} lacks variable `{var}`")));
            }
        }
    }
    Ok(ItfTrace { vars, states })
}

fn top_err(msg: &str) -> ItfError {
    ItfError {
        pos: 0,
        msg: msg.into(),
    }
}

/// Writes `value` as canonical ITF JSON: every integer as `#bigint`,
/// records with sorted keys, no whitespace.
pub fn to_json(value: &Itf) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &Itf, out: &mut String) {
    match value {
        Itf::Null => out.push_str("null"),
        Itf::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Itf::Int(n) => {
            out.push_str("{\"#bigint\":\"");
            out.push_str(&n.to_string());
            out.push_str("\"}");
        }
        Itf::Str(s) => write_str(s, out),
        Itf::List(items) => write_items(items, out),
        Itf::Set(items) => {
            out.push_str("{\"#set\":");
            write_items(items, out);
            out.push('}');
        }
        Itf::Tuple(items) => {
            out.push_str("{\"#tup\":");
            write_items(items, out);
            out.push('}');
        }
        Itf::Map(pairs) => {
            out.push_str("{\"#map\":[");
            for (i, (k, v)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('[');
                write_json(k, out);
                out.push(',');
                write_json(v, out);
                out.push(']');
            }
            out.push_str("]}");
        }
        Itf::Record(fields) => {
            out.push('{');
            for (i, (k, v)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(k, out);
                out.push(':');
                write_json(v, out);
            }
            out.push('}');
        }
        Itf::Variant { tag, value } => {
            out.push_str("{\"tag\":");
            write_str(tag, out);
            out.push_str(",\"value\":");
            write_json(value, out);
            out.push('}');
        }
    }
}

fn write_items(items: &[Itf], out: &mut String) {
    out.push('[');
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_json(item, out);
    }
    out.push(']');
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---- plain JSON ---------------------------------------------------------------

/// Plain JSON, before the ITF encodings are read. Object keys keep file
/// order (duplicates are rejected).
#[derive(Debug)]
enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Nesting deeper than this is refused (no stack overflow on hostile input).
const MAX_DEPTH: usize = 256;

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn err(&self, msg: &str) -> ItfError {
        ItfError {
            pos: self.pos,
            msg: msg.into(),
        }
    }

    fn ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.src.get(self.pos) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), ItfError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected `{}`", byte as char)))
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, ItfError> {
        if self.src[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(self.err("unknown literal"))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, ItfError> {
        if depth > MAX_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        self.ws();
        match self.peek() {
            None => Err(self.err("unexpected end of input")),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'"') => self.string().map(Json::Str),
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(Json::Array(items));
                        }
                        _ => return Err(self.err("expected `,` or `]`")),
                    }
                }
            }
            Some(b'{') => {
                self.pos += 1;
                let mut fields: Vec<(String, Json)> = Vec::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(Json::Object(fields));
                }
                loop {
                    self.ws();
                    if self.peek() != Some(b'"') {
                        return Err(self.err("expected a string key"));
                    }
                    let key = self.string()?;
                    if fields.iter().any(|(k, _)| *k == key) {
                        return Err(self.err(&format!("duplicate key `{key}`")));
                    }
                    self.ws();
                    self.expect(b':')?;
                    let value = self.value(depth + 1)?;
                    fields.push((key, value));
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(Json::Object(fields));
                        }
                        _ => return Err(self.err("expected `,` or `}`")),
                    }
                }
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.err("unexpected character")),
        }
    }

    /// Integers only: ITF has no floats.
    fn number(&mut self) -> Result<Json, ItfError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits = self.pos;
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        if self.pos == digits {
            return Err(self.err("expected digits"));
        }
        if self.src[digits] == b'0' && self.pos - digits > 1 {
            return Err(self.err("leading zero"));
        }
        if let Some(b'.' | b'e' | b'E') = self.peek() {
            return Err(self.err("ITF numbers are integers"));
        }
        let text = std::str::from_utf8(&self.src[start..self.pos]).expect("ascii digits");
        text.parse::<i128>()
            .map(Json::Int)
            .map_err(|_| self.err("integer out of range"))
    }

    fn hex4(&mut self) -> Result<u32, ItfError> {
        let Some(slice) = self.src.get(self.pos..self.pos + 4) else {
            return Err(self.err("short \\u escape"));
        };
        let text = std::str::from_utf8(slice).map_err(|_| self.err("bad \\u escape"))?;
        if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(self.err("bad \\u escape"));
        }
        self.pos += 4;
        Ok(u32::from_str_radix(text, 16).expect("hex digits"))
    }

    fn string(&mut self) -> Result<String, ItfError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            let Some(byte) = self.peek() else {
                return Err(self.err("unterminated string"));
            };
            match byte {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.err("unterminated escape"));
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&first) {
                                if !self.src[self.pos..].starts_with(b"\\u") {
                                    return Err(self.err("lone high surrogate"));
                                }
                                self.pos += 2;
                                let second = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&second) {
                                    return Err(self.err("bad low surrogate"));
                                }
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else if (0xDC00..0xE000).contains(&first) {
                                return Err(self.err("lone low surrogate"));
                            } else {
                                first
                            };
                            out.push(
                                char::from_u32(code).ok_or_else(|| self.err("bad code point"))?,
                            );
                        }
                        _ => return Err(self.err("unknown escape")),
                    }
                }
                0x00..=0x1f => return Err(self.err("control character in string")),
                _ => {
                    // Copy one whole UTF-8 sequence (the input is a &str).
                    let rest = &self.src[self.pos..];
                    let len = utf8_len(byte);
                    let chunk = std::str::from_utf8(&rest[..len.min(rest.len())])
                        .map_err(|_| self.err("invalid UTF-8"))?;
                    out.push_str(chunk);
                    self.pos += len;
                }
            }
        }
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

// ---- JSON -> ITF ----------------------------------------------------------------

fn itf_err(msg: String) -> ItfError {
    ItfError { pos: 0, msg }
}

fn from_json(json: Json, depth: usize) -> Result<Itf, ItfError> {
    Ok(match json {
        Json::Null => Itf::Null,
        Json::Bool(b) => Itf::Bool(b),
        Json::Int(n) => Itf::Int(n),
        Json::Str(s) => Itf::Str(s),
        Json::Array(items) => Itf::List(seq(items, depth)?),
        Json::Object(mut fields) => {
            if fields.len() == 1 && fields[0].0.starts_with('#') {
                let (key, value) = fields.pop().expect("one field");
                return special(&key, value, depth);
            }
            if fields
                .iter()
                .any(|(k, _)| k.starts_with('#') && k != "#meta")
            {
                return Err(itf_err(
                    "an object mixes an ITF `#` encoding with other keys".into(),
                ));
            }
            fields.retain(|(k, _)| k != "#meta");
            let is_variant = fields.len() == 2
                && fields
                    .iter()
                    .any(|(k, v)| k == "tag" && matches!(v, Json::Str(_)))
                && fields.iter().any(|(k, _)| k == "value");
            if is_variant {
                let mut tag = String::new();
                let mut payload = Itf::Null;
                for (k, v) in fields {
                    match (k.as_str(), v) {
                        ("tag", Json::Str(s)) => tag = s,
                        (_, v) => payload = from_json(v, depth + 1)?,
                    }
                }
                Itf::Variant {
                    tag,
                    value: Box::new(payload),
                }
            } else {
                let mut record = BTreeMap::new();
                for (k, v) in fields {
                    record.insert(k, from_json(v, depth + 1)?);
                }
                Itf::Record(record)
            }
        }
    })
}

fn seq(items: Vec<Json>, depth: usize) -> Result<Vec<Itf>, ItfError> {
    items
        .into_iter()
        .map(|item| from_json(item, depth + 1))
        .collect()
}

fn special(key: &str, value: Json, depth: usize) -> Result<Itf, ItfError> {
    match (key, value) {
        ("#bigint", Json::Str(digits)) => {
            let valid = {
                let body = digits.strip_prefix('-').unwrap_or(&digits);
                !body.is_empty()
                    && body.bytes().all(|b| b.is_ascii_digit())
                    && (body == "0" || !body.starts_with('0'))
            };
            if !valid {
                return Err(itf_err(format!("bad #bigint `{digits}`")));
            }
            digits
                .parse::<i128>()
                .map(Itf::Int)
                .map_err(|_| itf_err(format!("#bigint out of range `{digits}`")))
        }
        ("#set", Json::Array(items)) => Ok(Itf::Set(seq(items, depth)?)),
        ("#tup", Json::Array(items)) => Ok(Itf::Tuple(seq(items, depth)?)),
        ("#map", Json::Array(pairs)) => {
            let mut out = Vec::with_capacity(pairs.len());
            for pair in pairs {
                match pair {
                    Json::Array(mut kv) if kv.len() == 2 => {
                        let v = kv.pop().expect("two");
                        let k = kv.pop().expect("two");
                        out.push((from_json(k, depth + 1)?, from_json(v, depth + 1)?));
                    }
                    _ => return Err(itf_err("#map entries are [key, value] pairs".into())),
                }
            }
            Ok(Itf::Map(out))
        }
        ("#meta", _) => Ok(Itf::Record(BTreeMap::new())),
        (key, _) => Err(itf_err(format!(
            "unsupported or malformed ITF encoding `{key}`"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn rec(fields: &[(&str, Itf)]) -> Itf {
        Itf::Record(
            fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
        )
    }

    #[test]
    fn scalars_and_encodings() {
        assert_eq!(parse_value("null").unwrap(), Itf::Null);
        assert_eq!(parse_value(" true ").unwrap(), Itf::Bool(true));
        assert_eq!(parse_value("-12").unwrap(), Itf::Int(-12));
        assert_eq!(
            parse_value(r##"{"#bigint":"-170141183460469231731687303715884105728"}"##).unwrap(),
            Itf::Int(i128::MIN)
        );
        assert_eq!(
            parse_value(r##"{"#set":[{"#bigint":"0"},1]}"##).unwrap(),
            Itf::Set(vec![Itf::Int(0), Itf::Int(1)])
        );
        assert_eq!(
            parse_value(r##"{"#tup":[]}"##).unwrap(),
            Itf::Tuple(Vec::new())
        );
        assert_eq!(
            parse_value(r##"{"#map":[[1,"a"]]}"##).unwrap(),
            Itf::Map(vec![(Itf::Int(1), Itf::Str("a".into()))])
        );
        assert_eq!(
            parse_value(r##"{"tag":"Pending","value":{"#bigint":"3"}}"##).unwrap(),
            Itf::Variant {
                tag: "Pending".into(),
                value: Box::new(Itf::Int(3)),
            }
        );
        // `{ tag, op }` is a record, not a variant (`notices_core.qnt` Notice).
        assert_eq!(
            parse_value(r##"{"tag":"None","op":-1}"##).unwrap(),
            rec(&[("op", Itf::Int(-1)), ("tag", Itf::Str("None".into()))])
        );
    }

    #[test]
    fn string_escapes() {
        assert_eq!(
            parse_value(r##""a\"b\\c\nd\re\tf\u0041\u00e9\ud83d\ude00/""##).unwrap(),
            Itf::Str("a\"b\\c\nd\re\tfAé😀/".into())
        );
        assert_eq!(parse_value("\"héllo\"").unwrap(), Itf::Str("héllo".into()));
    }

    #[test]
    fn malformed_input_is_rejected() {
        for bad in [
            "",
            "nul",
            "[1,]",
            "[1 2]",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{\"a\":1,\"a\":2}",
            "01",
            "1.5",
            "1e3",
            "\"unterminated",
            "\"bad \\x escape\"",
            "\"\\ud800\"",
            "\"\\udc00\"",
            "\"tab\there\"",
            r##"{"#bigint":"12a"}"##,
            r##"{"#bigint":"007"}"##,
            r##"{"#bigint":3}"##,
            r##"{"#set":1}"##,
            r##"{"#map":[[1]]}"##,
            r##"{"#weird":[]}"##,
            r##"{"#set":[],"x":1}"##,
            "[1] trailing",
            "99999999999999999999999999999999999999999999",
        ] {
            assert!(parse_value(bad).is_err(), "accepted {bad:?}");
        }
        let deep = "[".repeat(MAX_DEPTH + 10) + &"]".repeat(MAX_DEPTH + 10);
        assert!(parse_value(&deep).is_err());
    }

    #[test]
    fn trace_with_meta_vars_and_actions() {
        let text = r##"{"#meta":{"format":"ITF"},"vars":["x","mbt::actionTaken"],
            "states":[
              {"#meta":{"index":0},"x":{"#bigint":"0"},"mbt::actionTaken":"init"},
              {"#meta":{"index":1},"x":{"#bigint":"1"},"mbt::actionTaken":"inc"}]}"##;
        let trace = parse_trace(text).unwrap();
        assert_eq!(trace.vars, vec!["x", "mbt::actionTaken"]);
        assert_eq!(trace.states.len(), 2);
        assert!(!trace.states[0].contains_key("#meta"));
        assert_eq!(action_taken(&trace.states[1]), Some("inc"));
        assert_eq!(trace.states[1]["x"].as_int(), Some(1));
    }

    #[test]
    fn replay_action_ghost_is_the_fallback() {
        let text = r##"{"vars":["replayAction"],"states":[{"replayAction":"stepW"}]}"##;
        let trace = parse_trace(text).unwrap();
        assert_eq!(action_taken(&trace.states[0]), Some("stepW"));
        let empty = r##"{"vars":[],"states":[{"replayAction":"b","mbt::actionTaken":""}]}"##;
        assert_eq!(
            action_taken(&parse_trace(empty).unwrap().states[0]),
            Some("b"),
            "an empty mbt label falls back to the ghost"
        );
        let none = r##"{"vars":[],"states":[{"mbt::actionTaken":""}]}"##;
        assert_eq!(action_taken(&parse_trace(none).unwrap().states[0]), None);
        let both = r##"{"vars":[],"states":[{"replayAction":"b","mbt::actionTaken":"a"}]}"##;
        assert_eq!(
            action_taken(&parse_trace(both).unwrap().states[0]),
            Some("a")
        );
    }

    #[test]
    fn trace_shape_errors() {
        assert!(parse_trace("[]").is_err());
        assert!(parse_trace(r##"{"vars":[]}"##).is_err());
        assert!(parse_trace(r##"{"vars":["x"],"states":[{}]}"##).is_err());
        assert!(parse_trace(r##"{"vars":[1],"states":[]}"##).is_err());
        assert!(parse_trace(r##"{"vars":[],"states":[1]}"##).is_err());
    }

    #[test]
    fn path_and_accessors() {
        let v = parse_value(r##"{"core":{"notice":{"tag":"Ok","op":2}},"q":[1,2]}"##).unwrap();
        assert_eq!(v.path("core.notice.tag").and_then(Itf::as_str), Some("Ok"));
        assert_eq!(v.get("q").and_then(Itf::as_seq).map(<[Itf]>::len), Some(2));
        assert!(v.path("core.missing").is_none());
    }

    // ---- properties -------------------------------------------------------------

    fn arb_key() -> impl Strategy<Value = String> {
        // Plain record keys: never `#...` (ITF encodings) and never a
        // `{tag, value}` pair (that is a variant).
        "[a-zA-Z_][a-zA-Z0-9_:]{0,8}".prop_filter("not tag/value", |k| k != "tag" && k != "value")
    }

    fn arb_itf() -> impl Strategy<Value = Itf> {
        let leaf = prop_oneof![
            Just(Itf::Null),
            any::<bool>().prop_map(Itf::Bool),
            any::<i128>().prop_map(Itf::Int),
            any::<String>().prop_map(Itf::Str),
        ];
        leaf.prop_recursive(4, 48, 6, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..5).prop_map(Itf::List),
                prop::collection::vec(inner.clone(), 0..5).prop_map(Itf::Set),
                prop::collection::vec(inner.clone(), 0..5).prop_map(Itf::Tuple),
                prop::collection::vec((inner.clone(), inner.clone()), 0..4).prop_map(Itf::Map),
                prop::collection::btree_map(arb_key(), inner.clone(), 0..5).prop_map(Itf::Record),
                ("[A-Z][a-zA-Z]{0,6}", inner).prop_map(|(tag, value)| Itf::Variant {
                    tag,
                    value: Box::new(value),
                }),
            ]
        })
    }

    proptest! {
        #[test]
        fn canonical_json_round_trips(value in arb_itf()) {
            let text = to_json(&value);
            prop_assert_eq!(parse_value(&text).unwrap(), value);
        }

        #[test]
        fn plain_json_integers_equal_bigints(n in any::<i64>()) {
            let plain = parse_value(&n.to_string()).unwrap();
            let big = parse_value(&format!("{{\"#bigint\":\"{n}\"}}")).unwrap();
            prop_assert_eq!(plain, big.clone());
            prop_assert_eq!(big, Itf::Int(i128::from(n)));
        }

        #[test]
        fn strings_round_trip(s in any::<String>()) {
            let value = Itf::Str(s);
            prop_assert_eq!(parse_value(&to_json(&value)).unwrap(), value);
        }

        #[test]
        fn whitespace_between_tokens_is_ignored(value in arb_itf(), ws in "[ \t\r\n]{0,3}") {
            // Pad every structural character of the canonical text.
            let text = to_json(&value);
            let mut padded = String::new();
            let mut in_str = false;
            let mut escaped = false;
            for c in text.chars() {
                if in_str {
                    padded.push(c);
                    if escaped { escaped = false; }
                    else if c == '\\' { escaped = true; }
                    else if c == '"' { in_str = false; }
                    continue;
                }
                match c {
                    '"' => { in_str = true; padded.push(c); }
                    '{' | '}' | '[' | ']' | ',' | ':' => {
                        padded.push_str(&ws);
                        padded.push(c);
                        padded.push_str(&ws);
                    }
                    _ => padded.push(c),
                }
            }
            prop_assert_eq!(parse_value(&padded).unwrap(), value);
        }

        #[test]
        fn truncated_documents_are_rejected(value in arb_itf(), cut in any::<prop::sample::Index>()) {
            let text = to_json(&value);
            prop_assume!(text.len() > 1);
            let at = cut.index(text.len() - 1) + 1;
            prop_assume!(text.is_char_boundary(at) && at < text.len());
            let prefix = &text[..at];
            // A prefix of a canonical document is never a complete document,
            // except when the value is a bare number and the cut keeps a
            // shorter number (canonical ints are always `#bigint` objects, so
            // that cannot happen).
            prop_assert!(parse_value(prefix).is_err(), "accepted prefix {:?}", prefix);
        }

        #[test]
        fn arbitrary_bytes_never_panic(s in any::<String>()) {
            let _ = parse_value(&s);
            let _ = parse_trace(&s);
        }

        #[test]
        fn traces_round_trip_states(values in prop::collection::vec(arb_itf(), 1..4)) {
            let states: Vec<String> = values
                .iter()
                .enumerate()
                .map(|(i, v)| format!(
                    "{{\"#meta\":{{\"index\":{i}}},\"v\":{},\"mbt::actionTaken\":\"a{i}\"}}",
                    to_json(v)
                ))
                .collect();
            let text = format!(
                "{{\"vars\":[\"v\",\"mbt::actionTaken\"],\"states\":[{}]}}",
                states.join(",")
            );
            let trace = parse_trace(&text).unwrap();
            prop_assert_eq!(trace.states.len(), values.len());
            for (i, (state, value)) in trace.states.iter().zip(&values).enumerate() {
                prop_assert_eq!(&state["v"], value);
                let expected = format!("a{i}");
                prop_assert_eq!(action_taken(state), Some(expected.as_str()));
            }
        }
    }
}
