//! The Pouvoirs déclarés: what an extension will do in PDO, written by the core
//! from what the extension declares (its hooks, what it adds), never by its
//! author. The Marketplace shows them before an install, Settings › Extensions
//! for a compiled and an installed extension alike, and `pdo ext` the same.
//!
//! The labels are the core's, in one table ([`HOOK_LABELS`]). A hook the core
//! has no label for shows by its name; an extension that declares no hook is
//! sent all of them, the ones that decide rights included, and says so. Under
//! the list, always, the same warning: the extension is not confined.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use pdo_extension_api::channel::Handshake;
use pdo_extension_api::{Extension, UiLocation};

/// Where a line of the Pouvoirs déclarés goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PowerGroup {
    /// « Rights and identity », first and framed: `identify`, `admit`,
    /// `authorize`, or every hook when it declares none.
    Rights,
    /// What it does in PDO: its other hooks.
    Does,
    /// What it adds: a screen, a Settings page, commands, web addresses, skills.
    Adds,
}

/// One line of the Pouvoirs déclarés.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PowerLine {
    pub group: PowerGroup,
    /// The core's words.
    pub label: String,
    /// Where it comes from: the hooks (`node_env, session_env`) or the kind
    /// added (`routes`).
    pub origin: String,
    /// A hook this PDO has no label for: the line names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub unknown: bool,
}

/// The fixed warning under the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PowerWarning {
    pub title: String,
    pub text: String,
}

/// What an extension will do in PDO, as the core writes it: the lines in their
/// order (rights, then what it does, then what it adds) and the warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Powers {
    pub lines: Vec<PowerLine>,
    pub warning: PowerWarning,
}

/// The hooks that decide who is who and who may do what.
const RIGHTS_HOOKS: [&str; 3] = ["identify", "admit", "authorize"];

/// The core's label of each hook it knows. Hooks that share a label make one
/// line.
const HOOK_LABELS: [(&str, &str); 17] = [
    (
        "identify",
        "Decides who is who: it can sign people in as anyone",
    ),
    ("admit", "Can refuse any request before it reaches PDO"),
    ("authorize", "Decides who may do what in every Projet"),
    ("display_name", "Changes how people's names show"),
    (
        "on_event",
        "Is told of everything that happens: Runs, Nodes, edits",
    ),
    (
        "on_create",
        "Is told of each creation and can add its own data to it",
    ),
    (
        "on_create_with_data",
        "Is told of each creation and can add its own data to it",
    ),
    ("validate_create", "Can refuse a creation"),
    (
        "node_env",
        "Adds environment variables to agents and scripts it launches",
    ),
    (
        "session_env",
        "Adds environment variables to agents and scripts it launches",
    ),
    ("node_preamble", "Adds text to every agent's instructions"),
    (
        "session_preamble",
        "Adds text to every agent's instructions",
    ),
    (
        "git_env",
        "Gives credentials to PDO's git operations, and can refuse them",
    ),
    ("guard_ended", "Is told when a Trigger's guard ends"),
    ("trigger_suspension", "Can suspend Triggers"),
    (
        "bug_report_destinations",
        "Receives the bug reports sent to it",
    ),
    ("receive_bug_report", "Receives the bug reports sent to it"),
];

/// The origin of the line of an extension that declares no hook.
const NO_HOOK_DECLARED: &str = "no hook declared";

/// The line of an extension that declares no hook.
const EVERY_HOOK: &str = "Receives every hook, those that decide rights included: it declares none";

const WARNING_TITLE: &str = "Runs with PDO's rights, unconfined";
const WARNING_TEXT: &str = "It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.";

/// What an extension adds besides its hooks, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Added {
    pub screen: bool,
    pub settings: bool,
    pub cli: bool,
    pub routes: bool,
    pub skills: bool,
}

impl Added {
    /// What it adds, in the order of the list: each kind (the line's origin)
    /// with the core's label.
    pub fn lines(&self) -> Vec<(&'static str, &'static str)> {
        [
            (self.screen, "screen", "Adds a screen to the top bar"),
            (self.settings, "settings", "Adds a page to Settings"),
            (self.cli, "cli", "Adds commands to pdo ext"),
            (
                self.routes,
                "routes",
                "Answers its own web addresses, under /ext/",
            ),
            (self.skills, "skills", "Adds skills to the Banque de skills"),
        ]
        .into_iter()
        .filter_map(|(on, kind, label)| on.then_some((kind, label)))
        .collect()
    }

