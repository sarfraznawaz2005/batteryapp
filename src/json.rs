//! Reads and writes JSON the way the C# version (System.Text.Json) does, so that settings and
//! export files can go back and forth between the two.
use serde::{Serialize, de::DeserializeOwned};
use serde_json::ser::{CharEscape, Formatter, PrettyFormatter};
use std::io::{self, Write};

#[derive(Default)]
struct DotNetFormatter(PrettyFormatter<'static>);

impl Formatter for DotNetFormatter {
    /// 15 and not 15.0.
    fn write_f32<W: ?Sized + Write>(&mut self, w: &mut W, value: f32) -> io::Result<()> {
        write!(w, "{value}")
    }

    fn write_string_fragment<W: ?Sized + Write>(&mut self, w: &mut W, s: &str) -> io::Result<()> {
        for c in s.chars() {
            if c.is_ascii() && !matches!(c, '&' | '\'' | '+' | '<' | '>' | '`' | '\x7f') {
                write!(w, "{c}")?;
            } else {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(w, "\\u{unit:04X}")?;
                }
            }
        }
        Ok(())
    }

    fn write_char_escape<W: ?Sized + Write>(&mut self, w: &mut W, e: CharEscape) -> io::Result<()> {
        match e {
            CharEscape::Quote => w.write_all(b"\\u0022"),
            CharEscape::AsciiControl(byte) => write!(w, "\\u{byte:04X}"),
            other => self.0.write_char_escape(w, other),
        }
    }

    fn begin_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.0.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object_value(w)
    }
    fn end_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object_value(w)
    }
}

pub fn to_string<T: Serialize>(value: &T) -> io::Result<String> {
    let mut out = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut out,
        DotNetFormatter::default(),
    ))?;
    // Line breaks inside strings are escaped, so these are only the ones between the values.
    Ok(String::from_utf8_lossy(&out).replace('\n', "\r\n"))
}

pub fn from_str<T: DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    // Through Value first: when a name is there twice, the last one counts, as in .NET.
    serde_json::from_value(serde_json::from_str(text)?)
}

/// Reads a text file as File.ReadAllText does: without the byte order mark.
pub fn read_text(path: &std::path::Path) -> io::Result<String> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}
