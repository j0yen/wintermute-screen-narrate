//! Mock tests for hardware-deferred acceptance criteria.
//!
//! Each submodule corresponds to one AC that is in `deferred_acs:` but NOT
//! in `mock_unjustified_for:`. The mock exercises the same public API surface
//! the real test would, running against an in-process fake.

#[path = "mocks/ac7.rs"]
mod ac7;
