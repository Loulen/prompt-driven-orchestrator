//! The last delta of a Tentative on the daemon's end (protocol revision 8,
//! CORE-581): once the session of a Tentative stopped, the Runner sends what
//! its transcript gained since the Fin de nœud (what the harness wrote in
//! stopping, often the result of `pdo complete`). The daemon takes one per
//! Tentative, after its Fin de nœud, at the mirror's length, then closes it.

use tracing::info;

use super::RemoteRunner;
use crate::adapters::transcript_files;
use crate::domain::contract::{MirrorVerdict, TranscriptDelta, TranscriptLength, MAX_DELTA_BYTES};

impl RemoteRunner {
    /// `delta`, a last delta, into the mirror: added when its Tentative's
    /// Fin de nœud came, no last delta of it was taken yet, and its offset
    /// follows the mirror's length; refused otherwise, with that length.
    /// The first last delta after the Fin de nœud closes the Tentative,
    /// taken or not: the Runner sends only one.
    pub(super) fn mirror_last_delta(
        &self,
        delta: &TranscriptDelta,
    ) -> anyhow::Result<TranscriptLength> {
        let _writing = self.transcripts.lock().unwrap_or_else(|e| e.into_inner());
        let (conversation, length) = self.mirrored_of(delta)?;
        let open = {
            let mut state = self.state();
            state.transcripts_ended.contains(&delta.key)
                && state.last_delta_taken.insert(delta.key.clone())
        };
        let verdict = if delta.restart {
            MirrorVerdict::Refuse
        } else {
            MirrorVerdict::rule(length, delta.offset, false)
        };
        let (length, accepted) = if open && verdict == MirrorVerdict::Append {
            let bytes = transcript_files::gunzip_at_most(&delta.gzip, MAX_DELTA_BYTES)?;
            let length =
                transcript_files::append_confined(&conversation, &delta.file, &bytes, false)?;
            info!(
                "runner `{}`: {}: last transcript delta of {} taken, {} bytes after its Fin de \
                 nœud",
                self.name,
                delta.key,
                delta.file,
                bytes.len()
            );
            (length, true)
        } else {
            info!(
                "runner `{}`: {}: last transcript delta at {} refused (the mirror holds {length} \
                 bytes of {}, {})",
                self.name,
                delta.key,
                delta.offset,
                delta.file,
                if open {
                    "not where it ends"
                } else {
                    "no Fin de nœud before it, or a last delta already taken"
                }
            );
            (length, false)
        };
        Ok(TranscriptLength {
            key: delta.key.clone(),
            file: delta.file.clone(),
            length,
            accepted,
            restart: false,
        })
    }

    /// The folder of the mirror that holds `delta`'s file, and the length
    /// of that file there. The caller holds the transcripts' lock.
    pub(super) fn mirrored_of(
        &self,
        delta: &TranscriptDelta,
    ) -> anyhow::Result<(std::path::PathBuf, u64)> {
        let placement = self.placement(&delta.key.run_id)?;
        let conversation = Self::mirror_conversation(
            &placement.daemon_root,
            &delta.key.run_id,
            &delta.harness,
            &placement.to_daemon(&delta.working_dir),
        )?;
        let length = transcript_files::confined_len(&conversation, &delta.file)?;
        Ok((conversation, length))
    }
}
