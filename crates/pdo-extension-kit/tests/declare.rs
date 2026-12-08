//! `#[extension]` declares exactly the hooks the `impl` block overrides.

use pdo_extension_kit::channel::{Hook, HookSet};
use pdo_extension_kit::{
    Actor, Authorization, Extension, Manifest, NodeEnv, NodeLaunch, Operation,
};

struct Guard;

#[pdo_extension_kit::extension]
impl Extension for Guard {
    fn manifest(&self) -> Manifest {
        Manifest::new("guard", "Guard", "0.1.0")
    }
    fn authorize(&self, _: &Actor, _: &Operation) -> Authorization {
        Authorization::Allow
    }
    fn on_event(&self, _: &serde_json::Value) {}
    fn node_env(&self, _: &NodeLaunch) -> NodeEnv {
        NodeEnv::new()
    }
}

struct Bare;

#[pdo_extension_kit::extension]
impl Extension for Bare {
    fn manifest(&self) -> Manifest {
        Manifest::new("bare", "Bare", "0.1.0")
    }
}

struct Undeclared;

impl Extension for Undeclared {
    fn manifest(&self) -> Manifest {
        Manifest::new("undeclared", "Undeclared", "0.1.0")
    }
}

#[test]
fn the_attribute_declares_what_the_block_overrides() {
    assert_eq!(
        Guard.hooks(),
        Some(HookSet::of([
            Hook::Authorize,
            Hook::OnEvent,
            Hook::NodeEnv,
            Hook::SessionEnv, // the default `session_env` answers `node_env` for a Node
        ]))
    );
}

#[test]
fn an_extension_that_overrides_no_hook_declares_none() {
    assert_eq!(Bare.hooks(), Some(HookSet::default()));
}

#[test]
fn an_extension_without_the_attribute_declares_nothing_and_gets_every_hook() {
    assert_eq!(Undeclared.hooks(), None);
}
