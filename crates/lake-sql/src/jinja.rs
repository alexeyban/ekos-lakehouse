//! Text the SQL parser must not see, and names as Trino folds them.

use crate::{Refused, Trino};
use sqlparser::tokenizer::{Token, Tokenizer};

/// Jinja expressions taken out of a statement, each under a name the parser takes for a column.
pub struct Held(Vec<String>);

const NAME: &str = "ekos_jinja_";

impl Held {
    pub fn put_back(&self, sql: &str) -> String {
        // From the last, so `ekos_jinja_1` is not found inside `ekos_jinja_10`.
        let mut out = sql.to_string();
        for (i, j) in self.0.iter().enumerate().rev() {
            out = out.replace(&format!("{NAME}{i}"), j);
        }
        out
    }
}

/// Takes every `{{ … }}` outside a string out. `{{ config(…) }}` says nothing about the query and goes.
pub fn hold(sql: &str) -> Result<(String, Held), Refused> {
    let mut out = String::new();
    let mut held = vec![];
    let mut rest = sql;
    let mut in_string = false;
    while let Some(c) = rest.chars().next() {
        if !in_string && rest.starts_with("--") {
            rest = rest.find('\n').map_or("", |i| &rest[i..]);
            continue;
        }
        if !in_string && rest.starts_with("{#") {
            let end = rest
                .find("#}")
                .ok_or_else(|| Refused::Unreadable("an open Jinja comment".into()))?;
            rest = &rest[end + 2..];
            continue;
        }
        if !in_string && rest.starts_with("{%") {
            return Err(Refused::Unreadable(
                "a Jinja block: render the model first".into(),
            ));
        }
        if !in_string && rest.starts_with("{{") {
            let end = expression_end(rest)
                .ok_or_else(|| Refused::Unreadable("an open Jinja expression".into()))?;
            let text = &rest[..end];
            if !text[2..].trim_start().starts_with("config(") {
                out += &format!("{NAME}{}", held.len());
                held.push(text.to_string());
            }
            rest = &rest[end..];
            continue;
        }
        in_string ^= c == '\'';
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Ok((out, Held(held)))
}

/// Where the `{{ … }}` that a text begins with ends. A call's values may be dictionaries in dictionaries, whose braces
/// close nothing, and texts with any of these signs in them.
pub(crate) fn expression_end(t: &str) -> Option<usize> {
    let (mut depth, mut text) = (0, None);
    let mut escaped = false;
    for (i, c) in t.char_indices() {
        match text {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(q) => {
                if c == q {
                    text = None;
                }
            }
            None => match c {
                '\'' | '"' => text = Some(c),
                '(' => depth += 1,
                ')' => depth -= 1,
                '}' if depth == 0 && t[i..].starts_with("}}") => return Some(i + 2),
                _ => {}
            },
        }
    }
    None
}

/// Quoted names in lower case.
pub fn fold(sql: &str) -> Result<String, Refused> {
    let tokens = Tokenizer::new(&Trino, sql)
        .with_unescape(false)
        .tokenize()
        .map_err(|e| Refused::Unreadable(e.to_string()))?;
    Ok(tokens
        .into_iter()
        .map(|t| match t {
            Token::Word(mut w) if w.quote_style == Some('"') => {
                w.value = w.value.to_lowercase();
                Token::Word(w).to_string()
            }
            t => t.to_string(),
        })
        .collect())
}
