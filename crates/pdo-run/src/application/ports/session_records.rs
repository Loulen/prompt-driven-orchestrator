//! The sessions of the extensions, as the session context holds them.

use pdo_session::domain::hosted::HostedRecord;

/// The records of the sessions the Runs de session execute.
pub trait SessionRecords: Send + Sync {
    /// The session of a Run stands as `record` at the event `seq` of its log.
    fn follow(&self, record: HostedRecord, seq: i64);

    /// The sessions of the Runs as this daemon starts, each with the last
    /// event of its log.
    fn follow_at_boot(&self, followed: Vec<(HostedRecord, i64)>);

    /// The session named `id`.
    fn by_id(&self, id: &str) -> Option<HostedRecord>;

    /// The Run of the session `id` is archived, or erased: the session is
    /// forgotten, and its key free.
    fn forget(&self, id: &str);

    /// Every session, in the order they were opened.
    fn all(&self) -> Vec<HostedRecord>;
}
