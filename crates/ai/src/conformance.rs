use tokio::time::Instant;

use crate::error::AiError;
use crate::service::Ai;
use crate::task::Task;

pub struct Case<T: Task> {
    pub name: &'static str,
    pub input: String,
    pub expect: fn(&T::Output) -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    WrongOutput,
    Failed(AiError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseReport {
    pub name: &'static str,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub cases: Vec<CaseReport>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.cases
            .iter()
            .all(|case| case.outcome == Outcome::Passed)
    }

    pub fn failures(&self) -> impl Iterator<Item = &CaseReport> {
        self.cases
            .iter()
            .filter(|case| case.outcome != Outcome::Passed)
    }
}

pub async fn run_conformance<T: Task>(ai: &Ai, cases: &[Case<T>]) -> Report {
    let mut reports = Vec::with_capacity(cases.len());
    for case in cases {
        let started = Instant::now();
        let result = ai.run::<T>(&case.input).await;
        let outcome = match result {
            Ok(output) if started.elapsed() <= ai.budget() && (case.expect)(&output) => {
                Outcome::Passed
            }
            Ok(_) => Outcome::WrongOutput,
            Err(error) => Outcome::Failed(error),
        };
        reports.push(CaseReport {
            name: case.name,
            outcome,
        });
    }
    Report { cases: reports }
}
