//! Reads Azure and Terraform plans, and never changes either. With leave, it can propose a change as a draft pull request.
pub mod answer;
pub mod ask;
pub mod azure;
pub mod costs;
pub mod drift;
pub mod inventory;
pub mod logs;
pub mod moves;
pub mod plan;
pub mod price;
pub mod repos;
pub mod rules;
pub mod tasks;
pub mod tools;
pub mod watch;
#[cfg(any(test, feature = "pretend"))] pub mod pretend;
#[cfg(windows)] pub mod keep;
#[cfg(windows)] pub mod shell;
