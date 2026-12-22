use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::domain::{Effort, ModelRef};
use crate::error::{AppError, AppResult};

pub const MAX_STEPS: usize = 12;
pub const MAX_ROUNDS: u32 = 20;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StepKind {
    Plan,
    Work,
    Check,
    Review,
    Fix,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkflowStep {
    pub id: String,
    pub kind: StepKind,
    pub title: String,
    #[serde(default)]
    pub instructions: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelRef>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub rounds: u32,
    #[serde(default)]
    pub pause: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub steps: Vec<WorkflowStep>,
    #[serde(default)]
    pub built_in: bool,
    #[serde(default)]
    pub edited: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StepState {
    Pending,
    Running,
    Done,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunStep {
    pub step: WorkflowStep,
    pub state: StepState,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkflowStatus {
    Running,
    Waiting,
    Stopped,
    Failed,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkflowRun {
    pub chat_id: String,
    pub workflow_id: String,
    pub name: String,
    pub steps: Vec<RunStep>,
    pub position: u32,
    pub round: u32,
    pub status: WorkflowStatus,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub request: String,
    pub started_at: i64,
}

impl WorkflowRun {
    pub fn new(chat_id: &str, workflow: &Workflow, request: &str, at: i64) -> Self {
        Self {
            chat_id: chat_id.into(),
            workflow_id: workflow.id.clone(),
            name: workflow.name.clone(),
            steps: workflow
                .steps
                .iter()
                .cloned()
                .map(|step| RunStep {
                    step,
                    state: StepState::Pending,
                    note: None,
                })
                .collect(),
            position: 0,
            round: 0,
            status: WorkflowStatus::Running,
            note: None,
            request: request.into(),
            started_at: at,
        }
    }

    pub fn current(&self) -> Option<&RunStep> {
        self.steps.get(self.position as usize)
    }

    pub fn go_to(&mut self, position: usize) {
        self.position = position as u32;
        self.round = 0;
        for s in self.steps.iter_mut().skip(position) {
            s.state = StepState::Pending;
            s.note = None;
        }
    }

    pub fn builder_before(&self, position: usize) -> Option<&WorkflowStep> {
        self.steps[..position.min(self.steps.len())]
            .iter()
            .rev()
            .map(|s| &s.step)
            .find(|s| s.kind == StepKind::Work)
    }

    pub fn swap_model(&mut self, position: usize, model: &ModelRef) {
        let old = self.steps.get(position).and_then(|s| s.step.model.clone());
        for s in self.steps.iter_mut().skip(position) {
            if s.step.model == old {
                s.step.model = Some(model.clone());
                s.step.effort = None;
            }
        }
    }
}

struct Line(StepKind, &'static str, &'static str, u32, bool);

const TESTS_FIRST: &str = "Write the tests for this request first, before any of the code they test. Cover the \
behaviour that was asked for and the edge cases that matter, in the style and place this project already uses for \
tests. Don't write the code itself yet: the tests are expected to fail for now.";

const MAKE_PASS: &str = "Now write the code that makes those tests pass and completes the request. Change a test only \
if it is wrong, and say why.";

fn built(id: &str, name: &str, description: &str, lines: &[Line]) -> Workflow {
    Workflow {
        id: format!("builtin:{id}"),
        name: name.into(),
        description: description.into(),
        steps: lines
            .iter()
            .enumerate()
            .map(|(i, l)| WorkflowStep {
                id: format!("{id}-{}", i + 1),
                kind: l.0,
                title: l.1.into(),
                instructions: l.2.into(),
                model: None,
                effort: None,
                command: String::new(),
                rounds: l.3,
                pause: l.4,
            })
            .collect(),
        built_in: true,
        edited: false,
    }
}

pub fn built_in() -> Vec<Workflow> {
    use StepKind::{Check, Plan, Review, Work};
    vec![
        built(
            "full",
            "Plan, build, test, review",
            "You agree on a plan first. Then it is built, tested until the tests pass, and reviewed.",
            &[
                Line(Plan, "Plan", "", 0, true),
                Line(Work, "Build", "", 0, false),
                Line(Check, "Test", "", 5, false),
                Line(Review, "Review", "", 1, false),
            ],
        ),
        built(
            "build-test",
            "Build and test",
            "Starts right away and keeps fixing until your tests pass.",
            &[
                Line(Work, "Build", "", 0, false),
                Line(Check, "Test", "", 5, false),
            ],
        ),
        built(
            "tests-first",
            "Tests first",
            "Writes the tests for your request, then the code that makes them pass.",
            &[
                Line(Work, "Write the tests", TESTS_FIRST, 0, false),
                Line(Work, "Build", MAKE_PASS, 0, false),
                Line(Check, "Test", "", 5, false),
            ],
        ),
        built(
            "build-review",
            "Build and review",
            "A second look at the finished work, with the points it raises fixed.",
            &[
                Line(Work, "Build", "", 0, false),
                Line(Review, "Review", "", 2, false),
            ],
        ),
        built(
            "fix-tests",
            "Fix until tests pass",
            "Runs your tests and repairs the code until they all pass.",
            &[Line(Check, "Test", "", 8, false)],
        ),
    ]
}

pub fn tidy(mut w: Workflow) -> AppResult<Workflow> {
    w.name = w.name.trim().chars().take(60).collect();
    w.description = w.description.trim().chars().take(200).collect();
    if w.name.is_empty() {
        return Err(AppError::invalid("Give the workflow a name."));
    }
    if w.steps.is_empty() {
        return Err(AppError::invalid("Add at least one step."));
    }
    if w.steps.len() > MAX_STEPS {
        return Err(AppError::invalid(format!(
            "A workflow can have up to {MAX_STEPS} steps."
        )));
    }
    for (i, s) in w.steps.iter_mut().enumerate() {
        if s.kind == StepKind::Fix {
            return Err(AppError::invalid("That kind of step can't be saved."));
        }
        s.title = s.title.trim().chars().take(40).collect();
        if s.title.is_empty() {
            return Err(AppError::invalid(format!("Give step {} a name.", i + 1)));
        }
        s.instructions = s.instructions.trim().to_string();
        s.command = s.command.trim().to_string();
        s.rounds = s.rounds.min(MAX_ROUNDS);
        if s.id.is_empty() {
            s.id = crate::util::new_id();
        }
        if s.kind != StepKind::Check {
            s.command.clear();
        }
        if !matches!(s.kind, StepKind::Check | StepKind::Review) {
            s.rounds = 0;
        }
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_workflows_are_valid() {
        for w in built_in() {
            let tidied = tidy(w.clone()).unwrap();
            assert_eq!(tidied.steps.len(), w.steps.len());
            assert_eq!(tidied.steps[0].rounds, w.steps[0].rounds);
        }
    }

    #[test]
    fn saving_cleans_steps() {
        let mut w = built_in().remove(0);
        w.steps[1].command = "rm".into();
        w.steps[1].rounds = 4;
        w.steps[2].rounds = 400;
        let w = tidy(w).unwrap();
        assert_eq!(w.steps[1].command, "");
        assert_eq!(w.steps[1].rounds, 0);
        assert_eq!(w.steps[2].rounds, MAX_ROUNDS);
        let mut nameless = w.clone();
        nameless.steps[0].title = "  ".into();
        assert!(tidy(nameless).is_err());
        let mut hidden = w;
        hidden.steps[0].kind = StepKind::Fix;
        assert!(tidy(hidden).is_err());
    }

    #[test]
    fn a_run_steps_back_and_changes_models() {
        let mut run = WorkflowRun::new("c", &built_in()[0], "m", 5);
        for s in &mut run.steps {
            s.state = StepState::Done;
        }
        run.go_to(2);
        assert_eq!(run.steps[1].state, StepState::Done);
        assert_eq!(run.steps[2].state, StepState::Pending);
        assert_eq!(run.builder_before(3).unwrap().title, "Build");
        assert!(run.builder_before(1).is_none());
        let own = ModelRef {
            provider_id: "p".into(),
            model_id: "own".into(),
        };
        let other = ModelRef {
            provider_id: "p".into(),
            model_id: "other".into(),
        };
        run.steps[3].step.model = Some(own.clone());
        run.swap_model(1, &other);
        assert_eq!(run.steps[0].step.model, None);
        assert_eq!(run.steps[1].step.model.as_ref(), Some(&other));
        assert_eq!(run.steps[3].step.model.as_ref(), Some(&own));
    }
}
