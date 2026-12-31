use std::{collections::HashMap, sync::LazyLock};

use crate::scanner::{Language, Lines};

pub const TABLE: &str = include_str!("languages.tsv");
type Text = &'static str;
type Marker = (&'static [u8], &'static [u8]);

pub struct Rule {
    pub name: Text,
    pub native: Option<Language>,
    markers: Vec<Marker>,
}

#[derive(Default)]
struct Catalog {
    by_name: HashMap<Text, Rule>,
    aliases: HashMap<Text, Text>,
    files: HashMap<Text, Text>,
    scripts: HashMap<Text, Text>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut c = Catalog::default();
    for row in TABLE.lines() {
        let mut columns = row.split('\t');
        let name = columns.next().unwrap();
        for key in columns.next().unwrap().split_whitespace() {
            if let Some(file) = key.strip_prefix('!') {
                c.files.insert(file, name);
            } else if let Some(exe) = key.strip_prefix('@') {
                c.scripts.insert(exe, name);
            } else {
                c.aliases.insert(key, name);
            }
        }
        let syntax = columns.next().unwrap();
        let native = match name {
            "Go" => Some(Language::Go),
            "JavaScript" | "TypeScript" | "JSX" => Some(Language::JavaScript),
            "Rust" => Some(Language::Rust),
            "C++" | "C/C++ Header" | "Objective-C++" | "CUDA" | "ISPC" => Some(Language::Cpp),
            "Python" => Some(Language::Python),
            _ if syntax == "// /*~*/" => Some(Language::C),
            _ => None,
        };
        let markers = syntax
            .split_whitespace()
            .filter(|s| *s != "-")
            .map(|s| {
                let (start, end) = s.split_once('~').unwrap_or((s, ""));
                (start.as_bytes(), end.as_bytes())
            })
            .collect();
        c.by_name.insert(
            name,
            Rule {
                name,
                native,
                markers,
            },
        );
    }
    for (ext, name) in [
        ("cs", "C#"),
        ("cls", "Apex Class"),
        ("cj", "Cangjie"),
        ("v", "Verilog-SystemVerilog"),
        ("d", "D"),
        ("fs", "F#"),
        ("f", "Fortran 77"),
        ("for", "Fortran 77"),
        ("ui", "XML-Qt-GTK"),
        ("pro", "Qt Project"),
        ("jl", "Julia"),
        ("cl", "OpenCL"),
        ("m", "MATLAB"),
        ("pl", "Perl"),
        ("p6", "Raku/Prolog"),
        ("ts", "TypeScript"),
        ("sls", "SaltStack"),
        ("p", "Pascal/Pawn"),
        ("pp", "Pascal/Puppet"),
        ("inc", "PHP/Pascal/Fortran/Pawn/BitBake"),
        ("il", "SKILL/.NET IL"),
        ("conf", "Unknown/BitBake"),
    ] {
        c.aliases.insert(ext, name);
    }
    c
});

pub fn named(name: &str) -> Option<&'static Rule> {
    CATALOG.by_name.get(name)
}

pub fn filename(path: &str) -> Option<Text> {
    let file = path.rsplit('/').next()?;
    if let Some(name) = CATALOG.files.get(file) {
        return Some(*name);
    }
    if file.contains('.') {
        if let Some(name) = CATALOG.aliases.get(file) {
            return Some(*name);
        }
    }
    // Longest suffix first, e.g. foo.designer.cs before foo.cs.
    file.match_indices('.')
        .find_map(|(i, _)| CATALOG.aliases.get(&file[i + 1..]).copied())
}

