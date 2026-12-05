//! The Version de contrat: the one number that tells whether an extension runs
//! on a PDO.
//!
//! It is `MAJOR.MINOR`, shown to people as « Extension API 1.0 », and distinct
//! from the semver of the crates. It covers the three surfaces an extension
//! touches: the Canal d'extension (the hooks, the Host calls, the lifecycle,
//! and the JSON they carry), the UI slots (locations, contributions, commands)
//! and the shared module `@pdo/extension-ui`.
//!
//! - an **additive** change (a field with a default, a hook, a Host method, a
//!   location, a primitive) raises the **minor**;
//! - a **removal, a rename or a change of meaning** raises the **major**.
//!
//! One rule decides, in [`check_contract`]: an extension built for `N.m` runs on
//! a PDO speaking `M.n` when `N == M` and `m <= n`. While a major is
//! *transitional*, a PDO also runs the previous major, whatever its minor
//! (`OLDEST_ACCEPTED_MAJOR`). The Marketplace, the handshake and `pdo ext` all
//! call this one function.
//!
//! The React major the front shares with bundles is a pin of the front,
//! checked beside the number; moving it breaks every bundle, so it counts as a
//! removal and raises the major (the development guide explains both).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The major of [`CONTRACT_VERSION`]. The shared module `@pdo/extension-ui` has
/// the same major ([`UI_MODULE_MAJOR`](crate::UI_MODULE_MAJOR)); a structural
/// test keeps the front's copy equal to this line.
pub const CONTRACT_MAJOR: u32 = 1;

/// The minor of [`CONTRACT_VERSION`].
pub const CONTRACT_MINOR: u32 = 0;

/// The Version de contrat this PDO speaks. Defined here and nowhere else:
/// everything that shows or compares it reads this constant.
pub const CONTRACT_VERSION: ContractVersion = ContractVersion {
    major: CONTRACT_MAJOR,
    minor: CONTRACT_MINOR,
};

/// The oldest major this PDO still runs. Equal to [`CONTRACT_MAJOR`] outside a
/// transition; when a new major ships it is set to the previous one, and
/// raised again to the new one when the next major ships, so a major lives
/// until the second major after it (written in the development guide).
pub const OLDEST_ACCEPTED_MAJOR: u32 = 1;

/// `MAJOR.MINOR`, ordered by major then minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContractVersion {
    pub major: u32,
    pub minor: u32,
}

impl ContractVersion {
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

impl fmt::Display for ContractVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// What reading a Version de contrat can fail on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableContract(pub String);

impl fmt::Display for UnreadableContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not a contract version: two numbers, MAJOR.MINOR (1.0)",
            self.0
        )
    }
}

impl std::error::Error for UnreadableContract {}

impl FromStr for ContractVersion {
    type Err = UnreadableContract;

    /// `MAJOR.MINOR`, exactly two numbers.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let unreadable = || UnreadableContract(text.to_string());
        let (major, minor) = text.trim().split_once('.').ok_or_else(unreadable)?;
        Ok(Self {
            major: major.parse().map_err(|_| unreadable())?,
            minor: minor.parse().map_err(|_| unreadable())?,
        })
    }
}

impl Serialize for ContractVersion {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ContractVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Which side is too old when an extension is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldSide {
    /// The extension is built for a newer contract than the PDO speaks: update
    /// PDO.
    Pdo,
    /// The extension is built for a major this PDO no longer runs: it needs a
    /// new build from its author.
    Extension,
}

/// Why a Version de contrat is not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractRefusal {
    pub side: OldSide,
    pub built_for: ContractVersion,
    pub speaks: ContractVersion,
    pub oldest_major: u32,
}

impl ContractRefusal {
    /// The short reason, as the Marketplace words it in a tooltip:
    /// « Built for extension API v2; this PDO speaks v3 ».
    pub fn detail(&self) -> String {
        match self.side {
            OldSide::Pdo if self.built_for.major == self.speaks.major => format!(
                "Built for extension API {}; this PDO speaks {}",
                self.built_for, self.speaks
            ),
            _ => format!(
                "Built for extension API v{}; this PDO speaks v{}",
                self.built_for.major, self.speaks.major
            ),
        }
    }
}

