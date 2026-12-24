//! What Newtonsoft.Json reads in hand-written files beyond the JSON standard.
use std::{iter::Peekable, str::Chars};

/// Rewrite `bytes` as standard JSON: without comments and commas before a closing bracket, with
/// double quotes around names and texts, and with line breaks in texts escaped. Anything else that
/// is wrong stays, so that the parser reports it.
pub(crate) fn to_json(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| of(*c))
            .collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    // The last character that means something, and the one before it with its place in `out`.
    let mut last = '\0';
    let mut comma = None;
    while let Some(c) = rest.next() {
        match c {
            '/' if rest.next_if_eq(&'/').is_some() => {
                while rest.next_if(|c| !matches!(c, '\r' | '\n')).is_some() {}
                continue;
            }
            '/' if rest.next_if_eq(&'*').is_some() => {
                let mut star = false;
                for c in rest.by_ref() {
                    if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                }
                // A comment parts what is beside it.
                out.push(' ');
                continue;
            }
            '"' | '\'' => string(c, &mut rest, &mut out),
            ',' => {
                comma = (!matches!(last, '\0' | '{' | '[' | ',')).then_some(out.len());
                out.push(c);
            }
            '}' | ']' => {
                if last == ','
                    && let Some(place) = comma
                {
                    out.remove(place);
                }
                out.push(c);
            }
            c if in_name(c) => {
                let mut word = String::from(c);
                while let Some(c) = rest.next_if(|c| in_name(*c)) {
                    word.push(c);
                }
                let mut space = String::new();
                while let Some(c) = rest.next_if(|c| c.is_whitespace()) {
                    space.push(c);
                }
                if rest.peek() == Some(&':') {
                    word = format!("\"{word}\"");
                }
                out.push_str(&word);
                out.push_str(&space);
            }
            c => out.push(c),
        }
        if !c.is_whitespace() {
            last = c;
        }
    }
    out
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

/// Copy a text up to its closing `quote`.
fn string(quote: char, rest: &mut Peekable<Chars>, out: &mut String) {
    out.push('"');
    while let Some(c) = rest.next() {
        match c {
            c if c == quote => {
                out.push('"');
                return;
            }
            '\\' if rest.next_if_eq(&'\'').is_some() => out.push('\''),
            '\\' => {
                out.push(c);
                out.extend(rest.next());
            }
            '"' => out.push_str("\\\""),
            '\0'..='\x1f' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::from_slice;
    use serde_json::{Value, json};

    fn read(text: &str) -> Option<Value> {
        from_slice(text.as_bytes()).ok()
    }

    #[test]
    fn hand_written_files_are_read_like_newtonsoft_does() {
        for (text, value) in [
            ("{// how fast\n\"a\":1 // end\n}", json!({"a":1})),
            ("/* \"b\":2 * / */{\"a\":/**/1}// last", json!({"a":1})),
            (
                r#"{"a":[1,2,],"b":{"c":3 , /* x */ },}"#,
                json!({"a":[1,2],"b":{"c":3}}),
            ),
            (
                r#"{'a':'it\'s "x"',"b":"it's"}"#,
                json!({"a":"it's \"x\"","b":"it's"}),
            ),
            (
                "{a:true,$b_1 : null,\"c\":-1.5e3}",
                json!({"a":true,"$b_1":null,"c":-1500.0}),
            ),
            ("{\"a\":\"one\r\n\ttwo\",}", json!({"a":"one\r\n\ttwo"})),
            // What looks like the above inside a text stays.
            (
                r#"{"a":"http://x/*,}'\\",}"#,
                json!({"a":"http://x/*,}'\\"}),
            ),
        ] {
            assert_eq!(read(text), Some(value), "{text}");
        }
        // The encodings that .NET tells by their first bytes, and a byte that is not UTF-8.
        let text = "{\"a\":\"ü\"}";
        for (start, bytes) in [
            (
                [0xff, 0xfe],
                text.encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>(),
            ),
            (
                [0xfe, 0xff],
                text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            ),
        ] {
            let bytes = [&start[..], &bytes].concat();
            assert_eq!(from_slice::<Value>(&bytes).unwrap(), json!({"a":"ü"}));
        }
        assert_eq!(
            from_slice::<Value>(b"{\"a\":\"\xfc\"}").unwrap(),
            json!({"a":"\u{fffd}"})
        );
    }

    #[test]
    fn broken_files_stay_errors() {
        for text in [
            "",
            "{",
            "{\"a\":1",
            "{,}",
            "[,]",
            "{\"a\":1,,}",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":b}",
            "{\"a\":\"x",
            "{'a\":1}",
            "{\"a\":1 \"b\":2}",
            "/* {}",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        // The message is about the file as it is, not about the rewritten text.
        let error = from_slice::<Value>(b"{ // x\n\"a\":b}").unwrap_err();
        assert_eq!((error.line(), error.column()), (1, 3));
    }
}
