//! A Runner's disk: the *Purge des caches* of a Run ([`purge`]), and what the
//! *Santé du disque* reads ([`probe`]: statvfs of a filesystem, the walk that
//! measures a Run's *Empreinte disque*). The embedded Runner runs them on the
//! daemon's disk, `pdo runner` on its own.

pub mod probe;
pub mod purge;

pub use probe::{probe_filesystem, walk_footprint, FsUsage};
pub use purge::purge_build_caches;