    /// What it adds as a sentence an Administrator reads: the labels of the
    /// list, each with its kind; `nothing` when it adds nothing.
    pub fn described(&self) -> String {
        let lines = self.lines();
        if lines.is_empty() {
            return "nothing".to_string();
        }
        lines
            .iter()
            .map(|(kind, label)| format!("{label} ({kind})"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// What an extension declares, as the core reads it: from an index entry, a
/// handshake, or a compiled extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declaration {
    /// The hooks it declares, in its order; `None`: it declares none and is
    /// sent every hook.
    pub hooks: Option<Vec<String>>,
    pub adds: Added,
}

impl Declaration {
    /// What an executable declared at its handshake.
    pub fn of_handshake(handshake: &Handshake) -> Self {
        let locations: Vec<UiLocation> = handshake
            .ui
            .as_ref()
            .map(|ui| ui.catalogue().into_iter().map(|c| c.location).collect())
            .unwrap_or_default();
        Self {
            hooks: handshake
                .hooks
                .as_ref()
                .map(|hooks| hooks.iter().map(|h| h.name().to_string()).collect()),
            adds: Added {
                screen: locations
                    .iter()
                    .any(|l| matches!(l, UiLocation::TopbarStart | UiLocation::TopbarEnd)),
                settings: locations
                    .iter()
                    .any(|l| matches!(l, UiLocation::Settings | UiLocation::SettingsPage)),
                cli: handshake.cli.is_some(),
                routes: handshake.routes,
                skills: !handshake.skills.is_empty(),
            },
        }
    }

    /// What an extension compiled into PDO declares, read as its handshake
    /// would carry it.
    pub fn of_extension(extension: &dyn Extension) -> Self {
        Self::of_handshake(&Handshake {
            channel: pdo_extension_api::channel::CHANNEL_VERSION,
            manifest: extension.manifest(),
            ui: extension.ui(),
            cli: extension.cli(),
            routes: extension.routes().is_some(),
            skills: extension.skills(),
            hooks: extension.hooks().map(|set| set.to_vec()),
            contract: None,
        })
    }

    /// Its hooks as a sentence an Administrator reads: the labels of the
    /// list, each with the hooks it comes from; `no hook` when it declares
    /// an empty list.
    pub fn hooks_described(&self, product: &str) -> String {
        let powers = Declaration {
            hooks: self.hooks.clone(),
            adds: Added::default(),
        }
        .powers(product);
        if powers.lines.is_empty() {
            return "no hook".to_string();
        }
        Powers::described(&powers.lines.iter().collect::<Vec<_>>())
    }

    /// The Pouvoirs déclarés of this declaration.
    /// `product` is the name of the Marque (`PDO` for the vanilla binary):
    /// the labels name it where they name the product.
    pub fn powers(&self, product: &str) -> Powers {
        // Per group, the lines in order with the hooks each comes from.
        let mut rights: Vec<(PowerLine, Vec<&str>)> = Vec::new();
        let mut does: Vec<(PowerLine, Vec<&str>)> = Vec::new();
        match &self.hooks {
            None => rights.push((
                line(PowerGroup::Rights, EVERY_HOOK, NO_HOOK_DECLARED),
                vec![],
            )),
            Some(hooks) => {
                for hook in hooks {
                    let (group, lines) = if RIGHTS_HOOKS.contains(&hook.as_str()) {
                        (PowerGroup::Rights, &mut rights)
                    } else {
                        (PowerGroup::Does, &mut does)
                    };
                    let label = label_of(hook).map(str::to_string).unwrap_or_else(|| {
                        format!("Uses the hook {hook}, which this PDO cannot describe")
                    });
                    match lines.iter_mut().find(|(l, _)| l.label == label) {
                        Some((_, from)) if !from.contains(&hook.as_str()) => from.push(hook),
                        Some(_) => {}
                        None => lines.push((
                            PowerLine {
                                unknown: label_of(hook).is_none(),
                                ..line(group, &label, "")
                            },
                            vec![hook.as_str()],
                        )),
                    }
                }
            }
        }
        let hooks_lines = rights.into_iter().chain(does).map(|(mut l, from)| {
            if !from.is_empty() {
                l.origin = from.join(", ");
            }
            l
        });
        let added = self
            .adds
            .lines()
            .into_iter()
            .map(|(kind, label)| line(PowerGroup::Adds, label, kind));
        Powers {
            lines: hooks_lines
                .chain(added)
                .map(|l| PowerLine {
                    label: named(&l.label, product),
                    ..l
                })
                .collect(),
            warning: PowerWarning {
                title: named(WARNING_TITLE, product),
                text: named(WARNING_TEXT, product),
            },
        }
    }
}

/// `text` with the product named as the Marque names it. The table above is
/// written for the vanilla binary, `PDO`.
fn named(text: &str, product: &str) -> String {
    text.replace("PDO", product)
}

fn label_of(hook: &str) -> Option<&'static str> {
    HOOK_LABELS
        .iter()
        .find(|(name, _)| *name == hook)
        .map(|(_, label)| *label)
}

fn line(group: PowerGroup, label: &str, origin: &str) -> PowerLine {
    PowerLine {
        group,
        label: label.to_string(),
        origin: origin.to_string(),
        unknown: false,
    }
}

impl Powers {
    /// The lines of `self` that `before` did not show: what a change of
    /// version adds to what the Administrator confirmed. A line `before` showed
    /// from fewer hooks (`node_env` alone, now with `session_env`) is new too.
    /// `before` absent (the running version declared nothing this PDO read:
    /// not started, stopped, crashed): nothing to compare with, every line is
    /// new. A `before` sent every hook (it declares none) already received the
    /// hooks `self` declares: only what it adds can be new.
    pub fn beyond(&self, before: Option<&Powers>) -> Vec<&PowerLine> {
        let Some(before) = before else {
            return self.lines.iter().collect();
        };
        let every_hook = before.lines.iter().any(|l| l.origin == NO_HOOK_DECLARED);
        let origins = |l: &PowerLine| l.origin.split(", ").map(str::to_string).collect::<Vec<_>>();
        self.lines
            .iter()
            .filter(|l| !(every_hook && l.group != PowerGroup::Adds))
            .filter(|l| {
                !before.lines.iter().any(|b| {
                    let shown = origins(b);
                    b.label == l.label && origins(l).iter().all(|o| shown.contains(o))
                })
            })
            .collect()
    }

    /// The lines as one sentence: each label with its origin.
    pub fn described(lines: &[&PowerLine]) -> String {
        lines
            .iter()
            .map(|l| format!("{} ({})", l.label, l.origin))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The list as `pdo ext` prints it before a confirmation: the rights under
    /// their title, each line with its origin, then the warning.
    pub fn text(&self) -> Vec<String> {
        let (lines, warning) = (&self.lines, &self.warning);
        let mut out = Vec::new();
        let mut rights = lines
            .iter()
            .filter(|l| l.group == PowerGroup::Rights)
            .peekable();
        if rights.peek().is_some() {
            out.push("  Rights and identity:".to_string());
            out.extend(rights.map(|l| format!("    ! {}  ({})", l.label, l.origin)));
        }
        out.extend(
            lines
                .iter()
                .filter(|l| l.group != PowerGroup::Rights)
                .map(|l| format!("  - {}  ({})", l.label, l.origin)),
        );
        out.push(format!("{}: {}", warning.title, warning.text));
        out
    }
}

impl super::ExtensionSupervisor {
    /// The same supervisor, for a binary whose Marque names the product
    /// `product`: the Pouvoirs déclarés name it.
    pub fn named(mut self, product: &'static str) -> Self {
        self.product = product;
        self
    }

    /// The name of the product, for what the core writes about an extension.
    pub fn product(&self) -> &'static str {
        self.product
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::channel::Hook;

    fn hooks(names: &[&str]) -> Declaration {
        Declaration {
            hooks: Some(names.iter().map(|n| n.to_string()).collect()),
            adds: Added::default(),
        }
    }

    fn only(declaration: Declaration) -> PowerLine {
        let powers = declaration.powers("PDO");
        assert_eq!(powers.lines.len(), 1, "{:?}", powers.lines);
        powers.lines.into_iter().next().unwrap()
    }

    #[test]
    fn each_hook_of_the_channel_has_a_label_of_the_core() {
        for hook in Hook::ALL {
            let line = only(hooks(&[hook.name()]));
            assert!(!line.unknown, "{} has no label", hook.name());
            assert_eq!(line.origin, hook.name());
        }
    }

    #[test]
    fn each_hook_reads_in_the_core_s_words() {
        let cases = [
            (
                "identify",
                PowerGroup::Rights,
                "Decides who is who: it can sign people in as anyone",
            ),
            (
                "admit",
                PowerGroup::Rights,
                "Can refuse any request before it reaches PDO",
            ),
            (
                "authorize",
                PowerGroup::Rights,
                "Decides who may do what in every Projet",
            ),
            (
                "display_name",
                PowerGroup::Does,
                "Changes how people's names show",
            ),
            (
                "on_event",
                PowerGroup::Does,
                "Is told of everything that happens: Runs, Nodes, edits",
            ),
            (
                "on_create",
                PowerGroup::Does,
                "Is told of each creation and can add its own data to it",
            ),
            ("validate_create", PowerGroup::Does, "Can refuse a creation"),
            (
                "node_env",
                PowerGroup::Does,
                "Adds environment variables to agents and scripts it launches",
            ),
            (
                "node_preamble",
                PowerGroup::Does,
                "Adds text to every agent's instructions",
            ),
            (
                "git_env",
                PowerGroup::Does,
                "Gives credentials to PDO's git operations, and can refuse them",
            ),
            (
                "guard_ended",
                PowerGroup::Does,
                "Is told when a Trigger's guard ends",
            ),
            (
                "trigger_suspension",
                PowerGroup::Does,
                "Can suspend Triggers",
            ),
            (
                "receive_bug_report",
                PowerGroup::Does,
                "Receives the bug reports sent to it",
            ),
        ];
        for (hook, group, label) in cases {
            let line = only(hooks(&[hook]));
            assert_eq!((line.group, line.label.as_str()), (group, label), "{hook}");
        }
    }

    #[test]
    fn the_rights_come_first_whatever_the_order_declared() {
        let powers = hooks(&["on_event", "authorize", "display_name", "identify"]).powers("PDO");
        let origins: Vec<&str> = powers.lines.iter().map(|l| l.origin.as_str()).collect();
        assert_eq!(
            origins,
            ["authorize", "identify", "on_event", "display_name"]
        );
        assert_eq!(powers.lines[1].group, PowerGroup::Rights);
        assert_eq!(powers.lines[2].group, PowerGroup::Does);
    }

    #[test]
    fn two_hooks_with_the_same_label_make_one_line_naming_both() {
        let powers = hooks(&[
            "node_env",
            "session_env",
            "node_preamble",
            "session_preamble",
        ])
        .powers("PDO");
        let origins: Vec<&str> = powers.lines.iter().map(|l| l.origin.as_str()).collect();
        assert_eq!(
            origins,
            ["node_env, session_env", "node_preamble, session_preamble"]
        );
    }

    #[test]
    fn a_hook_listed_twice_shows_once() {
        let powers = hooks(&["on_event", "on_event", "on_tick", "on_tick"]).powers("PDO");
        assert_eq!(powers.lines.len(), 2);
        assert_eq!(powers.lines[0].origin, "on_event");
    }

    #[test]
    fn a_hook_the_core_does_not_know_shows_by_its_name() {
        let line = only(hooks(&["on_tick"]));
        assert!(line.unknown);
        assert_eq!(line.group, PowerGroup::Does);
        assert_eq!(
            line.label,
            "Uses the hook on_tick, which this PDO cannot describe"
        );
        assert_eq!(line.origin, "on_tick");
    }

    #[test]
    fn an_extension_that_declares_no_hook_says_it_receives_them_all() {
        let line = only(Declaration::default());
        assert_eq!(line.group, PowerGroup::Rights);
        assert_eq!(
            line.label,
            "Receives every hook, those that decide rights included: it declares none"
        );
        assert_eq!(line.origin, "no hook declared");
    }

    #[test]
    fn an_extension_that_declares_an_empty_list_shows_only_what_it_adds() {
        assert!(hooks(&[]).powers("PDO").lines.is_empty());
    }

    #[test]
    fn each_kind_added_has_its_line_after_the_hooks() {
        let declaration = Declaration {
            hooks: Some(vec!["on_event".into()]),
            adds: Added {
                screen: true,
                settings: true,
                cli: true,
                routes: true,
                skills: true,
            },
        };
        let lines = declaration.powers("PDO").lines;
        let shown: Vec<(&str, &str)> = lines
            .iter()
            .skip(1)
            .map(|l| (l.label.as_str(), l.origin.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Adds a screen to the top bar", "screen"),
                ("Adds a page to Settings", "settings"),
                ("Adds commands to pdo ext", "cli"),
                ("Answers its own web addresses, under /ext/", "routes"),
                ("Adds skills to the Banque de skills", "skills"),
            ]
        );
        assert!(lines.iter().skip(1).all(|l| l.group == PowerGroup::Adds));
    }

    #[test]
    fn the_labels_name_the_product_as_its_marque_does() {
        let powers = hooks(&["admit"]).powers("Acme Orchestrator");
        assert_eq!(
            powers.lines[0].label,
            "Can refuse any request before it reaches Acme Orchestrator"
        );
        assert_eq!(
            powers.warning.title,
            "Runs with Acme Orchestrator's rights, unconfined"
        );
    }

    #[test]
    fn the_warning_is_always_there() {
        let warning = hooks(&[]).powers("PDO").warning;
        assert_eq!(warning.title, "Runs with PDO's rights, unconfined");
        assert!(warning
            .text
            .starts_with("It can read and change everything PDO can"));
    }

    #[test]
    fn the_hooks_read_in_the_list_s_labels() {
        assert_eq!(
            hooks(&["on_event", "authorize"]).hooks_described("PDO"),
            "Decides who may do what in every Projet (authorize); \
             Is told of everything that happens: Runs, Nodes, edits (on_event)"
        );
        assert_eq!(hooks(&[]).hooks_described("PDO"), "no hook");
        let none = Declaration {
            hooks: None,
            adds: Added::default(),
        };
        assert_eq!(
            none.hooks_described("PDO"),
            format!("{EVERY_HOOK} (no hook declared)")
        );
    }

    #[test]
    fn a_new_version_shows_only_what_was_not_confirmed() {
        let before = hooks(&["on_event"]).powers("PDO");
        let after = Declaration {
            hooks: Some(vec!["on_event".into(), "authorize".into()]),
            adds: Added {
                routes: true,
                ..Added::default()
            },
        }
        .powers("PDO");
        let new: Vec<&str> = after
            .beyond(Some(&before))
            .iter()
            .map(|l| l.origin.as_str())
            .collect();
        assert_eq!(new, ["authorize", "routes"]);
        assert!(before.beyond(Some(&after)).is_empty());
        assert_eq!(after.beyond(None).len(), 3);
    }

    #[test]
    fn a_line_shown_from_fewer_hooks_is_new() {
        let before = hooks(&["node_env"]).powers("PDO");
        let after = hooks(&["session_env", "node_env"]).powers("PDO");
        assert_eq!(after.beyond(Some(&before)).len(), 1);
        let reordered = hooks(&["node_env", "session_env"]).powers("PDO");
        assert!(reordered.beyond(Some(&after)).is_empty());
    }

    #[test]
    fn a_version_that_received_every_hook_gains_none_by_declaring_some() {
        let before = Declaration {
            hooks: None,
            adds: Added::default(),
        }
        .powers("PDO");
        let after = Declaration {
            hooks: Some(vec!["authorize".into()]),
            adds: Added {
                cli: true,
                ..Added::default()
            },
        }
        .powers("PDO");
        let new: Vec<&str> = after
            .beyond(Some(&before))
            .iter()
            .map(|l| l.origin.as_str())
            .collect();
        assert_eq!(new, ["cli"]);
    }

    #[test]
    fn the_text_puts_the_rights_under_their_title_then_the_warning() {
        let text = hooks(&["on_event", "authorize"]).powers("PDO").text();
        assert_eq!(
            text,
            [
                "  Rights and identity:",
                "    ! Decides who may do what in every Projet  (authorize)",
                "  - Is told of everything that happens: Runs, Nodes, edits  (on_event)",
                "Runs with PDO's rights, unconfined: It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
            ]
        );
    }
}
