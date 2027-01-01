//! What `pdo project` prints without `--json`.

use pdo_platform::adapters::cli::daemon::print_json;
use serde_json::Value;

use super::body::selected;

pub(super) fn done(project: &Value, json: bool, verb: &str) {
    if json {
        print_json(project);
    } else {
        println!(
            "{}\t{} {verb}",
            project["id"].as_str().unwrap_or_default(),
            project["name"].as_str().unwrap_or_default()
        );
    }
}

/// The repository `path` added to `project`, or removed from it.
pub(super) fn member_done(project: &Value, path: &str, verb: &str, json: bool) {
    if json {
        print_json(project);
    } else if project.is_null() {
        // The member was a path no Projet kept: nothing left to show.
        println!("{path} {verb}");
    } else {
        println!("{path} {verb}: {}", members_line(project));
    }
}

pub(super) fn show(project: &Value, json: bool) {
    if json {
        print_json(project);
        return;
    }
    print!("{}", show_text(project));
}

pub(super) fn show_text(project: &Value) -> String {
    let text = |key: &str| project[key].as_str().unwrap_or("").to_string();
    let mut out = format!("{}  {}\n", text("id"), text("name"));
    out.push_str(&format!("members: {}\n", members_line(project)));
    if let Some(primary) = project["primary_repo"].as_str() {
        out.push_str(&format!("primary repository: {primary}\n"));
    }
    let included = included_line(project);
    if !included.is_empty() {
        out.push_str(&format!("included: {included}\n"));
    }
    let branches: Vec<String> = project["source_branches"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|f| {
            format!(
                "{} ({})",
                f["path"].as_str().unwrap_or(""),
                f["branch"].as_str().unwrap_or("")
            )
        })
        .collect();
    if !branches.is_empty() {
        out.push_str(&format!("source branches: {}\n", branches.join(", ")));
    }
    out.push_str(&format!("agent: {}\n", agent_line(project)));
    let auto_fail = match project["auto_fail"].as_bool() {
        Some(true) => "on",
        Some(false) => "off",
        None => "inherit",
    };
    out.push_str(&format!("auto-fail: {auto_fail}\n"));
    let skills: Vec<String> = selected(project)
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_string))
        .collect();
    out.push_str(&format!(
        "skills: {}\n",
        if skills.is_empty() {
            "none".to_string()
        } else {
            skills.join(", ")
        }
    ));
    out
}

pub(super) fn agent_line(project: &Value) -> String {
    let choice = &project["agent_choice"];
    match choice["mode"].as_str() {
        Some("profile") => format!("profile {}", choice["profile_id"].as_str().unwrap_or("")),
        Some("custom") => {
            let mut line = format!("harness {}", choice["harness"].as_str().unwrap_or(""));
            if let Some(model) = choice["model"].as_str() {
                line.push_str(&format!(", model {model}"));
            }
            if let Some(effort) = choice["effort"].as_str() {
                line.push_str(&format!(", effort {effort}"));
            }
            line
        }
        _ => match project["harness"].as_str().filter(|h| !h.is_empty()) {
            Some(harness) => format!("harness {harness}"),
            None => "inherit".to_string(),
        },
    }
}

pub(super) fn members_line(project: &Value) -> String {
    let members: Vec<&str> = project["members"]
        .as_array()
        .map(|m| m.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if members.is_empty() {
        "none".to_string()
    } else {
        members.join(", ")
    }
}

/// The repositories included by default, each with its mode:
/// `/srv/api (read-write), /srv/docs (read-only)`; empty when none.
pub(super) fn included_line(project: &Value) -> String {
    project["included"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|repo| {
            let mode = if repo["read_only"].as_bool() == Some(true) {
                "read-only"
            } else {
                "read-write"
            };
            format!("{} ({mode})", repo["path"].as_str().unwrap_or(""))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The role of `path` in `project`, as Settings › Projects says it.
pub(super) fn role_line(project: &Value, path: &str) -> String {
    if project["primary_repo"].as_str() == Some(path) {
        return "primary".to_string();
    }
    let included = project["included"]
        .as_array()
        .and_then(|repos| repos.iter().find(|repo| repo["path"] == path));
    match included {
        Some(repo) if repo["read_only"].as_bool() == Some(true) => "included, read-only",
        Some(_) => "included, read-write",
        None => "not included",
    }
    .to_string()
}

/// The branche source `path` is cut from in `project`, as Settings ›
/// Projects says it.
pub(super) fn branch_line(project: &Value, path: &str) -> String {
    project["source_branches"]
        .as_array()
        .and_then(|fixed| fixed.iter().find(|f| f["path"] == path))
        .and_then(|f| f["branch"].as_str())
        .map(|branch| format!("source branch {branch}"))
        .unwrap_or_else(|| "source branch: remote default (origin/HEAD)".to_string())
}

/// One tab-separated line per Projet: `id  name  members  primary`; a deleted
/// one is `id  name`.
pub(super) fn list_lines(projects: &Value, deleted: bool) -> String {
    projects
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let id = p["id"].as_str().unwrap_or("");
            let name = p["name"].as_str().unwrap_or("");
            if deleted {
                return format!("{id}\t{name}\n");
            }
            let members = p["members"].as_array().map_or(0, Vec::len);
            let primary = p["primary_repo"].as_str().unwrap_or("");
            format!("{id}\t{name}\t{members}\t{primary}\n")
        })
        .collect()
}

pub(super) fn skill_lines(project: &Value) -> String {
    selected(project)
        .iter()
        .map(|s| {
            format!(
                "{}\t{}\n",
                s["id"].as_str().unwrap_or(""),
                s["name"].as_str().unwrap_or("")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_project_shows_as_lines() {
        let project = json!({
            "id": "prj-1", "name": "Web", "members": ["/srv/web", "/srv/api"],
            "primary_repo": "/srv/web",
            "included": [{ "path": "/srv/api", "read_only": true }],
            "source_branches": [{ "path": "/srv/api", "branch": "develop" }],
            "agent_choice": { "mode": "custom", "harness": "claude", "effort": "high" },
            "auto_fail": false,
            "skills": [{ "id": "tdd", "name": "TDD" }]
        });
        assert_eq!(
            show_text(&project),
            "prj-1  Web\nmembers: /srv/web, /srv/api\nprimary repository: /srv/web\n\
             included: /srv/api (read-only)\nsource branches: /srv/api (develop)\nagent: harness claude, effort high\nauto-fail: off\nskills: tdd\n"
        );
        assert_eq!(role_line(&project, "/srv/api"), "included, read-only");
        assert_eq!(role_line(&project, "/srv/web"), "primary");
        assert_eq!(role_line(&project, "/srv/else"), "not included");
        assert_eq!(branch_line(&project, "/srv/api"), "source branch develop");
        assert_eq!(
            branch_line(&project, "/srv/web"),
            "source branch: remote default (origin/HEAD)"
        );
        assert_eq!(
            list_lines(&json!([project]), false),
            "prj-1\tWeb\t2\t/srv/web\n"
        );
        assert_eq!(
            show_text(&json!({ "id": "p", "name": "n" })),
            "p  n\nmembers: none\nagent: inherit\nauto-fail: inherit\nskills: none\n"
        );
    }
}
