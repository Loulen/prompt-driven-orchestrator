//! A [`UiLocation`] read back from the Canal d'extension.

use serde::Deserialize;

use super::UiLocation;

/// Read back from its id: a location of the core by its id, any other
/// `<extension>/<name>` as the hosted location it names.
impl<'de> Deserialize<'de> for UiLocation {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let id = String::deserialize(deserializer)?;
        if let Some(core) = UiLocation::ALL.iter().find(|location| location.id() == id) {
            return Ok(*core);
        }
        if id.contains('/') {
            return Ok(UiLocation::Hosted(crate::intern::intern(&id)));
        }
        Err(serde::de::Error::custom(format!(
            "unknown UI location `{id}`"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        HostedLocation, ResourceKind, UiCommand, UiContribution, UiContributions, UiElementKind,
        Verb, When,
    };

    #[test]
    fn every_location_of_the_core_reads_back_from_its_id() {
        for location in UiLocation::ALL {
            let wire = serde_json::to_value(location).unwrap();
            assert_eq!(
                serde_json::from_value::<UiLocation>(wire).unwrap(),
                *location
            );
        }
    }

    #[test]
    fn a_hosted_location_reads_back_and_an_unknown_core_one_does_not() {
        let hosted = serde_json::from_value::<UiLocation>(serde_json::json!("a/panel")).unwrap();
        assert_eq!(hosted, UiLocation::Hosted("a/panel"));
        assert!(serde_json::from_value::<UiLocation>(serde_json::json!("nowhere")).is_err());
    }

    /// What crosses the channel is the JSON the front reads: everything an
    /// extension declares survives it.
    #[test]
    fn the_ui_an_extension_declares_survives_the_channel() {
        let command =
            UiCommand::new("demo.go", "Go", "go").guarded_by(ResourceKind::Run, Verb::Create);
        let ui = UiContributions::bundle("/ext/demo/ui.js", 19)
            .importing_ui_module()
            .contribute(
                UiContribution::page(UiLocation::TopbarEnd, "home", "Demo", "Home")
                    .with_icon("/ext/demo/icon.svg")
                    .when(When::all([
                        When::has("run"),
                        When::not(When::eq("run.status", "done")),
                    ])),
            )
            .contribute(UiContribution::action(
                UiLocation::RunToolbar,
                "go",
                &command,
            ))
            .contribute(UiContribution::section(
                UiLocation::Hosted("demo/panel"),
                "s",
                "S",
                "Section",
            ))
            .command(command)
            .host(
                HostedLocation::new("demo/panel", UiElementKind::Section)
                    .describe("Under each item")
                    .context_key("item", "The item"),
            );

        let wire = serde_json::to_value(&ui).unwrap();
        let read: UiContributions = serde_json::from_value(wire).unwrap();

        assert_eq!(read, ui);
    }
}
