//! The use cases of the platform context, one per file, and the ports they need
//! (`ports.rs`). Every mutation builds an Operation and goes through the
//! Autorisation d'opération before it touches anything.

pub mod apply_update;
pub mod bug_report;
pub mod check_for_update;
pub mod enter_port_mount;
pub mod get_changelog;
pub mod get_update_status;
pub mod install_service;
pub mod list_audit;
pub mod mount_page;
pub mod page_journal;
pub mod place_older_pages;
pub mod place_page_mount;
pub mod ports;
pub mod read_attempt_log;
pub mod read_pages;
pub mod record_audit;
pub mod refresh_service;
pub mod release_run_pages;
pub mod route_port_mount;
pub mod service_status;
pub mod uninstall_service;
pub mod unmount_page;
pub mod update_context;
