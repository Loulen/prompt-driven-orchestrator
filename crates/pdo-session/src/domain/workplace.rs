//! Where a Run de session works, from the folder its extension asks for: a
//! folder of the daemon's machine, used as it is, a copy of a repository of its
//! Projet, or an empty folder. An imposed Sandbox floor leaves only the last
//! two: no folder of the daemon's machine is given to an agent it confines.

use std::path::PathBuf;

use pdo_extension_api::HostedFolder;

/// Where the session works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Workplace {
    /// In a folder of the daemon's machine, where the core writes nothing.
    InPlace(FolderLookup),
    /// In a copy of a repository of its Projet (its primary one when none is
    /// named), on a branch of its own, started from `branch` (the
    /// repository's default one when none is named).
    Copy {
        repository: Option<String>,
        branch: Option<String>,
    },
    /// In an empty folder of its own.
    Empty,
}

/// A folder of the daemon's machine left to look up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderLookup {
    Path(PathBuf),
    /// The primary repository of the Projet.
    ProjectRepo(String),
    Home,
}

/// Why a folder gives no workplace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    /// A path that is not absolute.
    Relative(String),
    /// A repository of a Projet was asked for, with no Projet.
    NoProject,
    /// A folder of the daemon's machine, under an imposed floor.
    UnderFloor,
}

/// The workplace of a session asking for `folder` in the Projet `project`,
/// `under_floor` when an extension imposes one.
pub fn workplace(
    folder: &HostedFolder,
    project: Option<&str>,
    under_floor: bool,
) -> Result<Workplace, FolderError> {
    let in_place = |lookup| Ok(Workplace::InPlace(lookup));
    match (folder, project) {
        (HostedFolder::Path { path }, _) => {
            let absolute = PathBuf::from(path);
            if !absolute.is_absolute() {
                Err(FolderError::Relative(path.clone()))
            } else if under_floor {
                Err(FolderError::UnderFloor)
            } else {
                in_place(FolderLookup::Path(absolute))
            }
        }
        (HostedFolder::ProjectRepo | HostedFolder::RepositoryCopy { .. }, None) => {
            Err(FolderError::NoProject)
        }
        (HostedFolder::ProjectRepo, Some(_)) if under_floor => Ok(Workplace::Copy {
            repository: None,
            branch: None,
        }),
        (HostedFolder::ProjectRepo, Some(project)) => {
            in_place(FolderLookup::ProjectRepo(project.to_string()))
        }
        (HostedFolder::RepositoryCopy { repository, branch }, Some(_)) => Ok(Workplace::Copy {
            repository: named(repository),
            branch: named(branch),
        }),
        (HostedFolder::Empty, _) => Ok(Workplace::Empty),
        _ if under_floor => Ok(Workplace::Empty),
        _ => in_place(FolderLookup::Home),
    }
}

fn named(value: &Option<String>) -> Option<String> {
    let value = value.as_deref()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(path: &str) -> HostedFolder {
        HostedFolder::Path { path: path.into() }
    }

    #[test]
    fn without_a_floor_a_folder_of_the_machine_is_used_as_it_is() {
        let of = |folder: &HostedFolder, project| workplace(folder, project, false);
        assert_eq!(
            of(&path("/w"), None),
            Ok(Workplace::InPlace(FolderLookup::Path("/w".into())))
        );
        assert_eq!(
            of(&HostedFolder::ProjectRepo, Some("p1")),
            Ok(Workplace::InPlace(FolderLookup::ProjectRepo("p1".into())))
        );
        assert_eq!(
            of(&HostedFolder::Home, None),
            Ok(Workplace::InPlace(FolderLookup::Home))
        );
        assert_eq!(
            of(&path("w"), None),
            Err(FolderError::Relative("w".into())),
            "never a path relative to the daemon's own folder"
        );
    }

    #[test]
    fn under_a_floor_a_session_gets_a_copy_or_an_empty_folder_never_a_path() {
        let of = |folder: &HostedFolder, project| workplace(folder, project, true);
        let default_copy = Workplace::Copy {
            repository: None,
            branch: None,
        };
        assert_eq!(of(&path("/w"), Some("p1")), Err(FolderError::UnderFloor));
        assert_eq!(of(&HostedFolder::ProjectRepo, Some("p1")), Ok(default_copy));
        assert_eq!(of(&HostedFolder::Home, None), Ok(Workplace::Empty));
    }

    #[test]
    fn a_copy_and_an_empty_folder_are_the_same_with_or_without_a_floor() {
        for under_floor in [false, true] {
            assert_eq!(
                workplace(
                    &HostedFolder::copy_of("/r", Some("  ".into())),
                    Some("p1"),
                    under_floor
                ),
                Ok(Workplace::Copy {
                    repository: Some("/r".into()),
                    branch: None
                })
            );
            assert_eq!(
                workplace(&HostedFolder::Empty, None, under_floor),
                Ok(Workplace::Empty)
            );
            for folder in [HostedFolder::ProjectRepo, HostedFolder::copy_at("b")] {
                assert_eq!(
                    workplace(&folder, None, under_floor),
                    Err(FolderError::NoProject)
                );
            }
        }
    }
}
