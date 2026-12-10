//! One transcript line read for the model it names as its bytes pass, in
//! memory that does not grow with the line: a strict JSON reading that keeps
//! only the line's top-level `type`, its `message.model` and its depth.
//! §FS-sources.8 item 1 §FS-append.1 step 4 §DF-served-model-read-as-it-passes

/// The deepest a line's arrays and objects may nest and the line still name
/// a model, as deep as a strict JSON read goes. §DF-served-model-read-as-it-passes
const DEPTH: u32 = 127;

/// The longest `message.model`, in bytes, that names a model.
/// §DF-served-model-read-as-it-passes
pub const MODEL_MAX: usize = 1024;

/// What a key or string value read is kept for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    None,
    Type,
    Message,
    Model,
}

/// Where a string's reading stands.
#[derive(Clone, Copy)]
enum Str {
    Plain,
    /// Inside a UTF-8 sequence: bytes still due, and the next one's range.
    Utf8(u8, u8, u8),
    Escape,
    /// A `\u` escape: digits read, their value, and a leading surrogate
    /// it may complete.
    Hex(u8, u16, Option<u16>),
    /// A leading surrogate read, its trailing one maybe next.
    High(u16),
    HighEscape(u16),
}

#[derive(Clone, Copy)]
enum Num {
    Minus,
    Zero,
    Int,
    Dot,
    Frac,
    Exp,
    ExpSign,
    ExpInt,
}

