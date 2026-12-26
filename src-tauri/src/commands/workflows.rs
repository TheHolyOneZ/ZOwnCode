use tauri::AppHandle;

use super::St;
use crate::agent::UserInput;
use crate::agent::workflow::{self, GoOn};
use crate::domain::ModelRef;
use crate::error::{AppError, AppResult};
use crate::util::new_id;
use crate::workflows::{Workflow, WorkflowRun, tidy};

#[tauri::command(async)]
pub fn list_workflows(state: St<'_>) -> AppResult<Vec<Workflow>> {
    state.db.list_workflows()
}

#[tauri::command(async)]
pub fn save_workflow(state: St<'_>, workflow: Workflow) -> AppResult<Workflow> {
    let mut workflow = tidy(workflow)?;
    workflow.built_in = workflow.id.starts_with("builtin:");
    workflow.edited = workflow.built_in;
    if workflow.id.is_empty() {
        workflow.id = new_id();
    }
    state.db.save_workflow(&workflow)?;
    Ok(workflow)
}

#[tauri::command(async)]
pub fn delete_workflow(state: St<'_>, id: String) -> AppResult<Vec<Workflow>> {
    state.db.delete_workflow(&id)?;
    state.db.list_workflows()
}

#[tauri::command(async)]
pub fn list_workflow_runs(state: St<'_>) -> AppResult<Vec<WorkflowRun>> {
    state.db.list_workflow_runs()
}

#[tauri::command(async)]
pub fn start_workflow(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    workflow_id: String,
    input: UserInput,
) -> AppResult<()> {
    let workflow = state
        .db
        .list_workflows()?
        .into_iter()
        .find(|w| w.id == workflow_id)
        .ok_or_else(|| AppError::not_found("That workflow no longer exists."))?;
    workflow::start(state.inner().clone(), app, &chat_id, &workflow, input)
}

#[tauri::command(async)]
pub fn continue_workflow(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    how: GoOn,
    model: Option<ModelRef>,
) -> AppResult<()> {
    workflow::go_on(state.inner().clone(), app, &chat_id, how, model)
}

#[tauri::command(async)]
pub fn dismiss_workflow(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<()> {
    if state
        .db
        .workflow_run(&chat_id)?
        .is_some_and(|r| r.status == crate::workflows::WorkflowStatus::Running)
        && state.runs.busy(&chat_id)
    {
        return Err(AppError::invalid("Stop the workflow first."));
    }
    workflow::drop_run(&state, &app, &chat_id)
}

#[tauri::command(async)]
pub fn find_test_command(state: St<'_>, project_ids: Vec<String>) -> Option<String> {
    let projects = state.db.projects_at(&project_ids, None);
    workflow::test_command(&projects).map(|(command, _)| command)
}
