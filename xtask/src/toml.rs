//! The part of TOML that our own files use: tables, lists of tables, text, lists, and true or false. Anything else
//! is refused, with its line, and never guessed at.
use fos_json::{Map, Value};

pub fn read(text: &str) -> Result<Value, String> {
    let mut p = Parser { all: text, at: 0 };
    p.file().map_err(|why| format!("line {}: {why}", 1 + text[..p.at].matches('\n').count()))
}

struct Parser<'a> {
    all: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.all[self.at..]
    }

    fn take(&mut self, what: &str) -> bool {
        let is_next = self.rest().starts_with(what);
        if is_next {
            self.at += what.len();
        }
        is_next
    }

    fn needs(&mut self, what: &str) -> Result<(), String> {
        if self.take(what) { Ok(()) } else { Err(format!("{what} is missing")) }
    }

    fn up_to(&mut self, is_end: impl Fn(char) -> bool) -> &'a str {
        let part = self.rest().split(is_end).next().unwrap_or("");
        self.at += part.len();
        part
    }

    fn skip_spaces(&mut self) {
        self.up_to(|c| c != ' ' && c != '\t');
    }

    fn skip_lines_and_comments(&mut self) {
        loop {
            self.up_to(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
            if !self.rest().starts_with('#') {
                return;
            }
            self.up_to(|c| c == '\n');
        }
    }

    fn ends_the_line(&mut self) -> Result<(), String> {
        self.skip_spaces();
        if self.rest().starts_with('#') {
            self.up_to(|c| c == '\n');
        }
        if self.rest().is_empty() || self.take("\n") || self.take("\r\n") { Ok(()) } else { Err("something follows that doesn't belong there".into()) }
    }

    fn name(&mut self) -> Result<String, String> {
        let name = self.up_to(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        if name.is_empty() { Err("a name is missing, and only letters, digits, - and _ can be in one".into()) } else { Ok(name.into()) }
    }

    fn file(&mut self) -> Result<Value, String> {
        let mut all = Map::new();
        self.fields(&mut all)?;
        while self.take("[") {
            let is_one_of_a_list = self.take("[");
            let name = self.name()?;
            self.needs(if is_one_of_a_list { "]]" } else { "]" })?;
            self.ends_the_line()?;
            let mut table = Map::new();
            self.fields(&mut table)?;
            let table = Value::Object(table);
            match all.get_mut(&name) {
                None => drop(all.insert(name, if is_one_of_a_list { Value::Array(vec![table]) } else { table })),
                Some(Value::Array(list)) if is_one_of_a_list && !list.is_empty() && list.iter().all(Value::is_object) => list.push(table),
                Some(_) => return Err(format!("{name} is there already")),
            }
        }
        if self.rest().is_empty() { Ok(Value::Object(all)) } else { Err("this makes no sense".into()) }
    }

    fn fields(&mut self, of: &mut Map) -> Result<(), String> {
        loop {
            self.skip_lines_and_comments();
            if self.rest().is_empty() || self.rest().starts_with('[') {
                return Ok(());
            }
            let name = self.name()?;
            self.skip_spaces();
            self.needs("=")?;
            self.skip_spaces();
            let value = self.value()?;
            if of.contains_key(&name) {
                return Err(format!("{name} is there already"));
            }
            of.insert(name, value);
            self.ends_the_line()?;
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        if self.take("[") {
            return self.list();
        }
        if self.take("true") {
            return Ok(Value::Bool(true));
        }
        if self.take("false") {
            return Ok(Value::Bool(false));
        }
        for quotes in ["\"\"\"", "'''", "\"", "'"] {
            if self.take(quotes) {
                return self.text(quotes).map(Value::String);
            }
        }
        Err("only text, a list, true or false can be here".into())
    }

    fn list(&mut self) -> Result<Value, String> {
        let mut all = vec![];
        loop {
            self.skip_lines_and_comments();
            if self.take("]") {
                return Ok(Value::Array(all));
            }
            all.push(self.value()?);
            self.skip_lines_and_comments();
            if !self.take(",") {
                self.needs("]")?;
                return Ok(Value::Array(all));
            }
        }
    }

    fn text(&mut self, quotes: &str) -> Result<String, String> {
        let has_lines = quotes.len() == 3;
        let has_escapes = quotes.starts_with('"');
        if has_lines && !self.take("\n") {
            self.take("\r\n");
        }
        let mut out = String::new();
        loop {
            out += self.up_to(|c| quotes.starts_with(c) || c == '\\' && has_escapes || c == '\n' && !has_lines);
            if self.take(quotes) {
                let quote = &quotes[..1];
                let may_end_with_quotes_of_its_own = if has_lines { 2 } else { 0 };
                for _ in 0..may_end_with_quotes_of_its_own {
                    if self.take(quote) {
                        out += quote;
                    }
                }
                return Ok(out);
            }
            if self.take("\\") {
                self.escaped(has_lines, &mut out)?;
            } else if has_lines && self.take(&quotes[..1]) {
                out += &quotes[..1];
            } else {
                return Err("this text has no end".into());
            }
        }
    }

    fn escaped(&mut self, has_lines: bool, out: &mut String) -> Result<(), String> {
        if has_lines && self.rest().trim_start_matches([' ', '\t', '\r']).starts_with('\n') {
            self.up_to(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
            return Ok(());
        }
        for (short, meant) in [("n", '\n'), ("t", '\t'), ("r", '\r'), ("b", '\u{8}'), ("f", '\u{c}'), ("\"", '"'), ("\\", '\\')] {
            if self.take(short) {
                out.push(meant);
                return Ok(());
            }
        }
        let digits = if self.take("u") { 4 } else if self.take("U") { 8 } else { return Err("nobody knows what this \\ means".into()) };
        let number = self.rest().get(..digits).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        let letter = number.and_then(|d| char::from_u32(u32::from_str_radix(d, 16).ok()?)).ok_or("that number is no letter")?;
        self.at += digits;
        out.push(letter);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use fos_json::json;

    #[test]
    fn reads_all_that_our_files_use() {
        let text = r#"
# A comment
top = true # and one behind

[a-b]
uses = []
pure = false
list = [ # which has
    "one", 'two\n', # comments
    ["three"]
]

[[rule]]
code = '''
  keeps 'its' \ spaces
''''
text = "\"a\"\tb\\ \u00e9 \U0001F600 # no comment"
[[rule]]
code = """
one \
    line, "quoted" """"
"#;
        let wanted = json!({
            "top": true,
            "a-b": {"uses": [], "pure": false, "list": ["one", "two\\n", ["three"]]},
            "rule": [
                {"code": "  keeps 'its' \\ spaces\n'", "text": "\"a\"\tb\\ é 😀 # no comment"},
                {"code": "one line, \"quoted\" \""},
            ],
        });
        assert_eq!(read(text).unwrap(), wanted);
        assert_eq!(read(&text.replace('\n', "\r\n")).unwrap()["rule"][1], wanted["rule"][1]);
        assert_eq!(read("").unwrap(), json!({}));
    }

    #[test]
    fn refuses_the_rest_and_says_where() {
        for wrong in [
            "a = 1", "a = 1979-05-27", "a.b = true", "a = {b = true}", "a = \"open", "a = \"two\nlines\"", "a = '''open''", "a = \"\\x\"", "a = \"\\ud800\"", "a = \"\\u12\"",
            "a = [true", "a = [true true]", "a = [,]", "a = true b = true", "a = trueish", "a", "a =", "= true", "[a", "[a]]", "[[a]", "[[a] ]", "[a.b]", "[]", "[a] b = true",
            "a = true\na = true", "[a]\n[a]", "[a]\n[[a]]", "[[a]]\n[a]", "a = []\n[[a]]\n[[a]]x", "\"a\" = true", "é = true", "a = \"é\" é",
        ] {
            let why = read(&format!("# first\n{wrong}")).expect_err(wrong);
            assert!(why.starts_with("line "), "{wrong}: {why}");
        }
        assert!(read("a = true\n\nb = 5\n").unwrap_err().starts_with("line 3: "));
    }
}
