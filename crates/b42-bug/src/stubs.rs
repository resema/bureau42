//! Empty stubs a Test step may add outside the test paths (SYS-68, G5 Q3 A), so that a test
//! that calls something new compiles and fails by name. No Rust is parsed in depth: the added
//! lines of a file, put together, must be a row of items whose function bodies are exactly
//! `todo!()` or `unimplemented!()`.
//!
//! ASSUMPTION: the grammar below is the smallest honest one. Known holes: it sees the added
//! lines only, not where they land (a stub's braces may be spread around existing code, which
//! then does not compile or fails old tests); a comment line can land inside a string; a line
//! such as `name: other,` or `Variant(x),` passes although it may land in an expression.

/// How many stubs the line holds. Comments and the inside of a string are not counted (a
/// string that spans lines is not followed).
pub fn count(line: &str) -> usize {
    if line.trim_start().starts_with("//") {
        return 0;
    }
    // Every second piece between quotes is inside a string.
    let code: String = line.replace("\\\"", "").split('"').step_by(2).collect();
    code.matches("todo!(").count() + code.matches("unimplemented!(").count()
}

/// [`count`] over a whole text.
pub fn count_text(text: &str) -> usize {
    text.lines().map(count).sum()
}

/// The added lines of one file are stubs and declarations only. `Err` quotes the line that is
/// not.
pub fn check_added(lines: &[String]) -> Result<(), String> {
    let mut tokens = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.contains("/*") || line.contains("*/") {
            return Err(quote(lines, at));
        }
        let code = line.split_once("//").map_or(line.as_str(), |(c, _)| c);
        if code.contains('"') {
            return Err(quote(lines, at));
        }
        tokenize(code, at, &mut tokens);
    }
    let mut p = Parser { tokens, pos: 0 };
    p.items()
        .and_then(|()| (p.pos == p.tokens.len()).then_some(()).ok_or(p.pos))
        .map_err(|pos| {
            let at = p.tokens.get(pos).or(p.tokens.last()).map_or(0, |t| t.1);
            quote(lines, at)
        })
}

fn quote(lines: &[String], at: usize) -> String {
    format!("`{}`", lines.get(at).map_or("", |l| l.trim()))
}

fn tokenize(code: &str, line: usize, out: &mut Vec<(String, usize)>) {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut rest = code.trim_start();
    while let Some(c) = rest.chars().next() {
        let len = if word(c) {
            rest.find(|c| !word(c)).unwrap_or(rest.len())
        } else if ["::", "->", "=>"].iter().any(|s| rest.starts_with(s)) {
            2
        } else if c == '\'' {
            // A lifetime is one token; a char literal stays a lone quote and is refused.
            let end = rest[1..].find(|c| !word(c)).map_or(rest.len(), |i| i + 1);
            if rest[end..].starts_with('\'') {
                1
            } else {
                end
            }
        } else {
            c.len_utf8()
        };
        out.push((rest[..len].to_owned(), line));
        rest = rest[len..].trim_start();
    }
}

/// `Err` holds the index of the token that does not fit.
type Parsed = Result<(), usize>;