#[derive(Clone, Copy)]
enum State {
    Start,
    Value,
    ArrayFirst,
    KeyFirst,
    Key,
    Colon,
    After,
    String(Str),
    Number(Num),
    Literal(&'static [u8], usize),
    Done,
    /// The line names no model, whatever follows.
    Dead,
}

/// The reading of one line.
pub struct Line {
    state: State,
    depth: u32,
    /// Bit `d` is set when the container at depth `d + 1` is an object.
    objects: u128,
    /// Whether the string being read is a key.
    key: bool,
    /// What the value about to start is kept for.
    slot: Slot,
    /// Whether the object at depth 2 is the line's `message`.
    in_message: bool,
    /// The string being read, when it is kept, and whether it outgrew its room.
    kept: Option<Vec<u8>>,
    over: bool,
    assistant: bool,
    model: Option<String>,
}

impl Default for Line {
    fn default() -> Line {
        Line {
            state: State::Start,
            depth: 0,
            objects: 0,
            key: false,
            slot: Slot::None,
            in_message: false,
            kept: None,
            over: false,
            assistant: false,
            model: None,
        }
    }
}

fn ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

impl Line {
    /// Reads the bytes of the line, no newline among them.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            match self.state {
                State::Dead => return,
                // The plain run of a string nothing keeps, at once.
                State::String(Str::Plain) if self.kept.is_none() => {
                    let plain = |b: &u8| (0x20..0x80).contains(b) && *b != b'"' && *b != b'\\';
                    i += bytes[i..].iter().take_while(|b| plain(b)).count();
                    if i == bytes.len() {
                        return;
                    }
                }
                _ => {}
            }
            if self.step(bytes[i]) {
                i += 1;
            }
        }
    }

    /// The model the whole line names, if it is one JSON object whose `type`
    /// is `assistant` and whose `message.model` is a string.
    pub fn model(self) -> Option<String> {
        if !matches!(self.state, State::Done) || !self.assistant {
            return None;
        }
        self.model
    }

    /// Reads one byte; `false` when it is to be read again in the new state.
    fn step(&mut self, b: u8) -> bool {
        match self.state {
            State::Start => match b {
                _ if ws(b) => {}
                // Only an object names a model. §FS-sources.8 item 1
                b'{' => self.open(true),
                _ => self.state = State::Dead,
            },
            State::Value | State::ArrayFirst => match b {
                _ if ws(b) => {}
                b']' if matches!(self.state, State::ArrayFirst) => self.close(),
                b'{' | b'[' => {
                    let message = self.slot == Slot::Message && self.depth == 1 && b == b'{';
                    self.scalar_slot();
                    self.open(b == b'{');
                    self.in_message |= message;
                }
                b'"' => self.string(false),
                b'-' | b'0'..=b'9' => {
                    self.scalar_slot();
                    self.state = State::Number(match b {
                        b'-' => Num::Minus,
                        b'0' => Num::Zero,
                        _ => Num::Int,
                    });
                }
                b't' | b'f' | b'n' => {
                    self.scalar_slot();
                    let lit: &'static [u8] = match b {
                        b't' => b"true",
                        b'f' => b"false",
                        _ => b"null",
                    };
                    self.state = State::Literal(lit, 1);
                }
                _ => self.state = State::Dead,
            },
            State::KeyFirst | State::Key => match b {
                _ if ws(b) => {}
                b'}' if matches!(self.state, State::KeyFirst) => self.close(),
                b'"' => self.string(true),
                _ => self.state = State::Dead,
            },
            State::Colon => match b {
                _ if ws(b) => {}
                b':' => self.state = State::Value,
                _ => self.state = State::Dead,
            },
            State::After => match b {
                _ if ws(b) => {}
                b',' if self.in_object() => self.state = State::Key,
                b',' => self.state = State::Value,
                b'}' if self.in_object() => self.close(),
                b']' if !self.in_object() => self.close(),
                _ => self.state = State::Dead,
            },
            State::Done => {
                if !ws(b) {
                    self.state = State::Dead;
                }
            }
            State::Literal(lit, at) => {
                if b != lit[at] {
                    self.state = State::Dead;
                } else if at + 1 == lit.len() {
                    self.state = State::After;
                } else {
                    self.state = State::Literal(lit, at + 1);
                }
            }
            State::Number(n) => return self.number(n, b),
            State::String(s) => return self.in_string(s, b),
            State::Dead => {}
        }
        true
    }

    fn in_object(&self) -> bool {
        self.depth > 0 && self.objects & (1 << (self.depth - 1)) != 0
    }

    fn open(&mut self, object: bool) {
        if self.depth == DEPTH {
            self.state = State::Dead;
            return;
        }
        if object {
            self.objects |= 1 << self.depth;
        } else {
            self.objects &= !(1 << self.depth);
        }
        self.depth += 1;
        self.state = if object {
            State::KeyFirst
        } else {
            State::ArrayFirst
        };
    }

    fn close(&mut self) {
        if self.depth == 2 {
            self.in_message = false;
        }
        self.depth -= 1;
        self.state = if self.depth == 0 {
            State::Done
        } else {
            State::After
        };
    }

    /// A value that is no string starts: the slot it fills names nothing.
    fn scalar_slot(&mut self) {
        match self.slot {
            Slot::Type => self.assistant = false,
            Slot::Model => self.model = None,
            Slot::Message | Slot::None => {}
        }
        self.slot = Slot::None;
    }

    fn string(&mut self, key: bool) {
        self.key = key;
        let kept = if key {
            self.depth == 1 || (self.depth == 2 && self.in_message)
        } else {
            self.slot == Slot::Type || self.slot == Slot::Model
        };
        self.kept = kept.then(Vec::new);
        self.over = false;
        self.state = State::String(Str::Plain);
    }

    fn keep(&mut self, bytes: &[u8]) {
        let room = if self.slot == Slot::Model && !self.key {
            MODEL_MAX
        } else {
            16
        };
        if let Some(k) = self.kept.as_mut() {
            if k.len() + bytes.len() > room {
                self.over = true;
            } else {
                k.extend_from_slice(bytes);
            }
        }
    }

    fn keep_char(&mut self, c: char) {
        let mut b = [0u8; 4];
        self.keep(c.encode_utf8(&mut b).as_bytes());
    }

    fn end_string(&mut self) {
        let kept = self.kept.take().filter(|_| !self.over);
        let kept = kept.as_deref();
        if self.key {
            self.slot = match (self.depth, kept) {
                (1, Some(b"type")) => Slot::Type,
                (1, Some(b"message")) => Slot::Message,
                (2, Some(b"model")) if self.in_message => Slot::Model,
                _ => Slot::None,
            };
            match self.slot {
                // The last of a duplicate key is its value. §DF-served-models
                Slot::Type => self.assistant = false,
                Slot::Message => self.model = None,
                Slot::Model => self.model = None,
                Slot::None => {}
            }
            self.state = State::Colon;
            return;
        }
        match self.slot {
            Slot::Type => self.assistant = kept == Some(&b"assistant"[..]),
            Slot::Model => {
                self.model = kept.map(|k| String::from_utf8_lossy(k).into_owned());
            }
            Slot::Message | Slot::None => {}
        }
        self.slot = Slot::None;
        self.state = State::After;
    }

    fn in_string(&mut self, s: Str, b: u8) -> bool {
        let next = match s {
            Str::Plain => match b {
                b'"' => {
                    self.end_string();
                    return true;
                }
                b'\\' => Str::Escape,
                0..=0x1f => {
                    self.state = State::Dead;
                    return true;
                }
                0x20..=0x7f => {
                    self.keep(&[b]);
                    Str::Plain
                }
                0xc2..=0xdf => self.lead(b, 1, 0x80, 0xbf),
                0xe0 => self.lead(b, 2, 0xa0, 0xbf),
                0xed => self.lead(b, 2, 0x80, 0x9f),
                0xe1..=0xef => self.lead(b, 2, 0x80, 0xbf),
                0xf0 => self.lead(b, 3, 0x90, 0xbf),
                0xf1..=0xf3 => self.lead(b, 3, 0x80, 0xbf),
                0xf4 => self.lead(b, 3, 0x80, 0x8f),
                _ => {
                    self.state = State::Dead;
                    return true;
                }
            },
            Str::Utf8(due, lo, hi) => {
                if b < lo || b > hi {
                    self.state = State::Dead;
                    return true;
                }
                self.keep(&[b]);
                match due {
                    1 => Str::Plain,
                    _ => Str::Utf8(due - 1, 0x80, 0xbf),
                }
            }
            Str::Escape => {
                let c = match b {
                    b'"' => b'"',
                    b'\\' => b'\\',
                    b'/' => b'/',
                    b'b' => 0x08,
                    b'f' => 0x0c,
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'u' => {
                        self.state = State::String(Str::Hex(0, 0, None));
                        return true;
                    }
                    _ => {
                        self.state = State::Dead;
                        return true;
                    }
                };
                self.keep(&[c]);
                Str::Plain
            }
            Str::Hex(n, acc, high) => {
                let Some(d) = (b as char).to_digit(16) else {
                    self.state = State::Dead;
                    return true;
                };
                let acc = acc << 4 | d as u16;
                if n < 3 {
                    Str::Hex(n + 1, acc, high)
                } else {
                    self.unit(acc, high)
                }
            }
            // A leading surrogate no trailing one follows reads as U+FFFD,
            // and the byte after it is read as it stands. §FS-sources.8 item 1
            Str::High(h) => {
                if b == b'\\' {
                    Str::HighEscape(h)
                } else {
                    self.keep_char(char::REPLACEMENT_CHARACTER);
                    self.state = State::String(Str::Plain);
                    return false;
                }
            }
            Str::HighEscape(h) => {
                if b == b'u' {
                    Str::Hex(0, 0, Some(h))
                } else {
                    self.keep_char(char::REPLACEMENT_CHARACTER);
                    self.state = State::String(Str::Escape);
                    return false;
                }
            }
        };
        self.state = State::String(next);
        true
    }

    fn lead(&mut self, b: u8, due: u8, lo: u8, hi: u8) -> Str {
        self.keep(&[b]);
        Str::Utf8(due, lo, hi)
    }

    /// One `\u` escape's unit, after a leading surrogate `high` or not.
    fn unit(&mut self, u: u16, high: Option<u16>) -> Str {
        if let Some(h) = high {
            if (0xdc00..0xe000).contains(&u) {
                let c = 0x10000 + ((u32::from(h) - 0xd800) << 10) + (u32::from(u) - 0xdc00);
                self.keep_char(char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER));
                return Str::Plain;
            }
            self.keep_char(char::REPLACEMENT_CHARACTER);
        }
        match u {
            0xd800..=0xdbff => Str::High(u),
            0xdc00..=0xdfff => {
                self.keep_char(char::REPLACEMENT_CHARACTER);
                Str::Plain
            }
            _ => {
                self.keep_char(char::from_u32(u32::from(u)).unwrap_or(char::REPLACEMENT_CHARACTER));
                Str::Plain
            }
        }
    }

    fn number(&mut self, n: Num, b: u8) -> bool {
        let digit = b.is_ascii_digit();
        let next = match (n, b) {
            (Num::Minus, b'0') => Num::Zero,
            (Num::Minus, _) if digit => Num::Int,
            (Num::Int, _) if digit => Num::Int,
            (Num::Zero | Num::Int, b'.') => Num::Dot,
            (Num::Dot | Num::Frac, _) if digit => Num::Frac,
            (Num::Zero | Num::Int | Num::Frac, b'e' | b'E') => Num::Exp,
            (Num::Exp, b'+' | b'-') => Num::ExpSign,
            (Num::Exp | Num::ExpSign | Num::ExpInt, _) if digit => Num::ExpInt,
            (Num::Zero | Num::Int | Num::Frac | Num::ExpInt, _) => {
                // The number ended at this byte, which is read again.
                self.state = State::After;
                return false;
            }
            _ => {
                self.state = State::Dead;
                return true;
            }
        };
        self.state = State::Number(next);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The model `line` names, its bytes fed in pieces of `at` bytes.
    fn model_in(line: &[u8], at: usize) -> Option<String> {
        let mut l = Line::default();
        for piece in line.chunks(at.max(1)) {
            l.feed(piece);
        }
        l.model()
    }

    fn model(line: &str) -> Option<String> {
        let whole = model_in(line.as_bytes(), line.len());
        for at in [1, 2, 3, 7] {
            assert_eq!(model_in(line.as_bytes(), at), whole, "{line} by {at}");
        }
        whole
    }

    fn reply(model: &str) -> String {
        format!(r#"{{"type":"assistant","message":{{"model":{model},"content":[]}}}}"#)
    }

    #[test]
    fn a_reply_names_its_model_and_nothing_else_does() {
        assert_eq!(model(&reply(r#""m-1""#)).as_deref(), Some("m-1"));
        assert_eq!(
            model(&format!(" {} \r", reply(r#""m-1""#))).as_deref(),
            Some("m-1")
        );
        let user = r#"{"type":"user","message":{"model":"m-1"}}"#;
        assert_eq!(model(user), None);
        assert_eq!(model(r#"{"type":"assistant","message":"m-1"}"#), None);
        assert_eq!(model(&reply("7")), None);
        assert_eq!(model(r#"["assistant"]"#), None);
        assert_eq!(model(""), None);
        let nested = r#"{"type":"assistant","x":{"message":{"model":"m-2"}}}"#;
        assert_eq!(model(nested), None);
        let deep = r#"{"type":"assistant","message":{"x":{"model":"m-2"},"model":"m-1"}}"#;
        assert_eq!(model(deep).as_deref(), Some("m-1"));
    }

    #[test]
    fn the_last_of_a_repeated_key_is_its_value() {
        let twice = r#"{"type":"assistant","message":{"model":"a","model":"b"}}"#;
        assert_eq!(model(twice).as_deref(), Some("b"));
        let typed = r#"{"type":"assistant","message":{"model":"a"},"type":"user"}"#;
        assert_eq!(model(typed), None);
        let replaced = r#"{"type":"assistant","message":{"model":"a"},"message":{}}"#;
        assert_eq!(model(replaced), None);
        let null = r#"{"type":"assistant","message":{"model":"a","model":null}}"#;
        assert_eq!(model(null), None);
    }

    #[test]
    fn only_a_whole_strict_json_object_names_a_model() {
        let ok = reply(r#""m-1""#);
        for bad in [
            format!("{ok}x"),
            format!("{ok}{{}}"),
            ok[..ok.len() - 1].to_string(),
            ok.replace("[]", "[1,]"),
            ok.replace("[]", "[01]"),
            ok.replace("[]", "[1.]"),
            ok.replace("[]", "[-]"),
            ok.replace("[]", "[1e]"),
            ok.replace("[]", "[tru]"),
            ok.replace("[]", "[truex]"),
            ok.replace("[]", "['a']"),
            ok.replace("[]", "[\"\t\"]"),
            ok.replace("[]", r#"["\x"]"#),
            ok.replace("[]", r#"["\u12G4"]"#),
            ok.replace(":[]", "[]"),
            ok.replace("\"content\"", "content"),
        ] {
            assert_eq!(model(&bad), None, "{bad}");
        }
        for good in [
            ok.replace("[]", "[0,-1,1.5,2e10,3E-2,-0.0e+1,true,false,null,{},[[]]]"),
            ok.replace("[]", r#"["\" \\ \/ \b \f \n \r \t é é 😀"]"#),
            ok.replace("[]", "[1e400]"),
        ] {
            assert_eq!(model(&good).as_deref(), Some("m-1"), "{good}");
        }
    }

    #[test]
    fn invalid_utf8_names_no_model() {
        let ok = reply(r#""m-1""#).replace("[]", r#"["@"]"#);
        let (before, after) = ok.split_once('@').unwrap();
        let bad = [
            &b"\xff"[..],
            b"\xc0\x80",
            b"\xed\xa0\x80",
            b"\xe9",
            b"\xf4\x90\x80\x80",
        ];
        for bytes in bad {
            let line = [before.as_bytes(), bytes, after.as_bytes()].concat();
            assert_eq!(model_in(&line, line.len()), None, "{bytes:?}");
        }
        let line = [before.as_bytes(), "\u{e9}".as_bytes(), after.as_bytes()].concat();
        assert_eq!(model_in(&line, 1).as_deref(), Some("m-1"));
    }

    #[test]
    fn escapes_are_read_and_a_lone_surrogate_is_u_fffd() {
        assert_eq!(model(&reply(r#""m-1""#)).as_deref(), Some("m-1"));
        let pair = model(&reply(r#""m😀""#));
        assert_eq!(pair.as_deref(), Some("m\u{1f600}"));
        let lone = model(&reply(r#""m\ud83d""#));
        assert_eq!(lone.as_deref(), Some("m\u{fffd}"));
        let low = model(&reply(r#""m\ude00x""#));
        assert_eq!(low.as_deref(), Some("m\u{fffd}x"));
        let two = model(&reply(r#""\ud83d\ud83d\n""#));
        assert_eq!(two.as_deref(), Some("\u{fffd}\u{fffd}\n"));
        let escaped = r#"{"type":"assistant","message":{"model":"m-1"}}"#;
        assert_eq!(model(escaped).as_deref(), Some("m-1"));
        let elsewhere = reply(r#""m-1""#).replace("[]", r#"["\udc00 \ud800"]"#);
        assert_eq!(model(&elsewhere).as_deref(), Some("m-1"));
    }

    #[test]
    fn depth_and_model_length_are_bounded() {
        let nest = |n: usize| {
            let inner = format!("{}{}", "[".repeat(n), "]".repeat(n));
            reply(r#""m-1""#).replace("[]", &inner)
        };
        // As deep as a strict JSON reader goes: the line, its `message` and
        // 125 arrays, and no deeper.
        let strict = |n| serde_json::from_str::<serde_json::Value>(&nest(n)).is_ok();
        assert!(strict(125) && !strict(126));
        assert_eq!(model(&nest(125)).as_deref(), Some("m-1"));
        assert_eq!(model(&nest(126)), None);
        let longest = "m".repeat(MODEL_MAX);
        let long = model(&reply(&format!("\"{longest}\"")));
        assert_eq!(long.as_deref(), Some(longest.as_str()));
        assert_eq!(model(&reply(&format!("\"{longest}m\""))), None);
    }
}
