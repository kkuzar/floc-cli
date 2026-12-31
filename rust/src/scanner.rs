use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Go,
    JavaScript,
    Rust,
    Python,
    C,
    Cpp,
}

impl Language {
    #[cfg(test)]
    pub const ALL: [Self; 6] = [
        Self::Go,
        Self::JavaScript,
        Self::Rust,
        Self::Python,
        Self::C,
        Self::Cpp,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Go => "Go",
            Self::JavaScript => "JavaScript",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::C => "C",
            Self::Cpp => "C++",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Lines {
    pub code: u64,
    pub comment: u64,
    pub blank: u64,
}

#[derive(Clone, Copy)]
enum State {
    Code,
    Slash,
    LineComment,
    Block { depth: u64, previous: u8 },
    PythonOpen { quote: u8, count: u8 },
    Quoted { quote: u8, escaped: bool },
    Triple { quote: u8, run: u8, escaped: bool },
    Backtick,
    CppOpen(usize),
    CppRaw { len: usize, matched: usize },
    RustPrefix,
    RustRawOpen { hashes: u8 },
    RustRaw { hashes: u8, matched: Option<u8> },
    RustApostrophe,
    RustCharOrLifetime { continuation: u8 },
}

const fn blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | 0x0b | 0x0c)
}

fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

pub struct Scanner<F> {
    language: Language,
    state: State,
    lines: Lines,
    physical: u64,
    opener: u64,
    line_has_bytes: bool,
    line_nonblank: bool,
    line_code: bool,
    delayed_cr: bool,
    previous: u8,
    delimiter: [u8; 18],
    diagnostic: F,
}

