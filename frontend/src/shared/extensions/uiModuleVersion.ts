/**
 * The shared module `@pdo/extension-ui` (ADR-0081, amendment #32).
 * `UI_MODULE_VERSION` is the version of `pdo-extension-api`; `UI_MODULE_MAJOR`
 * is the major of the Version de contrat (`CONTRACT_MAJOR`,
 * `crates/pdo-extension-api/src/contract.rs`), so one number says whether a
 * bundle fits. A bundle built against another major is not loaded
 * (`store.ts`), as for React. A structural test
 * (`crates/tidy/tests/shared_module.rs`, at every level of `make test`) fails when these lines
 * drift from those two sources.
 */
export const UI_MODULE_VERSION = "0.64.18";
export const UI_MODULE_MAJOR = 1;
