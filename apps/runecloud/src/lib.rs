//! Reads Azure and Terraform plans. It never changes either.
pub mod answer;
pub mod ask;
pub mod azure;
pub mod costs;
pub mod drift;
pub mod inventory;
pub mod plan;
pub mod price;
pub mod repos;
pub mod rules;
pub mod tools;
pub mod watch;
#[cfg(any(test, feature = "pretend"))] pub mod pretend;
#[cfg(windows)] pub mod keep;
#[cfg(windows)] pub mod shell;
