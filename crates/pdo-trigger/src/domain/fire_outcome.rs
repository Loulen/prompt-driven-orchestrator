//! The outcomes a fire records, and the filter of a fire history on them
//! (CONTEXT.md → *Filtre d'outcome*).

/// Every outcome a fire may record, in the order the history's filter lists
/// them.
pub const FIRE_OUTCOMES: [&str; 7] = [
    "fired",
    "skipped-overlap",
    "skipped-suspended",
    "guard-exit-nonzero",
    "guard-error",
    "error",
    "refused",
];

/// The outcomes a fire history keeps; none kept means every outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutcomeFilter(Vec<&'static str>);

impl OutcomeFilter {
    /// Every outcome: no filter.
    pub fn all() -> Self {
        Self::default()
    }

    /// A comma-separated list of outcomes (`fired,error`); blank entries are
    /// skipped, so an empty list keeps every outcome. An unknown outcome is
    /// refused with the admitted ones.
    pub fn parse(csv: &str) -> Result<Self, String> {
        let mut kept = Vec::new();
        for raw in csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let Some(outcome) = FIRE_OUTCOMES.iter().find(|o| **o == raw) else {
                return Err(format!(
                    "unknown outcome `{raw}`: expected one of {}",
                    FIRE_OUTCOMES.join(", ")
                ));
            };
            if !kept.contains(outcome) {
                kept.push(*outcome);
            }
        }
        Ok(Self(kept))
    }

    /// The outcomes kept; empty when every outcome is.
    pub fn outcomes(&self) -> &[&'static str] {
        &self.0
    }

    /// Whether a fire of this outcome stays in the history.
    pub fn keeps(&self, outcome: &str) -> bool {
        self.0.is_empty() || self.0.contains(&outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_list_keeps_every_outcome() {
        for csv in ["", " ", ","] {
            let filter = OutcomeFilter::parse(csv).unwrap();
            assert_eq!(filter, OutcomeFilter::all());
            assert!(FIRE_OUTCOMES.iter().all(|o| filter.keeps(o)));
        }
    }

    #[test]
    fn a_list_keeps_only_its_outcomes_once_each() {
        let filter = OutcomeFilter::parse("fired, error,fired").unwrap();
        assert_eq!(filter.outcomes(), ["fired", "error"]);
        assert!(filter.keeps("error"));
        assert!(!filter.keeps("skipped-overlap"));
    }

    #[test]
    fn an_unknown_outcome_is_refused_with_the_admitted_ones() {
        let err = OutcomeFilter::parse("fired,nope").unwrap_err();
        assert_eq!(
            err,
            "unknown outcome `nope`: expected one of fired, skipped-overlap, \
             skipped-suspended, guard-exit-nonzero, guard-error, error, refused"
        );
    }
}
