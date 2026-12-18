//! Stage 2 (ADR-0080): the use cases of the platform context against in-memory
//! adapters of their ports. The real wiring is proven at stage 4, by the
//! daemon's integration tests.

mod fakes;

mod audit;
mod pages;
mod port_mount_entry;
mod port_routing;
mod service;
mod service_refresh;
mod update;
