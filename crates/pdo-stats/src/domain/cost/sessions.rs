//! The cost of the sessions outside pipelines, apart: grouped by what opened
//! them, never added to a figure of a Pipeline.

use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use pdo_run::domain::run_cost::CostContribution;
use pdo_run::domain::session_run::opener::SessionOpener;

use super::metric::CostAggregateAcc;
use super::pairs::cost_then_id;
use super::StatsCostAggregate;

/// One Run de session of the window, costed.
pub struct SessionCostRow {
    pub opener: SessionOpener,
    pub contributions: Vec<CostContribution>,
}

/// The sessions outside pipelines started in the window. In every aggregate
/// here, `executions` counts sessions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct StatsSessionsCost {
    pub total: StatsCostAggregate,
    /// By kind of opener, most expensive first.
    pub by_opener: Vec<StatsOpenerCost>,
}

/// One kind of opener of one extension.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct StatsOpenerCost {
    pub extension: String,
    pub kind: String,
    #[serde(flatten)]
    pub aggregate: StatsCostAggregate,
    /// The openers of that kind their extension named, most expensive first.
    pub origins: Vec<StatsOriginCost>,
}

/// One named opener: its link tells two of the same name apart.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct StatsOriginCost {
    /// Its name in the most recent session it opened.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<String>,
    #[serde(flatten)]
    pub aggregate: StatsCostAggregate,
}

#[derive(Default)]
struct OriginAcc {
    name: String,
    link: Option<String>,
    cost: CostAggregateAcc,
}

#[derive(Default)]
struct OpenerAcc {
    cost: CostAggregateAcc,
    /// By link, else by name: a renamed origin stays one line.
    origins: BTreeMap<String, OriginAcc>,
}

/// `rows` come oldest first, so the last name read is the current one.
pub fn fold_sessions_cost(rows: &[SessionCostRow]) -> StatsSessionsCost {
    let mut total = CostAggregateAcc::default();
    let mut openers = BTreeMap::<(String, String), OpenerAcc>::new();
    for row in rows {
        let SessionOpener {
            extension,
            kind,
            name,
            link,
        } = &row.opener;
        total.add_run(&row.contributions);
        let opener = openers
            .entry((extension.clone(), kind.clone()))
            .or_default();
        opener.cost.add_run(&row.contributions);
        if let Some(name) = name {
            let key = link.as_ref().unwrap_or(name).clone();
            let origin = opener.origins.entry(key).or_default();
            origin.name = name.clone();
            origin.link = link.clone();
            origin.cost.add_run(&row.contributions);
        }
    }

    let mut by_opener: Vec<StatsOpenerCost> = openers
        .into_iter()
        .map(|((extension, kind), acc)| {
            let mut origins: Vec<StatsOriginCost> = acc
                .origins
                .into_values()
                .map(|origin| StatsOriginCost {
                    name: origin.name,
                    link: origin.link,
                    aggregate: origin.cost.wire(),
                })
                .collect();
            origins
                .sort_by(|a, b| cost_then_id(a.aggregate.usd, &a.name, b.aggregate.usd, &b.name));
            StatsOpenerCost {
                extension,
                kind,
                aggregate: acc.cost.wire(),
                origins,
            }
        })
        .collect();
    by_opener.sort_by(|a, b| cost_then_id(a.aggregate.usd, &a.kind, b.aggregate.usd, &b.kind));
    StatsSessionsCost {
        total: total.wire(),
        by_opener,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_run::domain::run_cost::CostScope;
    use pdo_run::domain::state::CostForm;

    fn row(kind: &str, origin: Option<(&str, &str)>, usd: Option<f64>) -> SessionCostRow {
        SessionCostRow {
            opener: SessionOpener {
                extension: "test".into(),
                kind: kind.into(),
                name: origin.map(|(name, _)| name.into()),
                link: origin.map(|(_, link)| link.into()),
            },
            contributions: vec![CostContribution {
                harness: "claude".into(),
                scope: CostScope::Node,
                node_id: Some("session".into()),
                executions: 1,
                readable_executions: i64::from(usd.is_some()),
                reported_in_usd: false,
                started_event: None,
                usd,
                form: usd.map(|_| CostForm::Derived),
                partial: false,
                unpriced_models: Vec::new(),
                unavailable_reasons: Vec::new(),
                model_slices: Vec::new(),
            }],
        }
    }

    #[test]
    fn the_sessions_group_by_opener_then_by_origin() {
        let cost = fold_sessions_cost(&[
            row("Board", Some(("Old name", "#/ext/test/1")), Some(1.0)),
            row("Desk", None, Some(5.0)),
            row("Board", Some(("Sprint", "#/ext/test/1")), Some(2.0)),
            row("Board", Some(("Map", "#/ext/test/2")), None),
        ]);
        assert_eq!(cost.total.usd, Some(8.0));
        assert_eq!((cost.total.executions, cost.total.unknown), (4, 1));

        let kinds: Vec<_> = cost
            .by_opener
            .iter()
            .map(|o| (o.kind.as_str(), o.aggregate.usd, o.aggregate.executions))
            .collect();
        assert_eq!(kinds, [("Desk", Some(5.0), 1), ("Board", Some(3.0), 3)]);
        assert!(cost.by_opener[0].origins.is_empty());

        let origins: Vec<_> = cost.by_opener[1]
            .origins
            .iter()
            .map(|o| (o.name.as_str(), o.aggregate.median_usd))
            .collect();
        assert_eq!(origins, [("Sprint", Some(1.5)), ("Map", None)]);
    }

    #[test]
    fn no_session_costs_nothing() {
        assert_eq!(fold_sessions_cost(&[]), StatsSessionsCost::default());
    }
}