impl<F: FnMut(u64, &'static str)> Scanner<F> {
    pub fn new(language: Language, diagnostic: F) -> Self {
        Self {
            language,
            state: State::Code,
            lines: Lines::default(),
            physical: 0,
            opener: 1,
            line_has_bytes: false,
            line_nonblank: false,
            line_code: false,
            delayed_cr: false,
            previous: 0,
            delimiter: [0; 18],
            diagnostic,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.delayed_cr {
                if byte != b'\n' {
                    self.source(b'\r');
                }
                self.delayed_cr = false;
            }
            match byte {
                b'\r' => self.delayed_cr = true,
                b'\n' => self.end_line(),
                _ => self.source(byte),
            }
        }
    }

    pub fn finish(mut self) -> Lines {
        if self.delayed_cr {
            self.source(b'\r');
        }
        if self.line_has_bytes {
            self.end_line();
        }
        match self.state {
            State::Block { .. } => self.report("unterminated block comment"),
            State::Quoted { .. }
            | State::Triple { .. }
            | State::CppRaw { .. }
            | State::Backtick
            | State::RustRaw { .. } => self.report("unterminated string"),
            _ => {}
        }
        self.lines
    }

    fn report(&mut self, message: &'static str) {
        (self.diagnostic)(self.opener, message);
    }

    fn end_line(&mut self) {
        self.state = match self.state {
            State::Slash => {
                self.line_code = true;
                State::Code
            }
            State::Block { depth, .. } => State::Block { depth, previous: 0 },
            State::Triple { quote, .. } => State::Triple {
                quote,
                run: 0,
                escaped: false,
            },
            State::RustRaw { hashes, .. } => State::RustRaw {
                hashes,
                matched: None,
            },
            State::Backtick => State::Backtick,
            State::CppRaw { len, .. } => State::CppRaw { len, matched: 0 },
            State::Quoted { quote, escaped }
                if quote == b'`'
                    || (self.language == Language::Rust && quote == b'"')
                    || (matches!(
                        self.language,
                        Language::Python | Language::Cpp | Language::JavaScript
                    ) && escaped) =>
            {
                State::Quoted {
                    quote,
                    escaped: false,
                }
            }
            State::Quoted { .. } | State::RustApostrophe | State::PythonOpen { count: 1, .. } => {
                self.report("unterminated string");
                State::Code
            }
            _ => State::Code,
        };
        if !self.line_nonblank {
            self.lines.blank += 1;
        } else if self.line_code {
            self.lines.code += 1;
        } else {
            self.lines.comment += 1;
        }
        self.physical += 1;
        self.line_has_bytes = false;
        self.line_nonblank = false;
        self.line_code = false;
        self.previous = 0;
    }

    fn source(&mut self, byte: u8) {
        self.line_has_bytes = true;
        self.line_nonblank |= !blank(byte);
        let previous = self.previous;
        self.previous = byte;
        loop {
            self.state = match self.state {
                State::Code => match (self.language, byte) {
                    (Language::Python, b'#') => State::LineComment,
                    (lang, b'/') if lang != Language::Python => State::Slash,
                    (Language::Python, b'"' | b'\'') => {
                        self.begin_literal();
                        State::PythonOpen {
                            quote: byte,
                            count: 1,
                        }
                    }
                    (Language::Cpp, b'\'') if previous.is_ascii_hexdigit() => State::Code,
                    (Language::Cpp, b'"') if previous == b'R' => {
                        self.begin_literal();
                        self.delimiter[0] = b')';
                        State::CppOpen(1)
                    }
                    (Language::Rust, b'\'') => {
                        self.begin_literal();
                        State::RustApostrophe
                    }
                    (Language::Go, b'`') => {
                        self.begin_literal();
                        State::Backtick
                    }
                    (Language::Rust, b'r') if !identifier_byte(previous) => {
                        self.begin_literal();
                        State::RustRawOpen { hashes: 0 }
                    }
                    (Language::Rust, b'b' | b'c') if !identifier_byte(previous) => {
                        self.begin_literal();
                        State::RustPrefix
                    }
                    (Language::JavaScript, b'`') | (_, b'"' | b'\'') => {
                        self.begin_literal();
                        State::Quoted {
                            quote: byte,
                            escaped: false,
                        }
                    }
                    _ => {
                        self.line_code |= !blank(byte);
                        State::Code
                    }
                },
                State::Slash => match byte {
                    b'/' => State::LineComment,
                    b'*' => {
                        self.opener = self.physical + 1;
                        State::Block {
                            depth: 1,
                            previous: 0,
                        }
                    }
                    _ => {
                        self.line_code = true;
                        self.state = State::Code;
                        continue;
                    }
                },
                State::LineComment => State::LineComment,
                // A C++ raw literal closes with ')' + up to 16 delimiter bytes + '"'.
                State::CppOpen(n) if byte == b'(' => {
                    self.delimiter[n] = b'"';
                    State::CppRaw {
                        len: n + 1,
                        matched: 0,
                    }
                }
                State::CppOpen(n) if n < 17 && !blank(byte) && byte != b')' && byte != b'\\' => {
                    self.delimiter[n] = byte;
                    State::CppOpen(n + 1)
                }
                State::CppOpen(_) => {
                    self.state = State::Quoted {
                        quote: b'"',
                        escaped: false,
                    };
                    continue;
                }
                State::CppRaw { len, matched } => {
                    self.line_code |= !blank(byte);
                    let matched = if byte == self.delimiter[matched] {
                        matched + 1
                    } else {
                        usize::from(byte == b')')
                    };
                    if matched == len {
                        State::Code
                    } else {
                        State::CppRaw { len, matched }
                    }
                }
                State::Block { depth, previous } => match (previous, byte) {
                    (b'*', b'/') if depth == 1 => State::Code,
                    (b'*', b'/') => State::Block {
                        depth: depth - 1,
                        previous: 0,
                    },
                    (b'/', b'*') if self.language == Language::Rust => State::Block {
                        depth: depth + 1,
                        previous: 0,
                    },
                    _ => State::Block {
                        depth,
                        previous: byte,
                    },
                },
                State::PythonOpen { quote, count } if byte == quote => {
                    if count == 2 {
                        State::Triple {
                            quote,
                            run: 0,
                            escaped: false,
                        }
                    } else {
                        State::PythonOpen {
                            quote,
                            count: count + 1,
                        }
                    }
                }
                State::PythonOpen { quote, count } => {
                    self.state = if count == 1 {
                        State::Quoted {
                            quote,
                            escaped: false,
                        }
                    } else {
                        State::Code
                    };
                    continue;
                }
                State::Quoted { quote, escaped } => {
                    self.line_code |= !blank(byte);
                    if !escaped && byte == quote {
                        State::Code
                    } else {
                        State::Quoted {
                            quote,
                            escaped: !escaped && byte == b'\\',
                        }
                    }
                }
                State::Triple {
                    quote,
                    run,
                    escaped,
                } => {
                    self.line_code |= !blank(byte);
                    if !escaped && byte == quote && run == 2 {
                        State::Code
                    } else {
                        State::Triple {
                            quote,
                            run: if !escaped && byte == quote {
                                run + 1
                            } else {
                                0
                            },
                            escaped: !escaped && byte == b'\\',
                        }
                    }
                }
                State::Backtick => {
                    self.line_code |= !blank(byte);
                    if byte == b'`' {
                        State::Code
                    } else {
                        State::Backtick
                    }
                }
                State::RustPrefix if byte == b'r' => State::RustRawOpen { hashes: 0 },
                State::RustRawOpen { hashes } if byte == b'#' && hashes < u8::MAX => {
                    State::RustRawOpen { hashes: hashes + 1 }
                }
                State::RustRawOpen { hashes } if byte == b'"' => State::RustRaw {
                    hashes,
                    matched: None,
                },
                State::RustPrefix | State::RustRawOpen { .. } => {
                    self.state = State::Code;
                    continue;
                }
                State::RustRaw { hashes, matched } => {
                    self.line_code |= !blank(byte);
                    match (byte, matched) {
                        (b'"', _) if hashes == 0 => State::Code,
                        (b'"', _) => State::RustRaw {
                            hashes,
                            matched: Some(0),
                        },
                        (b'#', Some(count)) if count + 1 == hashes => State::Code,
                        (b'#', Some(count)) => State::RustRaw {
                            hashes,
                            matched: Some(count + 1),
                        },
                        _ => State::RustRaw {
                            hashes,
                            matched: None,
                        },
                    }
                }
                State::RustApostrophe if identifier_byte(byte) && !byte.is_ascii_digit() => {
                    let continuation = match byte {
                        0xc2..=0xdf => 1,
                        0xe0..=0xef => 2,
                        0xf0..=0xf4 => 3,
                        _ => 0,
                    };
                    State::RustCharOrLifetime { continuation }
                }
                State::RustApostrophe => {
                    self.state = State::Quoted {
                        quote: b'\'',
                        escaped: false,
                    };
                    continue;
                }
                State::RustCharOrLifetime { continuation } => {
                    if byte == b'\'' {
                        State::Code
                    } else if continuation > 0 && (0x80..=0xbf).contains(&byte) {
                        State::RustCharOrLifetime {
                            continuation: continuation - 1,
                        }
                    } else {
                        self.state = State::Code;
                        continue;
                    }
                }
            };
            break;
        }
    }

    fn begin_literal(&mut self) {
        self.opener = self.physical + 1;
        self.line_code = true;
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, Lines, Scanner};

    fn test_scan<'a>(
        language: Language,
        chunks: impl IntoIterator<Item = &'a [u8]>,
    ) -> (Lines, Vec<(u64, &'static str)>) {
        let mut diagnostics = Vec::new();
        let mut scanner = Scanner::new(language, |line, message| {
            diagnostics.push((line, message));
        });
        for part in chunks {
            scanner.feed(part);
        }
        (scanner.finish(), diagnostics)
    }

    fn assert_splits(
        language: Language,
        input: &[u8],
        counts: [u64; 3],
        diagnostics: &[(u64, &'static str)],
    ) {
        let [code, comment, blank] = counts;
        let expected = (
            Lines {
                code,
                comment,
                blank,
            },
            diagnostics.to_vec(),
        );
        assert_eq!(test_scan(language, [input]), expected);
        assert_eq!(test_scan(language, input.chunks(1)), expected);
        for at in 0..=input.len() {
            assert_eq!(test_scan(language, [&input[..at], &input[at..]]), expected);
        }
    }

    #[test]
    fn splits_agree_with_reviewed_counts() {
        assert_splits(
            Language::Cpp,
            b"auto n = 250'000;\n// note\n",
            [1, 1, 0],
            &[],
        );
        assert_splits(
            Language::Cpp,
            b"R\"tag(\n// data\n\n)tag\";\n// note",
            [3, 1, 1],
            &[],
        );
        assert_splits(Language::Cpp, b"\"hello\\\r\n// world\"", [2, 0, 0], &[]);
        assert_splits(
            Language::JavaScript,
            b"const t = `a\\`b`;\n// ok",
            [1, 1, 0],
            &[],
        );
        assert_splits(Language::JavaScript, b"`a\n// b`\n// ok", [2, 1, 0], &[]);
        assert_splits(Language::Go, b"`a\\`\n// ok", [1, 1, 0], &[]);
        assert_splits(Language::Go, b"", [0, 0, 0], &[]);
        assert_splits(Language::Go, b"\t\r\n// end", [0, 1, 1], &[]);
        assert_splits(Language::Go, b"/\r\n/", [2, 0, 0], &[]);
        assert_splits(Language::Go, b"\r", [0, 0, 1], &[]);
        assert_splits(
            Language::Go,
            b"var s = \"https://example.test/a\\\"b\" // note\n`/*\n      \n*/`",
            [3, 0, 1],
            &[],
        );
        assert_splits(Language::C, b"/* opening\n\n*/\n", [0, 2, 1], &[]);
        assert_splits(
            Language::C,
            b"/* open\r\n\t",
            [0, 1, 1],
            &[(1, "unterminated block comment")],
        );
        assert_splits(
            Language::Rust,
            b"/* outer /* inner */ tail */\nfn f<'a>(s: &'a str) {}\n",
            [1, 1, 0],
            &[],
        );
        assert_splits(
            Language::Rust,
            "let c = '雪';\n'0\n// after the unterminated char literal".as_bytes(),
            [2, 1, 0],
            &[(2, "unterminated string")],
        );
        assert_splits(
            Language::Rust,
            b"r##\"start\r\n  \r\n\"# // text\n\"## // comment\nb'/'\n",
            [4, 0, 1],
            &[],
        );
        assert_splits(
            Language::Python,
            b"# comment\n\"\"\"doc\n# text\"\"\"\n'x\\\r\n# string' # comment",
            [4, 1, 0],
            &[],
        );
        assert_splits(
            Language::Python,
            b"'open\n# comment\n\"\n",
            [2, 1, 0],
            &[(1, "unterminated string"), (3, "unterminated string")],
        );
    }

    #[test]
    fn randomized_chunk_partitions_preserve_scanner_state() {
        let mut seed = 0x4c0c_c0de_u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize
        };
        let alphabet = b"\n/*\r '\\#rxxx`\"\t\xff";
        for language in Language::ALL {
            for _ in 0..128 {
                let input: Vec<u8> = (0..256)
                    .map(|_| alphabet[random() % alphabet.len()])
                    .collect();
                let expected = test_scan(language, [&input[..]]);
                let mut offset = 0;
                let chunks = std::iter::from_fn(|| {
                    if offset == input.len() {
                        return None;
                    }
                    let end = (offset + 1 + random() % 17).min(input.len());
                    let chunk = &input[offset..end];
                    offset = end;
                    Some(chunk)
                });
                assert_eq!(test_scan(language, chunks), expected);
                let physical = input.iter().filter(|&&b| b == b'\n').count()
                    + usize::from(input.last() != Some(&b'\n'));
                let lines = expected.0;
                assert_eq!(lines.code + lines.comment + lines.blank, physical as u64);
            }
        }
    }

    #[test]
    fn very_long_line_is_counted_once() {
        let mut scanner = Scanner::new(Language::Go, |_, diagnostic| panic!("{diagnostic}"));
        let chunk = [b'x'; 64 << 10];
        for _ in 0..256 {
            scanner.feed(&chunk);
        }
        assert_eq!(
            scanner.finish(),
            Lines {
                code: 1,
                comment: 0,
                blank: 0
            }
        );
    }
}
