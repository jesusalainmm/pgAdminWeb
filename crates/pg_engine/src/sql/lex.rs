//! Cutting SQL into tokens, well enough to tell where a statement ends: what is inside a string, a quoted name or a
//! comment is never mistaken for a keyword or a `;`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// An unquoted identifier or keyword.
    Word,
    /// `"..."`.
    Quoted,
    /// A string literal: `'...'`, `E'...'` or `$tag$...$tag$`.
    Text,
    /// A number, or a parameter such as `$1`.
    Number,
    Comment,
    /// One punctuation character.
    Symbol,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Token {
    pub kind: Kind,
    /// Byte offsets into the script.
    pub start: usize,
    pub end: usize,
}

/// The tokens of `sql`, without the blanks. Something left open (a string, a comment) runs to the end: PostgreSQL will
/// say what is wrong with it. `backslashes` says whether a plain string reads `\'` as a quote, which is what a server
/// with `standard_conforming_strings = off` does.
pub(super) fn tokens(sql: &str, backslashes: bool) -> Vec<Token> {
    let mut at = 0;

    std::iter::from_fn(|| {
        let token = next_token(sql, at, backslashes)?;
        at = token.end;

        Some(token)
    })
    .collect()
}

/// The first token at or after `from`, or `None` when only blanks are left.
pub(super) fn next_token(sql: &str, from: usize, backslashes: bool) -> Option<Token> {
    let bytes = sql.as_bytes();
    let mut at = from;

    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }

    let byte = *bytes.get(at)?;
    let start = at;
    let kind = if bytes[at..].starts_with(b"--") {
        at = bytes[at..]
            .iter()
            .position(|byte| matches!(byte, b'\n' | b'\r'))
            .map_or(bytes.len(), |end| at + end);
        Kind::Comment
    } else if bytes[at..].starts_with(b"/*") {
        at = block_comment(bytes, at);
        Kind::Comment
    } else if byte == b'\'' {
        at = quoted(bytes, at, b'\'', backslashes);
        Kind::Text
    } else if byte == b'"' {
        at = quoted(bytes, at, b'"', false);
        Kind::Quoted
    } else if byte == b'$' {
        if let Some(end) = dollar_quoted(bytes, at) {
            at = end;
            Kind::Text
        } else if bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
            at += 1;

            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }

            Kind::Number
        } else {
            at += 1;
            Kind::Symbol
        }
    } else if starts_word(byte) {
        while bytes.get(at).is_some_and(|&byte| continues_word(byte)) {
            at += 1;
        }

        // `E'...'` is one string, with backslash escapes whatever the server says about plain ones.
        if matches!(&bytes[start..at], b"e" | b"E") && bytes.get(at) == Some(&b'\'') {
            at = quoted(bytes, at, b'\'', true);
            Kind::Text
        } else {
            Kind::Word
        }
    } else if byte.is_ascii_digit() {
        while bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'.')
        {
            at += 1;
        }

        Kind::Number
    } else {
        at += 1;
        Kind::Symbol
    };

    // A backslash at the very end of a string can step past it.
    Some(Token {
        kind,
        start,
        end: at.min(bytes.len()),
    })
}

/// Letters, `_` and everything outside ASCII, so no character is ever cut in two.
fn starts_word(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

/// A `$` belongs to a name after its first character, so `a$b$` opens no dollar quote.
fn continues_word(byte: u8) -> bool {
    starts_word(byte) || byte.is_ascii_digit() || byte == b'$'
}

/// PostgreSQL's block comments nest.
fn block_comment(bytes: &[u8], start: usize) -> usize {
    let mut at = start;
    let mut depth = 0;

    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if bytes[at..].starts_with(b"*/") {
            depth -= 1;
            at += 2;

            if depth == 0 {
                return at;
            }
        } else {
            at += 1;
        }
    }

    bytes.len()
}

/// The end of a string or quoted name that opens at `start`. The quote twice is the quote itself.
fn quoted(bytes: &[u8], start: usize, quote: u8, backslashes: bool) -> usize {
    let mut at = start + 1;

    while at < bytes.len() {
        if backslashes && bytes[at] == b'\\' {
            at += 2;
        } else if bytes[at] != quote {
            at += 1;
        } else if bytes.get(at + 1) == Some(&quote) {
            at += 2;
        } else {
            return at + 1;
        }
    }

    bytes.len()
}

/// The end of the `$tag$ ... $tag$` that opens at `start`, or `None` when what is there opens none (`$1`, say).
fn dollar_quoted(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start + 1;

    if bytes.get(at).is_some_and(|&byte| starts_word(byte)) {
        while bytes
            .get(at)
            .is_some_and(|&byte| starts_word(byte) || byte.is_ascii_digit())
        {
            at += 1;
        }
    }

    if bytes.get(at) != Some(&b'$') {
        return None;
    }

    let tag = &bytes[start..=at];
    let body = at + 1;
    let end = bytes[body..]
        .windows(tag.len())
        .position(|window| window == tag)
        .map_or(bytes.len(), |found| body + found + tag.len());

    Some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(sql: &str) -> Vec<(Kind, &str)> {
        tokens(sql, false)
            .iter()
            .map(|token| (token.kind, &sql[token.start..token.end]))
            .collect()
    }

    #[test]
    fn what_is_quoted_or_commented_is_one_token() {
        use Kind::*;

        assert_eq!(read("'a;''b'"), [(Text, "'a;''b'")]);
        assert_eq!(read(r"E'it\'s;'"), [(Text, r"E'it\'s;'")]);
        assert_eq!(read(r#""a;""b""#), [(Quoted, r#""a;""b""#)]);
        assert_eq!(read("-- x; y\nz"), [(Comment, "-- x; y"), (Word, "z")]);
        assert_eq!(
            read("/* a /* b; */ c */d"),
            [(Comment, "/* a /* b; */ c */"), (Word, "d")]
        );
        assert_eq!(read("$$a;$b$$"), [(Text, "$$a;$b$$")]);
        assert_eq!(read("$fn$ $$ ; $fn$"), [(Text, "$fn$ $$ ; $fn$")]);
    }

    #[test]
    fn a_dollar_is_not_always_a_quote() {
        use Kind::*;

        assert_eq!(read("$1;"), [(Number, "$1"), (Symbol, ";")]);
        // Part of a name, not the start of a dollar quote.
        assert_eq!(read("a$b$ ;"), [(Word, "a$b$"), (Symbol, ";")]);
        assert_eq!(read("$ ;"), [(Symbol, "$"), (Symbol, ";")]);
    }

    #[test]
    fn a_backslash_only_escapes_where_the_server_reads_it_that_way() {
        let sql = r"'a\'; b'";

        assert_eq!(tokens(sql, false)[0].end, 4);
        assert_eq!(tokens(sql, true)[0].end, sql.len());
    }

    #[test]
    fn what_is_left_open_runs_to_the_end() {
        for sql in ["'abc; def", "\"abc; def", "/* abc; def", "$$ abc; def", "E'abc\\"] {
            let read = tokens(sql, false);

            assert_eq!(read.len(), 1, "{sql}");
            assert_eq!(read[0].end, sql.len(), "{sql}");
        }
    }

    #[test]
    fn characters_outside_ascii_stay_whole() {
        assert_eq!(read("año; 'é'")[0], (Kind::Word, "año"));
        assert_eq!(read("año; 'é'")[2], (Kind::Text, "'é'"));
    }
}
