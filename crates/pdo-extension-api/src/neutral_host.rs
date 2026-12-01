//! The host of an extension alone, outside any daemon.

use crate::{Actor, Attributes, Authorization, EntityRef, ExtensionEvent, Host, OperationApplied};

/// The host of an extension alone: everything allowed, events go nowhere, no
/// attribute. The one an [`ExtensionContext`](crate::ExtensionContext) holds
/// until the core gives its own, and a stand-in for an extension's tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NeutralHost;

impl Host for NeutralHost {
    fn authorize(&self, _actor: &Actor, _operation: &crate::Operation) -> Authorization {
        Authorization::Allow
    }

    fn publish(&self, _event: ExtensionEvent) {}

    fn applied(&self, _applied: OperationApplied) {}

    fn on_create(&self, _actor: &Actor, _entity: &EntityRef) -> Attributes {
        Attributes::new()
    }
}
