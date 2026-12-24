//! The pure rules of the platform context. No I/O here: storage, processes,
//! HTTP and the environment are reached through the ports of `application`.

pub mod attempt;
pub mod audit;
pub mod bug_report;
pub mod changelog;
pub mod install;
pub mod mount_access;
pub mod page_guide;
pub mod page_mount;
pub mod page_validator;
pub mod port_proxy;
pub mod release;
pub mod release_channel;
pub mod same_site;
pub mod service_health;
pub mod service_unit;
pub mod unit_diff;
pub mod update_check;
pub mod update_plan;
pub mod update_rollback;
pub mod update_snapshot;
pub mod update_status;
