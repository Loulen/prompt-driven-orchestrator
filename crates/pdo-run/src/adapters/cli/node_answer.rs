//! `pdo node answer`: answer the native question waiting in a node's session,
//! as a card of the Mode Conversation does (CORE-366) — the daemon types the
//! keys that pick the options in the harness's dialog.

use anyhow::{bail, Context, Result};
use clap::Args;
use pdo_platform::adapters::cli::daemon::{segment, Daemon};
use serde_json::{json, Value};

use super::run_gesture::{said, value};

/// `pdo node answer <run> <node> --pick Q=OPTION… --other Q=TEXT…`.
#[derive(Args, Debug)]
pub struct AnswerArgs {
    run_id: String,
    node_id: String,
    /// The iteration (default: the node's latest).
    #[arg(long)]
    iter: Option<i64>,
    /// An option picked for a question, both numbered from 1 (repeatable:
    /// several options of a multiple choice).
    #[arg(long = "pick", value_name = "Q=OPTION")]
    picks: Vec<String>,
    /// One's own answer to a question (« Other »), numbered from 1.
    #[arg(long = "other", value_name = "Q=TEXT")]
    others: Vec<String>,
    #[arg(long)]
    json: bool,
}

pub(super) fn run_node_answer(daemon: &Daemon, args: AnswerArgs) -> Result<()> {
    let answers = native_answers(&args.picks, &args.others)?;
    let (r, n) = (segment(&args.run_id), segment(&args.node_id));
    let mut body = json!({ "answers": answers });
    if let Some(iter) = args.iter {
        body["iter"] = json!(iter);
    }
    let answer = value(daemon.post(
        &format!("/runs/{r}/nodes/{n}/native-question/answer"),
        Some(&body),
    )?)?;
    said(
        &answer,
        args.json,
        &format!("{} answered its question", args.node_id),
    );
    Ok(())
}

/// `Q=OPTION` picks and `Q=TEXT` « Other » answers (both 1-based) as the
/// route's answers, one per question up to the highest named.
fn native_answers(picks: &[String], others: &[String]) -> Result<Vec<Value>> {
    let mut answers: Vec<(Vec<usize>, Option<String>)> = Vec::new();
    fn slot(
        answers: &mut Vec<(Vec<usize>, Option<String>)>,
        q: usize,
    ) -> &mut (Vec<usize>, Option<String>) {
        if answers.len() < q {
            answers.resize(q, (Vec::new(), None));
        }
        &mut answers[q - 1]
    }
    for pick in picks {
        let (q, option) = split(pick, "--pick", "Q=OPTION")?;
        let option: usize = option
            .parse()
            .ok()
            .filter(|o| *o >= 1)
            .with_context(|| format!("--pick {pick}: the option is a number from 1"))?;
        slot(&mut answers, q).0.push(option - 1);
    }
    for other in others {
        let (q, text) = split(other, "--other", "Q=TEXT")?;
        slot(&mut answers, q).1 = Some(text.to_string());
    }
    if answers.is_empty() {
        bail!("nothing to answer: give --pick Q=OPTION or --other Q=TEXT");
    }
    Ok(answers
        .into_iter()
        .map(|(choices, other)| match other {
            Some(other) => json!({ "choices": choices, "other": other }),
            None => json!({ "choices": choices }),
        })
        .collect())
}

fn split<'a>(arg: &'a str, flag: &str, shape: &str) -> Result<(usize, &'a str)> {
    let (q, rest) = arg
        .split_once('=')
        .with_context(|| format!("{flag} {arg}: expected {shape}"))?;
    let q: usize = q
        .trim()
        .parse()
        .ok()
        .filter(|q| *q >= 1)
        .with_context(|| format!("{flag} {arg}: the question is a number from 1"))?;
    Ok((q, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_and_other_answers_make_one_answer_per_question() {
        let answers = native_answers(
            &["1=2".into(), "2=1".into(), "2=3".into()],
            &["2=extra = note".into()],
        )
        .unwrap();
        assert_eq!(
            answers,
            vec![
                json!({ "choices": [1] }),
                json!({ "choices": [0, 2], "other": "extra = note" }),
            ]
        );
        assert_eq!(
            native_answers(&[], &["2=mine".into()]).unwrap(),
            vec![
                json!({ "choices": [] }),
                json!({ "choices": [], "other": "mine" })
            ],
            "a question left out is sent empty: the daemon names it"
        );
    }

    #[test]
    fn a_malformed_answer_is_refused_before_anything_is_sent() {
        assert!(native_answers(&[], &[]).is_err());
        assert!(native_answers(&["2".into()], &[]).is_err());
        assert!(native_answers(&["0=1".into()], &[]).is_err());
        assert!(native_answers(&["1=0".into()], &[]).is_err());
        assert!(native_answers(&["x=1".into()], &[]).is_err());
    }
}
