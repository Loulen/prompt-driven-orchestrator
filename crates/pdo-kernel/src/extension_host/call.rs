//! The relay of the Appel entre Extensions: the callee's `on_call`, compiled
//! or installed, on a blocking thread (an installed callee waits for its process).

use pdo_extension_api::{CallRefused, ExtensionCall, ExtensionCalling};

use super::Extensions;
use crate::Actor;

/// Ask `callee` for `name` on behalf of `actor`, as the extension `caller`.
pub(super) fn relay(
    extensions: &Extensions,
    caller: &str,
    actor: &Actor,
    callee: &str,
    name: &str,
    payload: serde_json::Value,
) -> ExtensionCalling {
    let Some(extension) = extensions
        .iter()
        .find(|(manifest, _)| manifest.id == callee)
        .map(|(_, extension)| extension)
    else {
        return Box::pin(std::future::ready(Err(CallRefused::absent(callee))));
    };
    let call = ExtensionCall::new(caller, actor.clone(), name, payload);
    let callee = callee.to_string();
    Box::pin(async move {
        let answered = tokio::task::spawn_blocking(move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| extension.on_call(&call)))
        })
        .await;
        match answered {
            Ok(Ok(answer)) => answer,
            _ => {
                tracing::error!("extension `{callee}` panicked in on_call");
                Err(CallRefused::failed(format!(
                    "extension `{callee}` failed to answer"
                )))
            }
        }
    })
}