pub fn detect(path: &str, prefix: &[u8]) -> Option<&'static Rule> {
    let first = prefix.split(|b| *b == b'\n').next()?;
    let text = String::from_utf8_lossy(&prefix[..prefix.len().min(2048)]);
    let has = |s: &str| text.contains(s);
    let name = match super::extension(path) {
        Some("m")
            if has("#import") || has("@interface") || has("@implementation") || has("@class") =>
        {
            "Objective-C"
        }
        Some("m") if has("#!/") && has("octave") => "Octave",
        Some("m") if has("(*") || has("BeginPackage[") => "Mathematica",
        Some("m") if has(":- module") => "Mercury",
        Some("m") if has(" ;") && (has(" SET ") || has(" WRITE ")) => "MUMPS",
        Some("p6" | "P6") if has(":-") => "Prolog",
        Some("pro") if has("PRO ") || has("FUNCTION ") => "IDL",
        Some("cj") if has("(ns ") || has("(defn ") => "Clojure",
        Some("fs" | "f" | "for") if has(": ") && has(" ;") => "Forth",
        Some("pro") if has("-keep") || has("-dontwarn") || has("-obfuscate") => "ProGuard",
        Some("pp") if has("class ") || has("=>") => "Puppet",
        Some("inc") if has("<?php") => "PHP",
        Some("inc") if has("require ") || has("inherit ") => "BitBake",
        Some("p" | "inc") if has("public ") || has("#include <") => "Pawn",
        Some("p6" | "P6") if has("use v6") || has("unit module") => "Raku",
        Some("il") if has("procedure(") => "SKILL",
        Some("ts") if has("<TS ") || has("<!DOCTYPE TS") => "Qt Linguist",
        Some("pl" | "pro") if has(":-") && !has("perl") => "Prolog",
        Some("v") if has("Require Import") || has("Theorem ") || has("Lemma ") => "Coq",
        Some("cls") if has("\\ProvidesClass") => "TeX",
        Some("cls") if has("VERSION 1.0 CLASS") => "Visual Basic",
        Some("cl" | "jl") if has("(defun ") || has("(defpackage ") => "Lisp",
        Some("cs") if has("subclass: #") => "Smalltalk",
        Some("d") if has("dtrace") => "dtrace",
        Some("pp" | "inc" | "p") if has("begin") && has("end.") => "Pascal",
        Some("il") if has(".assembly") => ".NET IL",
        Some("ui") if has("<interface") => "Glade",
        Some("conf") if has("BBPATH") || has("BBLAYERS") => "BitBake",
        _ => {
            if let Some(name) = filename(path) {
                name
            } else {
                let mut words = std::str::from_utf8(first.strip_prefix(b"#!")?)
                    .ok()?
                    .split_ascii_whitespace();
                let mut exe = words.next()?.rsplit('/').next()?;
                if exe == "env" {
                    exe = words
                        .find(|s| !s.starts_with('-') && !s.contains('='))?
                        .rsplit('/')
                        .next()?;
                }
                *CATALOG.scripts.get(exe)?
            }
        }
    };
    named(name)
}

// Keep only a delimiter-sized suffix between reads, even on a single giant line.
#[derive(Default)]
pub struct Generic {
    lines: Lines,
    block: Option<&'static [u8]>,
    quote: Option<u8>,
    escaped: bool,
    comment: bool,
    code: bool,
    nonblank: bool,
    present: bool,
}

impl Generic {
    fn end(&mut self) {
        if !self.nonblank {
            self.lines.blank += 1;
        } else if self.code {
            self.lines.code += 1;
        } else {
            self.lines.comment += 1;
        }
        self.escaped = false;
        self.quote = None;
        self.comment = false;
        self.code = false;
        self.nonblank = false;
        self.present = false;
    }

