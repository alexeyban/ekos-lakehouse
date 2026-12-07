//! The no-regression check: a new scoreboard may not make any project of the old one worse.

use crate::scoreboard::Scoreboard;

/// What changed between two scoreboards.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// A project got worse: the check fails.
    pub regressions: Vec<String>,
    /// A project got better.
    pub improvements: Vec<String>,
    /// Neither (a project added, a reason reworded, a count that `compare` does not judge).
    pub other: Vec<String>,
}

impl Diff {
    pub fn passed(&self) -> bool {
        self.regressions.is_empty()
    }
}

/// `better` is "new > old" for a count that should grow. `excused`: a drop is listed under
/// `other`, not a regression (a package dbt refused that parses now: RFC 0278 amendment, S2).
fn judge(d: &mut Diff, key: &str, what: &str, old: usize, new: usize, excused: bool) {
    if new < old && excused {
        d.other.push(format!(
            "{key}: {what} {old} → {new} (the old package did not pass dbt parse)"
        ));
    } else if new < old {
        d.regressions.push(format!("{key}: {what} {old} → {new}"));
    } else if new > old {
        d.improvements.push(format!("{key}: {what} {old} → {new}"));
    }
}

/// Compare `new` against `old`. Fails when a project of `old`:
/// - is missing from `new`, or gains a panic;
/// - reads fewer jobs or components;
/// - has fewer translated components or steps, or fewer enabled models in any layer;
/// - no longer passes `dbt parse`.
///
/// When the old package failed `dbt parse` and the new one passes, fewer translated components or
/// enabled models are listed under `other`: the old numbers counted models dbt refused to load.
pub fn compare(old: &Scoreboard, new: &Scoreboard) -> Diff {
    let mut d = Diff::default();
    for (key, o) in &old.projects {
        let Some(n) = new.projects.get(key) else {
            d.regressions
                .push(format!("{key}: missing from the new scoreboard"));
            continue;
        };
        match (&o.panic, &n.panic) {
            (None, Some(p)) => d.regressions.push(format!("{key}: panics: {p}")),
            (Some(_), None) => d.improvements.push(format!("{key}: no longer panics")),
            _ => {}
        }
        let now_parses = !o.dbt_parse.passed()
            && !matches!(o.dbt_parse, crate::score::DbtParse::Skipped)
            && n.dbt_parse.passed();
        judge(&mut d, key, "jobs", o.jobs, n.jobs, false);
        judge(&mut d, key, "components", o.components, n.components, false);
        judge(
            &mut d,
            key,
            "translated",
            o.translated,
            n.translated,
            now_parses,
        );
        for (layer, c) in &o.models {
            let now = n.models.get(layer).map_or(0, |c| c.enabled);
            judge(
                &mut d,
                key,
                &format!("enabled {layer} models"),
                c.enabled,
                now,
                now_parses,
            );
        }
        for (layer, c) in &n.models {
            if !o.models.contains_key(layer) && c.enabled > 0 {
                d.improvements
                    .push(format!("{key}: enabled {layer} models 0 → {}", c.enabled));
            }
        }
        match (o.dbt_parse.passed(), n.dbt_parse.passed()) {
            (true, false) => d.regressions.push(format!(
                "{key}: dbt parse no longer passes ({:?})",
                n.dbt_parse
            )),
            (false, true) => d.improvements.push(format!("{key}: dbt parse passes now")),
            _ => {}
        }
        if o.root_cause != n.root_cause {
            d.other.push(format!(
                "{key}: root causes {:?} → {:?}",
                o.root_cause, n.root_cause
            ));
        }
        if o.gate_hits != n.gate_hits {
            d.other.push(format!(
                "{key}: gate hits {} → {}",
                o.gate_hits, n.gate_hits
            ));
        }
    }
    for key in new
        .projects
        .keys()
        .filter(|k| !old.projects.contains_key(*k))
    {
        d.other.push(format!("{key}: new project"));
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::{Count, DbtParse, Score};

    type Plant = Box<dyn Fn(&mut Score)>;

    fn board(score: Score) -> Scoreboard {
        let mut b = Scoreboard::default();
        b.projects.insert("talend/x/P".into(), score);
        b
    }

    fn base() -> Score {
        let mut s = Score {
            jobs: 3,
            components: 30,
            translated: 20,
            dbt_parse: DbtParse::Pass,
            ..Score::default()
        };
        s.models.insert(
            "gold".into(),
            Count {
                total: 5,
                enabled: 4,
            },
        );
        s
    }

    #[test]
    fn a_scoreboard_compared_with_itself_passes() {
        let b = board(base());
        let d = compare(&b, &b);
        assert!(
            d.passed() && d.improvements.is_empty() && d.other.is_empty(),
            "{d:?}"
        );
    }

    #[test]
    fn every_planted_regression_fails() {
        let old = board(base());
        let plants: Vec<(&str, Plant)> = vec![
            ("jobs", Box::new(|s| s.jobs -= 1)),
            ("components", Box::new(|s| s.components -= 1)),
            ("translated", Box::new(|s| s.translated -= 1)),
            (
                "enabled gold models",
                Box::new(|s| s.models.get_mut("gold").unwrap().enabled -= 1),
            ),
            (
                "dbt parse",
                Box::new(|s| s.dbt_parse = DbtParse::Fail("Compilation Error".into())),
            ),
            ("panics", Box::new(|s| s.panic = Some("boom".into()))),
        ];
        for (what, plant) in plants {
            let mut s = base();
            plant(&mut s);
            let d = compare(&old, &board(s));
            assert!(!d.passed(), "{what} was not caught");
            assert!(
                d.regressions.iter().any(|r| r.contains(what)),
                "{what}: {d:?}"
            );
        }
        let d = compare(&old, &Scoreboard::default());
        assert_eq!(
            d.regressions,
            vec!["talend/x/P: missing from the new scoreboard"]
        );
    }

    #[test]
    fn improvements_and_new_projects_pass() {
        let old = board(base());
        let mut s = base();
        s.translated += 5;
        let mut new = board(s);
        new.projects.insert("pentaho/y".into(), Score::default());
        let d = compare(&old, &new);
        assert!(d.passed());
        assert_eq!(d.improvements, vec!["talend/x/P: translated 20 → 25"]);
        assert_eq!(d.other, vec!["pentaho/y: new project"]);
    }

    #[test]
    fn fewer_models_once_a_refused_package_parses_is_not_a_regression() {
        // RFC 0278 amendment (S2): the old counts were models dbt refused to load.
        let mut old = base();
        old.dbt_parse = DbtParse::Fail("Compilation Error".into());
        let mut fixed = base();
        fixed.translated -= 2;
        fixed.models.get_mut("gold").unwrap().enabled -= 1;
        let d = compare(&board(old.clone()), &board(fixed.clone()));
        assert!(d.passed(), "{d:?}");
        assert!(
            d.other.iter().any(|o| o.contains("translated 20 → 18")),
            "{d:?}"
        );
        assert!(
            d.other
                .iter()
                .any(|o| o.contains("enabled gold models 4 → 3")),
            "{d:?}"
        );
        assert!(
            d.improvements
                .iter()
                .any(|i| i.contains("dbt parse passes now"))
        );
        // Still failing: no exception.
        fixed.dbt_parse = DbtParse::Fail("other".into());
        assert!(!compare(&board(old), &board(fixed)).passed());
    }

    #[test]
    fn a_skipped_dbt_parse_after_a_pass_is_a_regression() {
        // A scoreboard made without dbt cannot vouch for dbt parse: rerun it with EKOS_DBT.
        let mut s = base();
        s.dbt_parse = DbtParse::Skipped;
        assert!(!compare(&board(base()), &board(s)).passed());
    }
}
