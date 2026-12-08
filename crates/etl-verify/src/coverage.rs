//! EKOS RFC 0282 §6: path coverage from a Kettle run's log. With `-level=Detailed` Kettle logs, per
//! transformation, the hops it allocates (`allocated new rowset [A.0 - B.0]`) and each step copy's
//! final counts (`A.0 - Finished processing (I=…, O=…, R=…, W=…, U=…, E=…)`). Counts only: no row
//! value is read from the log.
//!
//! A step is **not exercised** when it has an incoming hop and read no row from it: a filter's dead
//! branch, a lookup's miss path, an error hop nothing was sent to. Counts are per step copy, not
//! per hop, so a step with two incoming hops shows their sum.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One step copy's final counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepCount {
    pub transformation: String,
    pub step: String,
    pub copy: u32,
    /// Rows read from a file or database (`I`).
    pub input: u64,
    /// Rows written to a file or database (`O`).
    pub output: u64,
    /// Rows read from incoming hops (`R`).
    pub read: u64,
    /// Rows written to outgoing hops (`W`).
    pub written: u64,
    pub updated: u64,
    pub errors: u64,
}

/// A transformation's hops and counts, as the log states them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    pub steps: Vec<StepCount>,
    /// `(transformation, from step, to step)`, each once.
    pub hops: Vec<(String, String, String)>,
}

/// A step no row reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotExercised {
    pub transformation: String,
    pub step: String,
    /// The steps whose hops lead into it.
    pub from: Vec<String>,
}

/// The text after the timestamp and ` - `, or the whole line.
fn body(line: &str) -> &str {
    // `2026/12/08 15:00:27 - …`
    match line.get(19..22) {
        Some(" - ") => &line[22..],
        _ => line,
    }
}

/// `name.copy` → (name, copy).
fn step_copy(s: &str) -> Option<(String, u32)> {
    let (name, copy) = s.rsplit_once('.')?;
    Some((name.to_string(), copy.trim().parse().ok()?))
}

fn counts(s: &str) -> Option<[u64; 6]> {
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    let mut out = [0u64; 6];
    for (slot, part) in out.iter_mut().zip(inner.split(", ")) {
        *slot = part.split_once('=')?.1.trim().parse().ok()?;
    }
    Some(out)
}

/// Reads a Kettle log (`pan` or `kitchen`, `-level=Detailed` or more).
pub fn parse_kettle_log(text: &str) -> Coverage {
    let mut cov = Coverage::default();
    let mut current = String::new();
    let mut seen_hops = BTreeSet::new();
    for line in text.lines() {
        let b = body(line);
        if let Some(rest) = b.split_once(" - Dispatching started for transformation [") {
            current = rest.1.trim_end_matches(']').to_string();
            continue;
        }
        if let Some((_, rest)) = b.split_once(" - Transformation allocated new rowset [") {
            let inner = rest.trim_end_matches(']');
            if let Some((a, z)) = inner.split_once(" - ")
                && let (Some((from, _)), Some((to, _))) = (step_copy(a), step_copy(z))
                && seen_hops.insert((current.clone(), from.clone(), to.clone()))
            {
                cov.hops.push((current.clone(), from, to));
            }
            continue;
        }
        if let Some((who, rest)) = b.split_once(" - Finished processing ")
            && let (Some((step, copy)), Some([i, o, r, w, u, e])) =
                (step_copy(who), counts(rest.trim()))
        {
            cov.steps.push(StepCount {
                transformation: current.clone(),
                step,
                copy,
                input: i,
                output: o,
                read: r,
                written: w,
                updated: u,
                errors: e,
            });
        }
    }
    cov
}

impl Coverage {
    /// Every step with an incoming hop that read no row, all copies together.
    pub fn not_exercised(&self) -> Vec<NotExercised> {
        let mut read: BTreeMap<(&str, &str), u64> = BTreeMap::new();
        for s in &self.steps {
            *read.entry((&s.transformation, &s.step)).or_default() += s.read;
        }
        let mut from: BTreeMap<(&str, &str), Vec<String>> = BTreeMap::new();
        for (t, a, z) in &self.hops {
            from.entry((t, z)).or_default().push(a.clone());
        }
        from.into_iter()
            .filter(|(k, _)| read.get(k).is_some_and(|r| *r == 0))
            .map(|((t, s), from)| NotExercised {
                transformation: t.to_string(),
                step: s.to_string(),
                from,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Lines of a real `pan -level=Detailed` run of PDI 9.4's "Getting Started" sample (counts only).
    const LOG: &str = "\
2026/12/08 15:00:27 - Getting Started Transformation - Dispatching started for transformation [Getting Started Transformation]
2026/12/08 15:00:27 - Getting Started Transformation - Transformation allocated new rowset [Read Sales Data.0 - Filter rows.0]
2026/12/08 15:00:27 - Getting Started Transformation - Transformation allocated new rowset [Filter rows.0 - Value Mapper.0]
2026/12/08 15:00:27 - Getting Started Transformation - Transformation allocated new rowset [Read Postal Codes.0 - Lookup Missing Zips.0]
2026/12/08 15:00:27 - Getting Started Transformation - Transformation allocated new rowset [Filter rows.0 - Lookup Missing Zips.0]
2026/12/08 15:00:27 - Getting Started Transformation - Transformation allocated new rowset [Lookup Missing Zips.0 - Write to Database.0]
2026/12/08 15:00:28 - Read Sales Data.0 - Finished processing (I=64, O=0, R=0, W=62, U=1, E=0)
2026/12/08 15:00:28 - Value Mapper.0 - Finished processing (I=0, O=0, R=9, W=9, U=0, E=0)
2026/12/08 15:00:28 - Read Postal Codes.0 - Finished processing (I=290, O=0, R=0, W=288, U=1, E=0)
2026/12/08 15:00:28 - Lookup Missing Zips.0 - Finished processing (I=0, O=0, R=173, W=0, U=0, E=0)
2026/12/08 15:00:28 - Filter rows.0 - Finished processing (I=0, O=0, R=14, W=14, U=0, E=0)
2026/12/08 15:00:28 - Write to Database.0 - Finished processing (I=0, O=0, R=0, W=0, U=0, E=1)
2026/12/08 15:00:28 - Pan - Processing ended after 0 seconds.
";

    #[test]
    fn counts_and_hops_are_read_per_transformation() {
        let c = parse_kettle_log(LOG);
        assert_eq!(c.steps.len(), 6);
        assert_eq!(c.hops.len(), 5);
        let read = &c.steps[0];
        assert_eq!(read.transformation, "Getting Started Transformation");
        assert_eq!((read.step.as_str(), read.copy), ("Read Sales Data", 0));
        assert_eq!(
            (read.input, read.written, read.updated, read.errors),
            (64, 62, 1, 0)
        );
    }

    #[test]
    fn a_step_no_row_reached_is_listed_with_its_inputs() {
        let n = parse_kettle_log(LOG).not_exercised();
        assert_eq!(
            n,
            vec![NotExercised {
                transformation: "Getting Started Transformation".into(),
                step: "Write to Database".into(),
                from: vec!["Lookup Missing Zips".into()],
            }]
        );
    }

    #[test]
    fn a_line_that_is_not_kettles_is_ignored() {
        let c = parse_kettle_log(
            "main ERROR Could not determine local host name\nx - Finished processing (I=x)",
        );
        assert_eq!(c, Coverage::default());
    }
}
