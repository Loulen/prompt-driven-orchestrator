//! `pdo page` — mount, list and unmount pages through the running daemon. A
//! refusal prints the daemon's sentence, as every command does.

use anyhow::{Context, Result};
use pdo_kernel::public_url::{guided_page_url, page_url};

use super::daemon::{segment, Daemon};
use super::PageAction;
use crate::domain::page_mount::{PageMount, PageSource};

pub fn run_page(action: PageAction) -> Result<()> {
    let daemon = Daemon::from_env();
    match action {
        PageAction::Mount {
            name,
            directory,
            port,
            guide,
            project,
            replace,
        } => {
            let directory = directory
                .map(|directory| {
                    directory
                        .canonicalize()
                        .with_context(|| format!("cannot resolve {}", directory.display()))
                })
                .transpose()?;
            let guide = guide
                .map(|path| {
                    std::fs::read_to_string(&path)
                        .with_context(|| format!("cannot read the guide {}", path.display()))
                })
                .transpose()?;
            let body = serde_json::json!({
                "name": name,
                "directory": directory,
                "port": port,
                "guide": guide,
                "project_id": project,
                "replace": replace,
            });
            let answer = daemon.post("/pages", Some(&body))?.ok()?;
            let mounted: MountedPage =
                serde_json::from_slice(&answer.bytes).with_context(|| {
                    format!("unreadable success body from daemon: {}", answer.text())
                })?;
            print!("{}", mounted_text(&mounted, daemon.url()));
        }
        PageAction::List => {
            let answer = daemon.get("/pages")?.ok()?;
            let mounts: Vec<ListedPage> =
                serde_json::from_slice(&answer.bytes).with_context(|| {
                    format!("unreadable success body from daemon: {}", answer.text())
                })?;
            print!("{}", list_text(&mounts));
        }
        PageAction::Unmount { name } => {
            daemon
                .delete(&format!("/pages/{}", segment(&name)), None)?
                .ok()?;
            println!("Unmounted {name}.");
        }
    }
    Ok(())
}

/// A mount of `GET /pages`, with the entry link of a mount de port (absent
/// from an older daemon).
#[derive(serde::Deserialize)]
struct ListedPage {
    #[serde(flatten)]
    mount: PageMount,
    #[serde(default)]
    entry: Option<String>,
}

/// The lines `pdo page list` prints: name, directory (`:<port>` for a mount
/// de port), Run, creation, Projet (`-` for none), tab-separated; a mount de
/// port adds its entry link.
fn list_text(mounts: &[ListedPage]) -> String {
    mounts
        .iter()
        .map(|ListedPage { mount, entry }| {
            let entry = entry
                .as_deref()
                .map(|e| format!("\t{e}"))
                .unwrap_or_default();
            format!(
                "{}\t{}\t{}\t{}\t{}{entry}\n",
                mount.name,
                served(mount),
                mount.run_id.as_deref().unwrap_or("-"),
                mount.created_at,
                mount.project_id.as_deref().unwrap_or("-"),
            )
        })
        .collect()
}

/// What a mount serves, as the CLI prints it: its directory, or `:<port>`.
fn served(mount: &PageMount) -> String {
    match &mount.source {
        PageSource::Directory { directory } => directory.clone(),
        PageSource::Port { port } => format!(":{port}"),
    }
}

/// What `POST /pages` answers: the mount, and the Public URL to print its
/// links under. A daemon always sends it; one older than the Public URL's
/// default may not. A mount de port comes with its origin and its domain.
#[derive(serde::Deserialize)]
struct MountedPage {
    #[serde(flatten)]
    mount: PageMount,
    #[serde(default)]
    public_url: Option<String>,
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    pages_domain: Option<String>,
    #[serde(default)]
    entry: Option<String>,
}

/// The lines `pdo page mount` prints: the full address of PDO's view with the
/// guide when there is one, of the page alone otherwise. Under the instance's
/// Public URL; the daemon address this CLI reached only when an older daemon
/// sends none.
fn mounted_text(mounted: &MountedPage, daemon_url: &str) -> String {
    let base = mounted.public_url.as_deref().unwrap_or(daemon_url);
    let name = &mounted.mount.name;
    let directory = match &mounted.mount.source {
        PageSource::Directory { directory } => directory,
        PageSource::Port { port } => return port_mounted_text(mounted, *port, base),
    };
    let page = page_url(base, name);
    if mounted.mount.guide.is_some() {
        format!(
            "Mounted {name} from {directory}.\nWith its guide: {}\nPage alone: {page}\n",
            guided_page_url(base, name)
        )
    } else {
        format!("Mounted {name} at {page} from {directory}.\n")
    }
}