impl fmt::Display for ContractRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.side {
            OldSide::Pdo => write!(
                f,
                "it is built for extension API {}, newer than the {} this PDO speaks: \
                 this PDO is too old for it, update PDO",
                self.built_for, self.speaks
            ),
            OldSide::Extension => write!(
                f,
                "it is built for extension API {}, and this PDO (extension API {}) no longer \
                 runs major {}: the extension is too old, ask its author for a build against \
                 extension API {} or newer",
                self.built_for, self.speaks, self.built_for.major, self.oldest_major
            ),
        }
    }
}

impl std::error::Error for ContractRefusal {}

/// The rule, the only one: whether a PDO speaking `speaks`, and running majors
/// from `oldest_major` up, accepts an extension built for `built_for`.
///
/// Accepted when the majors are equal and the extension's minor is not above
/// the PDO's; or, for a major older than the PDO's but not older than
/// `oldest_major` (a transition), whatever its minor. Otherwise the refusal
/// says which side is too old.
pub fn check_contract(
    built_for: ContractVersion,
    speaks: ContractVersion,
    oldest_major: u32,
) -> Result<(), ContractRefusal> {
    let refuse = |side| ContractRefusal {
        side,
        built_for,
        speaks,
        oldest_major,
    };
    if built_for.major > speaks.major
        || (built_for.major == speaks.major && built_for.minor > speaks.minor)
    {
        Err(refuse(OldSide::Pdo))
    } else if built_for.major < oldest_major {
        Err(refuse(OldSide::Extension))
    } else {
        Ok(())
    }
}

/// [`check_contract`] against this PDO: [`CONTRACT_VERSION`] and
/// [`OLDEST_ACCEPTED_MAJOR`]. What the handshake and the Marketplace call.
pub fn accepts_contract(built_for: ContractVersion) -> Result<(), ContractRefusal> {
    check_contract(built_for, CONTRACT_VERSION, OLDEST_ACCEPTED_MAJOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn v(major: u32, minor: u32) -> ContractVersion {
        ContractVersion::new(major, minor)
    }

    #[test]
    fn the_same_major_runs_when_the_minor_is_not_above_the_pdo_s() {
        assert!(check_contract(v(3, 0), v(3, 2), 3).is_ok());
        assert!(check_contract(v(3, 2), v(3, 2), 3).is_ok());
        let refusal = check_contract(v(3, 3), v(3, 2), 3).unwrap_err();
        assert_eq!(refusal.side, OldSide::Pdo);
    }

    #[test]
    fn a_newer_major_means_the_pdo_is_too_old() {
        let refusal = check_contract(v(4, 0), v(3, 9), 3).unwrap_err();
        assert_eq!(refusal.side, OldSide::Pdo);
        assert_eq!(
            refusal.detail(),
            "Built for extension API v4; this PDO speaks v3"
        );
        assert!(refusal.to_string().contains("this PDO is too old"));
    }

    #[test]
    fn a_major_below_the_oldest_accepted_means_the_extension_is_too_old() {
        let refusal = check_contract(v(1, 0), v(3, 0), 2).unwrap_err();
        assert_eq!(refusal.side, OldSide::Extension);
        assert!(refusal.to_string().contains("the extension is too old"));
        assert!(refusal.to_string().contains("extension API 2 or newer"));
    }

    #[test]
    fn the_previous_major_runs_during_a_transition_whatever_its_minor() {
        assert!(check_contract(v(2, 7), v(3, 0), 2).is_ok());
        assert!(check_contract(v(2, 0), v(3, 0), 2).is_ok());
        assert!(check_contract(v(1, 0), v(3, 0), 2).is_err());
    }

    #[test]
    fn it_reads_and_shows_two_numbers_and_nothing_else() {
        assert_eq!("3.0".parse(), Ok(v(3, 0)));
        assert_eq!(v(3, 12).to_string(), "3.12");
        for bad in ["3", "3.0.1", "0.52.0", "a.b", "", "3."] {
            assert!(bad.parse::<ContractVersion>().is_err(), "{bad}");
        }
        assert_eq!(serde_json::to_value(v(1, 0)).unwrap(), "1.0");
        assert_eq!(
            serde_json::from_str::<ContractVersion>("\"2.1\"").unwrap(),
            v(2, 1)
        );
    }

    #[test]
    fn this_pdo_runs_what_it_speaks_and_a_transition_is_declared_in_one_place() {
        assert!(accepts_contract(CONTRACT_VERSION).is_ok());
        assert!(OLDEST_ACCEPTED_MAJOR <= CONTRACT_MAJOR);
        assert!(
            OLDEST_ACCEPTED_MAJOR + 1 >= CONTRACT_MAJOR,
            "at most the previous major is kept"
        );
    }
}