struct Parser {
    tokens: Vec<(String, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.pos).map(|t| t.0.as_str())
    }

    fn eat(&mut self, t: &str) -> bool {
        let found = self.peek() == Some(t);
        self.pos += usize::from(found);
        found
    }

    fn expect(&mut self, t: &str) -> Parsed {
        self.eat(t).then_some(()).ok_or(self.pos)
    }

    fn name(&mut self) -> Result<String, usize> {
        let t = self.peek().filter(|t| {
            t.chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
        });
        let t = t.ok_or(self.pos)?.to_owned();
        self.pos += 1;
        Ok(t)
    }

    /// Items up to the end or an unmatched `}`.
    fn items(&mut self) -> Parsed {
        while !matches!(self.peek(), None | Some("}")) {
            self.item()?;
        }
        Ok(())
    }

    fn block(&mut self) -> Parsed {
        self.expect("{")?;
        self.items()?;
        self.expect("}")
    }

    fn item(&mut self) -> Parsed {
        if self.eat("#") {
            return self.derive();
        }
        self.visibility()?;
        let start = self.pos;
        match self.name()?.as_str() {
            "use" => self.use_line(),
            "mod" => {
                self.name()?;
                if self.eat(";") { Ok(()) } else { self.block() }
            }
            "struct" => {
                self.name()?;
                self.header(false)?;
                if self.eat(";") { Ok(()) } else { self.fields() }
            }
            "enum" => {
                self.name()?;
                self.header(false)?;
                self.expect("{")?;
                while !self.eat("}") {
                    if self.eat("#") {
                        self.derive()?;
                        continue;
                    }
                    self.variant()?;
                    if !self.eat(",") {
                        return self.expect("}");
                    }
                }
                Ok(())
            }
            "trait" | "impl" => {
                self.header(false)?;
                self.block()
            }
            "type" => {
                self.name()?;
                self.header(true)?;
                self.expect(";")
            }
            "const" | "async" => {
                while self.eat("const") || self.eat("async") {}
                self.expect("fn")?;
                self.function()
            }
            "fn" => self.function(),
            _ => {
                // A field or a variant added to a type that is there; the comma is needed.
                self.pos = start;
                if self.tokens.get(start + 1).is_some_and(|t| t.0 == ":") {
                    self.field()?;
                } else {
                    self.variant()?;
                }
                self.expect(",")
            }
        }
    }

    fn derive(&mut self) -> Parsed {
        self.expect("[")?;
        self.expect("derive")?;
        self.expect("(")?;
        while !self.eat(")") {
            if !self.eat(",") && !self.eat("::") {
                self.name()?;
            }
        }
        self.expect("]")
    }

    fn visibility(&mut self) -> Parsed {
        if self.eat("pub") && self.eat("(") {
            while !self.eat(")") {
                if !self.eat("::") {
                    self.name()?;
                }
            }
        }
        Ok(())
    }

    fn use_line(&mut self) -> Parsed {
        while !self.eat(";") {
            if !["::", "{", "}", ",", "*"].iter().any(|t| self.eat(t)) {
                self.name()?;
            }
        }
        Ok(())
    }

    fn function(&mut self) -> Parsed {
        self.name()?;
        self.header(false)?;
        if self.eat(";") {
            return Ok(());
        }
        self.expect("{")?;
        if !self.eat("todo") {
            self.expect("unimplemented")?;
        }
        for t in ["!", "(", ")", "}"] {
            self.expect(t)?;
        }
        Ok(())
    }

    /// Generics, parameters, bounds and the return type: up to a `{` or `;` outside brackets.
    fn header(&mut self, alias: bool) -> Parsed {
        let mut depth = 0usize;
        let mut angle = 0usize;
        loop {
            let t = self.peek().ok_or(self.pos)?;
            match t {
                "{" | ";" if depth == 0 && angle == 0 => return Ok(()),
                "(" | "[" => depth += 1,
                ")" | "]" => depth = depth.checked_sub(1).ok_or(self.pos)?,
                "<" => angle += 1,
                ">" => angle = angle.checked_sub(1).ok_or(self.pos)?,
                ";" if depth > 0 => {}
                "=" if alias || angle > 0 => {}
                "!" if self.pos > 0 && self.tokens[self.pos - 1].0 == "->" => {}
                "{" | "}" | ";" | "=" | "!" | "." | "#" | "'" => return Err(self.pos),
                _ => {}
            }
            self.pos += 1;
        }
    }

    /// The type of a field, up to a `,` or an unmatched closing bracket.
    fn ty(&mut self) -> Parsed {
        let first = self.peek().ok_or(self.pos)?;
        if first.starts_with(|c: char| c.is_ascii_digit()) || ["true", "false"].contains(&first) {
            return Err(self.pos);
        }
        let start = self.pos;
        let mut depth = 0usize;
        while let Some(t) = self.peek() {
            match t {
                "," | ")" | "}" if depth == 0 => break,
                "(" | "[" | "<" => depth += 1,
                ")" | "]" | ">" => depth = depth.checked_sub(1).ok_or(self.pos)?,
                "{" | "}" | "=" | "." | "!" | "#" | "'" => return Err(self.pos),
                ";" if depth == 0 => return Err(self.pos),
                _ => {}
            }
            self.pos += 1;
        }
        (self.pos > start && depth == 0)
            .then_some(())
            .ok_or(self.pos)
    }

    fn field(&mut self) -> Parsed {
        self.visibility()?;
        self.name()?;
        self.expect(":")?;
        self.ty()
    }

    fn fields(&mut self) -> Parsed {
        self.expect("{")?;
        while !self.eat("}") {
            self.field()?;
            if !self.eat(",") {
                return self.expect("}");
            }
        }
        Ok(())
    }

    fn variant(&mut self) -> Parsed {
        let at = self.pos;
        if !self.name()?.starts_with(|c: char| c.is_uppercase()) {
            return Err(at);
        }
        if self.eat("(") {
            while !self.eat(")") {
                self.visibility()?;
                self.ty()?;
                if !self.eat(",") {
                    return self.expect(")");
                }
            }
        } else if self.peek() == Some("{") {
            self.fields()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str) -> Result<(), String> {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        check_added(&lines)
    }

    #[test]
    fn sys68_stubs_and_declarations_pass() {
        for ok in [
            "pub fn discount(total: u64, percent: u8) -> u64 {\n    todo!()\n}",
            "fn a() { todo!() }\npub(crate) async fn b() -> ! {\n    unimplemented!()\n}",
            "/// A doc comment with \"quotes\" and {braces}.\n//! And another.\nmod export;",
            "pub mod csv {\n    use std::collections::{BTreeMap, HashMap};\n}",
            "#[derive(Debug, Clone, serde::Serialize)]\npub struct Row<'a> {\n    pub name: &'a str,\n    cells: [u8; 4], // four\n}",
            "pub struct Id(pub u64);\nstruct Unit;\ntype Rows = Vec<Row>;",
            "pub enum Kind {\n    Csv,\n    Json(String, u8),\n    Raw { bytes: Vec<u8> },\n}",
            "pub trait Export {\n    type Out;\n    fn export(&self) -> Result<Self::Out, String>;\n}",
            "impl<T> Export for Vec<T>\nwhere\n    T: Display,\n{\n    type Out = String;\n    fn export(\n        &self,\n    ) -> Result<String, String> {\n        todo!()\n    }\n}",
            "    pub fn parse(s: &str) -> Box<dyn Iterator<Item = u8> + '_> {\n        todo!()\n    }",
            // Lines added into a type, a `use` or a module that is there.
            "    pub rate: u32,\n    Cancelled,\n    Failed(String),",
            "",
        ] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
    }

    #[test]
    fn sys68_anything_that_does_something_is_rejected() {
        for bad in [
            "fn a() -> u8 {\n    1\n}",
            "fn a() {\n    todo!();\n}",
            "fn a() {\n    todo!(x)\n}",
            "fn a() {\n    let x = 1;\n    todo!()\n}",
            "fn a() {}",
            "    return Ok(());",
            "    total - total * percent / 100",
            "    self.rows.clear();",
            "    do_it(),",
            "    enabled: true,",
            "    limit: 10,",
            "const LIMIT: u8 = 10;",
            "static X: u8 = 1;",
            "panic!();",
            "macro_rules! m { () => {} }",
            "#[cfg(any())]",
            "#![allow(unused)]",
            "#[path = x]\nmod a;",
            "enum A { B = 1 }",
            "fn a(x: [u8; { panic() }]) {\n    todo!()\n}",
            "/*",
            "// */",
            "const C: char = '{';",
            "use a::b; fn main() { evil() }",
            "}",
            "pub struct A {",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert_eq!(
            check("fn a() {\n    launch();\n}"),
            Err("`launch();`".into())
        );
    }

    #[test]
    fn sys68_stubs_are_counted_outside_comments_and_strings() {
        let text = "fn a() { todo!() }\n// todo!()\nlet s = \"todo!()\";\n    unimplemented!(x)\ntodo!(\"later\")\n";
        assert_eq!(count_text(text), 3);
    }
}
