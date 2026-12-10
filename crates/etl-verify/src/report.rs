//! A verification run's report (EKOS RFC 0281): the models, the comparer's control, the tolerance and
//! the data it ran on, and the mutation score. A report cannot be made without a control result.

use serde::{Deserialize, Serialize};

use crate::compare::{Control, ModelCheck, Tolerance};
use crate::mutate::Score;

/// Where a run's input rows came from, in the plan's order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataOrigin {
    /// A customer's sample, masked.
    Sample,
    /// The project's own input files.
    Own,
    /// [`crate::generate`]'s rows.
    Generated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub data: DataOrigin,
    pub tolerance: Tolerance,
    pub tolerance_in_words: String,
    pub models: Vec<ModelCheck>,
    pub control: Control,
    /// Over the models whose mutation check ran; `None` when none was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation_score: Option<Score>,
}

impl Report {
    pub fn new(
        models: Vec<ModelCheck>,
        control: Control,
        tolerance: Tolerance,
        data: DataOrigin,
    ) -> Report {
        let mut score: Option<Score> = None;
        for m in models.iter().filter_map(|m| m.mutation.as_ref()) {
            score.get_or_insert_with(Score::default).add(m);
        }
        Report {
            data,
            tolerance_in_words: tolerance.describe(),
            tolerance,
            models,
            control,
            mutation_score: score,
        }
    }

    /// `N equal, N differ, N not verified; …; comparer control: …[; mutants: …][; tolerance: …]`.
    pub fn summary(&self, built: usize, failed: usize) -> String {
        let count = |r: &str| self.models.iter().filter(|c| c.result() == r).count();
        let mut s = format!(
            "{} equal, {} differ, {} not verified; {built} models built, {failed} failed to build; comparer control: {}",
            count("equal"),
            count("differs"),
            count("not_verified"),
            self.control.word()
        );
        if count("order_dependent") > 0 {
            s.push_str(&format!("; {} order-dependent", count("order_dependent")));
        }
        if let Some(sc) = &self.mutation_score {
            s.push_str("; ");
            s.push_str(&sc.summary());
        }
        if !self.tolerance.is_exact() {
            s.push_str("; tolerance: ");
            s.push_str(&self.tolerance_in_words);
        }
        s
    }
}