    pub fn feed(&mut self, rule: &Rule, input: &[u8], eof: bool) -> usize {
        let limit = if eof {
            input.len()
        } else {
            input.len().saturating_sub(32)
        };
        let mut i = 0;
        while i < limit {
            let tail = &input[i..];
            let b = tail[0];
            i += 1;
            if b == b'\n' {
                self.end();
                continue;
            }
            let first_column = !self.present;
            self.present = true;
            if self.comment {
                continue;
            }
            let blank = b.is_ascii_whitespace() || b == 11;
            self.nonblank |= !blank;
            let matches_marker = |marker: &[u8]| {
                tail.starts_with(marker)
                    && (rule.name != "Ruby"
                        || marker[0] != b'='
                        || (first_column
                            && tail.get(marker.len()).is_none_or(u8::is_ascii_whitespace)))
            };
            if let Some(close) = self.block {
                if matches_marker(close) {
                    self.block = None;
                    i += close.len() - 1;
                }
                continue;
            }
            if let Some(q) = self.quote {
                if self.escaped {
                    self.escaped = false;
                } else if b == b'\\' {
                    self.escaped = true;
                } else if q == b {
                    self.quote = None;
                }
                continue;
            }
            if blank {
                continue;
            }
            if let Some(&(start, end)) = rule.markers.iter().find(|(open, close)| {
                if self.code
                    && close.is_empty()
                    && !matches!(*open, b"//" | b"--" | b"#" | b";" | b"%")
                {
                    return false;
                }
                if let Some(token) = open.strip_prefix(b"^") {
                    return first_column && tail.starts_with(token);
                }
                if *open == b"REM" {
                    return tail.get(..3).is_some_and(|s| s.eq_ignore_ascii_case(open))
                        && tail.get(3).is_none_or(u8::is_ascii_whitespace);
                }
                matches_marker(open)
            }) {
                if end.is_empty() {
                    self.comment = true;
                } else {
                    self.block = Some(end);
                    i += start.len() - 1;
                }
            } else {
                self.code = true;
                if matches!(b, b'"' | b'\'' | b'`') {
                    self.quote = Some(b);
                }
            }
        }
        i
    }

    pub fn finish(mut self) -> Lines {
        if self.present {
            self.end();
        }
        self.lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_reachable() {
        assert_eq!(CATALOG.by_name.len(), TABLE.lines().count());
        assert!(CATALOG.by_name.len() >= 388);
        for row in TABLE.lines() {
            let mut fields = row.split('\t');
            let name = fields.next().unwrap();
            let rule = named(name).unwrap();
            for key in fields.next().unwrap().split_whitespace() {
                let found = if let Some(exe) = key.strip_prefix('@') {
                    detect("tool", format!("#!/usr/bin/env {exe}\n").as_bytes()).map(|r| r.name)
                } else if let Some(file) = key.strip_prefix('!') {
                    filename(file)
                } else {
                    filename(&format!("sample.{key}"))
                };
                assert!(found.and_then(named).is_some(), "{name}: {key}");
            }
            for (start, end) in &rule.markers {
                assert!(start.len() <= 32 && end.len() <= 32 && !start.is_empty());
            }
        }
    }

    #[test]
    fn ruby_block_markers_require_a_whole_word_in_column_one() {
        let input = b"x=begin\n  1\nend\n=beginning\n=begin doc\n =end\n=endless\n=end\nputs 1";
        let mut scanner = Generic::default();
        scanner.feed(named("Ruby").unwrap(), input, true);
        let lines = scanner.finish();
        assert_eq!((lines.code, lines.comment), (5, 4));
    }

    #[test]
    fn delimiters_across_reads() {
        for (name, source) in [
            ("HTML", "  <!--\n\n-->\n<body>"),
            ("Lua", "--[[\n\n]]\nx"),
            ("SQL", "/*\n\n*/\n'--'"),
            ("PowerShell", "<#\n\n#>\n$x"),
            ("Haskell", "{-\n\n-}\nx"),
        ] {
            let rule = named(name).unwrap();
            let data = format!("{}{}", " ".repeat(45), source);
            let bytes = data.as_bytes();
            for split in 0..=bytes.len() {
                let mut scanner = Generic::default();
                let used = scanner.feed(rule, &bytes[..split], false);
                scanner.feed(rule, &bytes[used..], true);
                assert_eq!(
                    scanner.finish(),
                    Lines {
                        code: 1,
                        comment: 2,
                        blank: 1
                    },
                    "{name} at {split}"
                );
            }
        }
    }
}
