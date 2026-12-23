//! Reads CSV (RFC 4180), strictly. Most readers take a quote that is not closed as a part of the text, and then make
//! one row of several, so that prompts go missing without a word. No error has the text of a cell.

/// The cells of each row, with the line on which it starts. Empty lines are left out.
pub(super) struct Records<'a> {
    rest: &'a str,
    line: usize,
}

impl Iterator for Records<'_> {
    type Item = (usize, Result<Vec<String>, String>);

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(rest) = after_line_break(self.rest) {
            self.rest = rest;
            self.line += 1;
        }
        if self.rest.is_empty() {
            return None;
        }
        let line = self.line;
        let mut cells = Vec::new();
        loop {
            match self.cell() {
                Ok(cell) => cells.push(cell),
                Err(why) => return Some((line, Err(why.into()))),
            }
            if let Some(rest) = self.rest.strip_prefix(',') {
                self.rest = rest;
            } else {
                // `cell` stops only at a comma, a line break or the end.
                if let Some(rest) = after_line_break(self.rest) {
                    self.rest = rest;
                    self.line += 1;
                }
                return Some((line, Ok(cells)));
            }
        }
    }
}

impl<'a> Records<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            // Spreadsheet programs write a byte order mark.
            rest: text.strip_prefix('\u{feff}').unwrap_or(text),
            line: 1,
        }
    }
}

impl Records<'_> {
    fn cell(&mut self) -> Result<String, &'static str> {
        const ENDS: &[char] = &[',', '\n', '\r'];
        let Some(mut rest) = self.rest.strip_prefix('"') else {
            let end = self.rest.find(ENDS).unwrap_or(self.rest.len());
            let (cell, rest) = self.rest.split_at(end);
            self.rest = rest;
            if cell.contains('"') {
                return Err(
                    "a cell with a quote in it has to be in double quotes, with each quote doubled",
                );
            }
            return self.ended().map(|()| cell.into());
        };
        let mut cell = String::new();
        loop {
            let end = rest.find('"');
            let end = end.ok_or("a double quote opens a cell, and nothing closes it")?;
            cell.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix('"') {
                Some(after) => {
                    cell.push('"');
                    rest = after;
                }
                None => break,
            }
        }
        self.line += cell.matches('\n').count();
        self.rest = rest;
        if !(rest.is_empty() || rest.starts_with(ENDS)) {
            return Err(
                "there is text after the double quote that closes a cell, or a quote in it is not doubled",
            );
        }
        self.ended().map(|()| cell)
    }

    /// Fails at a carriage return that ends no line.
    fn ended(&self) -> Result<(), &'static str> {
        if self.rest.starts_with('\r') && after_line_break(self.rest).is_none() {
            return Err("it has a line break of an old kind, a carriage return alone");
        }
        Ok(())
    }
}

fn after_line_break(text: &str) -> Option<&str> {
    text.strip_prefix('\n')
        .or_else(|| text.strip_prefix("\r\n"))
}