/// The lines `pdo page mount --port` prints: the mount's origin, PDO's tab
/// that frames the app (with its guide, when there is one), the entry link to
/// open the app alone, and the prerequisite PDO does not check (a wildcard DNS
/// record and certificate).
fn port_mounted_text(mounted: &MountedPage, port: u16, base: &str) -> String {
    let name = &mounted.mount.name;
    let tab = guided_page_url(base, name);
    let tab = if mounted.mount.guide.is_some() {
        format!("With its guide: {tab}\n")
    } else {
        format!("In PDO: {tab}\n")
    };
    let domain = mounted.pages_domain.as_deref().unwrap_or("<Pages domain>");
    let origin = mounted
        .origin
        .clone()
        .unwrap_or_else(|| format!("http://{name}.{domain}"));
    let entry = mounted
        .entry
        .as_deref()
        .map(|entry| format!("App alone: {entry}\n"))
        .unwrap_or_default();
    format!(
        "Mounted {name} at {origin}/ (port {port}).\n{tab}{entry}\
         Served at its own origin: *.{domain} needs a wildcard DNS record and certificate \
         pointing at PDO.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::page_guide::GuideEntry;

    fn mounted(guide: bool, public_url: Option<&str>) -> MountedPage {
        MountedPage {
            mount: PageMount {
                name: "demo".into(),
                source: PageSource::Directory {
                    directory: "/srv/demo".into(),
                },
                run_id: None,
                node_id: None,
                created_at: "now".into(),
                guide: guide.then(|| {
                    vec![GuideEntry {
                        title: "t".into(),
                        text: String::new(),
                        link: "#a".into(),
                    }]
                }),
                owner: None,
                project_id: None,
            },
            public_url: public_url.map(str::to_string),
            origin: None,
            pages_domain: None,
            entry: None,
        }
    }

    fn listed(mount: PageMount, entry: Option<&str>) -> ListedPage {
        ListedPage {
            mount,
            entry: entry.map(str::to_string),
        }
    }

    #[test]
    fn a_port_mount_prints_its_origin_and_the_wildcard_it_needs() {
        let mut app = mounted(false, Some("http://localhost:5172"));
        app.mount.source = PageSource::Port { port: 5150 };
        app.origin = Some("http://demo.pages.localhost:5172".into());
        app.pages_domain = Some("pages.localhost".into());
        app.entry = Some("http://localhost:5172/pages/demo/open".into());
        assert_eq!(
            mounted_text(&app, "http://localhost:5172"),
            "Mounted demo at http://demo.pages.localhost:5172/ (port 5150).\n\
             In PDO: http://localhost:5172/#/pages/demo\n\
             App alone: http://localhost:5172/pages/demo/open\n\
             Served at its own origin: *.pages.localhost needs a wildcard DNS record and \
             certificate pointing at PDO.\n"
        );
        let mut guided = mounted(true, Some("https://pdo.example.net"));
        guided.mount.source = PageSource::Port { port: 5150 };
        assert!(
            mounted_text(&guided, "http://localhost:5172")
                .contains("\nWith its guide: https://pdo.example.net/#/pages/demo\n"),
            "a guided port mount names PDO's tab, with its guide"
        );
        assert_eq!(
            list_text(&[listed(app.mount, app.entry.as_deref())]),
            "demo\t:5150\t-\tnow\t-\thttp://localhost:5172/pages/demo/open\n"
        );
    }

    #[test]
    fn a_guided_page_prints_pdo_s_view_first_under_the_public_url() {
        assert_eq!(
            mounted_text(
                &mounted(true, Some("https://pdo.example.net")),
                "http://localhost:5172"
            ),
            "Mounted demo from /srv/demo.\n\
             With its guide: https://pdo.example.net/#/pages/demo\n\
             Page alone: https://pdo.example.net/pages/demo/\n"
        );
    }

    #[test]
    fn a_page_alone_prints_its_address_under_the_daemon_s_when_an_older_daemon_sends_no_public_url()
    {
        assert_eq!(
            mounted_text(&mounted(false, None), "http://localhost:5172"),
            "Mounted demo at http://localhost:5172/pages/demo/ from /srv/demo.\n"
        );
    }

    #[test]
    fn the_list_names_the_projet_of_each_page() {
        let mut in_p = mounted(false, None).mount;
        in_p.project_id = Some("p1".into());
        in_p.run_id = Some("r1".into());
        let alone = mounted(false, None).mount;
        assert_eq!(
            list_text(&[listed(in_p, None), listed(alone, None)]),
            "demo\t/srv/demo\tr1\tnow\tp1\ndemo\t/srv/demo\t-\tnow\t-\n"
        );
    }
}
