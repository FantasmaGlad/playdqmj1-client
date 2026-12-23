use core::fmt::{self, Write};

use crate::painter::{LINE_ADVANCE, Painter, Rgba, pixels};
use crate::palette::MUTED;

const SEPARATOR: &str = " | ";
const INDENT: usize = 2;

#[derive(Debug)]
pub struct TextFlow<'a> {
    painter: &'a mut Painter,
    scratch: &'a mut String,
    origin: (i32, i32),
    columns: usize,
    max_lines: usize,
    lines: usize,
    column: usize,
}

impl<'a> TextFlow<'a> {
    pub const fn new(
        painter: &'a mut Painter,
        scratch: &'a mut String,
        origin: (i32, i32),
        (columns, max_lines): (usize, usize),
    ) -> Self {
        Self {
            painter,
            scratch,
            origin,
            columns,
            max_lines,
            lines: 0,
            column: 0,
        }
    }

    pub const fn lines(&self) -> usize {
        if self.lines < self.max_lines {
            self.lines
        } else {
            self.max_lines
        }
    }

    pub const fn needed(&self) -> usize {
        self.lines
    }

    pub const fn line(&mut self) -> &mut Self {
        self.lines += 1;
        self.column = 0;
        self
    }

    pub fn item(&mut self, color: Rgba, text: fmt::Arguments<'_>) -> &mut Self {
        self.scratch.clear();
        let _ = self.scratch.write_fmt(text);
        let length = self.scratch.chars().count();
        if self.column > 0 {
            if self.column + SEPARATOR.len() + length <= self.columns {
                self.print(MUTED, None);
            } else {
                self.lines += 1;
                self.column = INDENT;
            }
        }
        self.print(color, Some(length));
        self
    }

    fn print(&mut self, color: Rgba, length: Option<usize>) {
        let text = length.map_or(SEPARATOR, |_| self.scratch.as_str());
        if self.lines <= self.max_lines {
            let origin = (
                self.origin.0 + pixels(self.column) * self.painter.advance(),
                self.origin.1 + pixels(self.lines - 1) * LINE_ADVANCE * self.painter.scale,
            );
            let left = self.columns.saturating_sub(self.column);
            self.painter
                .print(origin, left, color, format_args!("{text}"));
        }
        self.column += length.unwrap_or(SEPARATOR.len());
    }
}

pub fn first_line(text: &str, columns: usize) -> &str {
    wrapped(text, columns).next().unwrap_or_default()
}

pub fn wrapped(text: &str, columns: usize) -> impl Iterator<Item = &str> {
    let mut rest = text.trim();
    let columns = columns.max(1);
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let limit = rest
            .char_indices()
            .nth(columns)
            .map_or(rest.len(), |(index, _)| index);
        let end = if limit == rest.len() || rest[limit..].starts_with(' ') {
            limit
        } else {
            rest[..limit]
                .rfind(' ')
                .filter(|end| *end > 0)
                .unwrap_or(limit)
        };
        let (line, left) = rest.split_at(end);
        rest = left.trim_start();
        Some(line.trim_end())
    })
}
