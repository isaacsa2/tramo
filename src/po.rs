//! gettext's `.po` files: the translations in `locales/`. Read by build.rs, which packs them into
//! the program, and by the program for a translator's own copy.

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Entry {
    pub context: String,
    pub english: String,
    pub text: String,
    /// Marked "fuzzy": the English changed, a translator has to look at it.
    pub fuzzy: bool,
}

impl Entry {
    pub fn usable(&self) -> bool {
        !self.text.is_empty() && !self.fuzzy
    }
}

/// The entries of a file, without its header.
pub fn parse(src: &str) -> Result<Vec<Entry>, String> {
    #[derive(PartialEq, PartialOrd, Clone, Copy)]
    enum Field {
        None,
        Context,
        English,
        Text,
    }
    let mut out = Vec::new();
    let mut e = Entry::default();
    let mut at = Field::None;
    let mut finish = |e: &mut Entry, at: &mut Field| {
        if *at == Field::Text {
            let done = std::mem::take(e);
            if !done.english.is_empty() {
                out.push(done);
            }
            *at = Field::None;
        }
    };
    for (n, line) in src.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            finish(&mut e, &mut at);
            continue;
        }
        if line.starts_with('#') {
            finish(&mut e, &mut at);
            e.fuzzy |= line.starts_with("#,") && line.contains("fuzzy");
            continue;
        }
        let (word, rest) = if line.starts_with('"') { ("", line) } else { line.split_once(char::is_whitespace).unwrap_or((line, "")) };
        let field = match word {
            "" => at,
            "msgctxt" => Field::Context,
            "msgid" => Field::English,
            "msgstr" => Field::Text,
            w => return Err(format!("line {}: {w} is not known here", n + 1)),
        };
        if !word.is_empty() && field <= at {
            finish(&mut e, &mut at);
        }
        at = field;
        let text = rest.trim().strip_prefix('"').and_then(|t| t.strip_suffix('"')).ok_or_else(|| format!("line {}: a text in quotes is expected", n + 1))?;
        match at {
            Field::None => return Err(format!("line {}: a text that belongs to nothing", n + 1)),
            Field::Context => unescape(text, &mut e.context),
            Field::English => unescape(text, &mut e.english),
            Field::Text => unescape(text, &mut e.text),
        }
    }
    finish(&mut e, &mut at);
    Ok(out)
}

fn unescape(s: &str, out: &mut String) {
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (c, c == '\\') {
            (_, true) => match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            },
            (c, false) => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_as_poedit_writes_it() {
        let src = "msgid \"\"\nmsgstr \"\"\n\"Language: pt_BR\\n\"\n\n#. note\n#: src/a.rs\n#, fuzzy, c-format\n#| msgid \"Old\"\nmsgctxt \"verb\"\nmsgid \"\"\n\"Say \\\"hi\\\" \"\n\"now\\n\"\nmsgstr \"\"\n\"Diga \"\n\"já\"\nmsgid \"Save\"\nmsgstr \"Salvar\"\n#~ msgid \"Gone\"\n#~ msgstr \"Foi\"\n";
        let e = parse(src).unwrap();
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(e[0], Entry { context: "verb".into(), english: "Say \"hi\" now\n".into(), text: "Diga já".into(), fuzzy: true });
        assert!(!e[0].usable());
        assert_eq!(e[1], Entry { english: "Save".into(), text: "Salvar".into(), ..Default::default() });
    }

    #[test]
    fn a_broken_file_is_told_with_its_line() {
        assert!(parse("msgid \"a\"\nmsgstr \"b").unwrap_err().contains("line 2"));
        assert!(parse("\"a\"").is_err());
        assert!(parse("hello").is_err());
    }
}
