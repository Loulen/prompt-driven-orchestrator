//! Reading the Marketplace's answer for `pdo ext available` and
//! `pdo ext install <id>`: which listing, which version.

use serde_json::Value;

/// Why no listing or no version was chosen: the `error` a script reads with
/// `--json`, and the sentence.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Unchosen {
    pub error: &'static str,
    pub message: String,
}

fn unchosen(error: &'static str, message: String) -> Unchosen {
    Unchosen { error, message }
}

/// One extension on one line: id, newest version, Source, whether it fits,
/// what is installed.
pub(super) fn listing_line(listing: &Value) -> String {
    let field = |name: &str| listing[name].as_str().unwrap_or("-").to_string();
    let versions = listing["versions"].as_array().cloned().unwrap_or_default();
    let newest = versions.first().cloned().unwrap_or(Value::Null);
    let fits = if newest["compatible"].as_bool().unwrap_or(false) {
        "compatible".to_string()
    } else {
        format!(
            "incompatible: {}",
            newest["incompatibility"]["reason"].as_str().unwrap_or("?")
        )
    };
    let installed = match listing["installed"]["version"].as_str() {
        Some(version) => format!("installed {version}"),
        None => "not installed".to_string(),
    };
    format!(
        "{}\t{}\t{}\t{}\t{}\t{} version(s)",
        field("id"),
        newest["version"].as_str().unwrap_or("-"),
        field("source"),
        fits,
        installed,
        versions.len()
    )
}

/// The listing of `id`, in `source` when named; an id two Sources publish needs one.
pub(super) fn pick<'a>(
    body: &'a Value,
    id: &str,
    source: Option<&str>,
) -> Result<&'a Value, Unchosen> {
    let found: Vec<&Value> = body["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["id"] == id && source.is_none_or(|s| l["source"] == s))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(unchosen(
            "extension_not_published",
            format!(
                "no Source publishes an extension `{id}`{}; `pdo ext available` lists what they publish",
                source.map(|s| format!(" in {s}")).unwrap_or_default()
            ),
        )),
        many => Err(unchosen(
            "source_to_name",
            format!(
                "`{id}` is published by several Sources ({}): name one with `--source`",
                many.iter()
                    .map(|l| l["source"].as_str().unwrap_or("?"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

/// The listing of the installed extension `id`: the one of `source` when named,
/// else the only one an installed extension comes from.
pub(super) fn pick_installed<'a>(
    body: &'a Value,
    id: &str,
    source: Option<&str>,
) -> Result<&'a Value, Unchosen> {
    let installed: Vec<&Value> = body["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|l| l["id"] == id && l["installed"].is_object())
        .filter(|l| source.is_none_or(|s| l["source"] == s))
        .collect();
    match installed.as_slice() {
        [one] => Ok(one),
        [] => Err(unchosen(
            "extension_not_installed",
            format!(
                "`{id}` is not installed from a Source (`pdo ext list` shows what is installed)"
            ),
        )),
        _ => Err(unchosen(
            "source_to_name",
            format!("name the Source of `{id}` with `--source`"),
        )),
    }
}

/// The version asked for, else the newest that fits this instance.
pub(super) fn choose_version(listing: &Value, wanted: Option<&str>) -> Result<String, Unchosen> {
    let versions = listing["versions"].as_array().cloned().unwrap_or_default();
    match wanted {
        Some(wanted) => match versions.iter().find(|v| v["version"] == wanted) {
            Some(v) if v["compatible"].as_bool().unwrap_or(false) => Ok(wanted.to_string()),
            Some(v) => Err(unchosen(
                "incompatible_version",
                format!(
                    "version {wanted} cannot be installed here: {}",
                    v["incompatibility"]["reason"]
                        .as_str()
                        .unwrap_or("it does not fit")
                ),
            )),
            None => Err(unchosen(
                "version_not_published",
                format!("no version {wanted} is published"),
            )),
        },
        None => versions
            .iter()
            .find(|v| v["compatible"].as_bool().unwrap_or(false))
            .and_then(|v| v["version"].as_str().map(str::to_string))
            .ok_or_else(|| {
                unchosen(
                    "no_compatible_version",
                    "no published version fits this instance".to_string(),
                )
            }),
    }
}

pub(super) fn version_of<'a>(listing: &'a Value, version: &str) -> &'a Value {
    listing["versions"]
        .as_array()
        .and_then(|vs| vs.iter().find(|v| v["version"] == version))
        .unwrap_or(&Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn body() -> Value {
        json!({"extensions": [
            {"id": "demo", "name": "Demo", "source": "acme/tools", "versions": [
                {"version": "2.0.0", "compatible": false, "incompatibility": {"reason": "too new"}},
                {"version": "1.0.0", "compatible": true}]},
            {"id": "demo", "name": "Demo", "source": "acme/other", "versions": []}
        ]})
    }

    #[test]
    fn an_id_two_sources_publish_needs_a_source() {
        let body = body();
        let ambiguous = pick(&body, "demo", None).unwrap_err();
        assert!(ambiguous.message.contains("--source"));
        assert_eq!(ambiguous.error, "source_to_name");
        assert!(pick(&body, "demo", Some("acme/tools")).is_ok());
        assert!(pick(&body, "nope", None).is_err());
    }

    #[test]
    fn the_installed_listing_is_the_one_an_update_is_about() {
        let body = json!({"extensions": [
            {"id": "demo", "source": "acme/tools", "installed": {"version": "1.0.0"}, "versions": []},
            {"id": "demo", "source": "acme/other", "versions": []}
        ]});
        assert_eq!(
            pick_installed(&body, "demo", None).unwrap()["source"],
            "acme/tools"
        );
        assert!(pick_installed(&body, "demo", Some("acme/other")).is_err());
        assert_eq!(
            pick_installed(&body, "nope", None).unwrap_err().error,
            "extension_not_installed"
        );
    }

    #[test]
    fn the_newest_version_that_fits_is_the_default() {
        let body = body();
        let listing = pick(&body, "demo", Some("acme/tools")).unwrap();
        assert_eq!(choose_version(listing, None).unwrap(), "1.0.0");
        assert!(choose_version(listing, Some("2.0.0"))
            .unwrap_err()
            .message
            .contains("too new"));
        assert!(choose_version(listing, Some("9.9.9")).is_err());
    }
}
