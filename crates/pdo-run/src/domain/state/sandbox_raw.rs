//! The frozen sandbox keys of a `RunStarted` that were present but unreadable:
//! internal to the projection, `skip`ped on the wire, kept only so the sandbox
//! prep fails LOUD with the offending value in its reason. Silently
//! re-resolving would change what the nodes that already launched saw, which is
//! exactly what the freeze protects against (ADR-0031 §6).

/// One raw value per frozen sandbox key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SandboxRawErrors {
    /// The raw `sandbox_entries` value (#432).
    pub entries: Option<String>,
    /// The raw `sandbox_env` value (#468): the prep would otherwise pose a
    /// different environment than the nodes that already launched saw.
    pub env: Option<String>,
    /// The raw `sandbox_image` value (#467): the prep would otherwise start a
    /// container in a *different image* than the nodes that already ran in.
    pub image: Option<String>,
}
