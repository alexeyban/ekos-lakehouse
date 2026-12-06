//! Root causes and cascades among Pentaho gaps, and the folding of gap reasons into groups.
//!
//! A step that is a gap only because its input is a gap tells nothing new: the root cause is
//! upstream. The rule is the one of the 6 Dec 2026 harness (`rootcause.py`), unchanged, so its
//! numbers reproduce.

/// The reason after the `name: ` prefix the translators put in front of a gap.
fn after_prefix(gap: &str) -> &str {
    gap.split_once(": ").map_or(gap, |(_, r)| r)
}

/// `input `X` is not translated` repeated, separated by `; ` (a trailing one allowed), and
/// nothing else: the regex `^(input `[^`]*` is not translated(; )?)+$`.
fn only_untranslated_inputs(s: &str) -> bool {
    let mut rest = s;
    let mut clauses = 0;
    while !rest.is_empty() {
        let Some(r) = rest.strip_prefix("input `") else {
            return false;
        };
        let Some(close) = r.find('`') else {
            return false;
        };
        let Some(r) = r[close + 1..].strip_prefix(" is not translated") else {
            return false;
        };
        rest = r.strip_prefix("; ").unwrap_or(r);
        clauses += 1;
    }
    clauses > 0
}

/// True when the gap is caused by another step's gap.
pub fn is_cascade(gap: &str) -> bool {
    let rest = after_prefix(gap);
    only_untranslated_inputs(rest)
        || rest.contains("depends on")
        || rest.starts_with("the step only receives rows")
        || gap.starts_with("input")
}

/// A reason with its back-quoted names folded to `` `…` ``, so equal reasons group, cut to
/// `max` characters. Names are the project's: folding also keeps them out of the scoreboard.
pub fn fold(gap: &str, max: usize) -> String {
    let mut out = String::new();
    let mut in_tick = false;
    for ch in after_prefix(gap).chars() {
        if ch == '`' {
            in_tick = !in_tick;
            if in_tick {
                out.push_str("`…");
            } else {
                out.push('`');
            }
            continue;
        }
        if !in_tick {
            out.push(ch);
        }
    }
    out.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untranslated_inputs_alone_are_a_cascade() {
        assert!(is_cascade("Load: input `a` is not translated"));
        assert!(is_cascade(
            "Load: input `a` is not translated; input `b; c` is not translated"
        ));
        assert!(is_cascade("Load: input `a` is not translated; "));
        assert!(is_cascade("Join: the step only receives rows from `x`"));
        assert!(is_cascade("Out: reads `t`, which depends on `u`"));
        assert!(is_cascade("input `a` is not translated, and more"));
    }

    #[test]
    fn anything_else_is_a_root_cause() {
        assert!(!is_cascade("Read: the step has no input"));
        assert!(!is_cascade(
            "Load: input `a` is not translated; and the expression is not"
        ));
        assert!(!is_cascade("Calc: `if()` has no checked Trino equivalent"));
        assert!(!is_cascade(""));
    }

    #[test]
    fn folding_hides_names_and_groups_reasons() {
        assert_eq!(
            fold("S1: input `orders` is not translated", 90),
            "input `…` is not translated"
        );
        assert_eq!(fold("no prefix `x`", 90), "no prefix `…`");
        assert_eq!(fold("S: abcdef", 3), "abc");
    }
}
