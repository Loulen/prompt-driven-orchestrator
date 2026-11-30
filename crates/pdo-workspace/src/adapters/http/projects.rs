//! `/projects*`: a Projet is the middle tier of the harness axis and a named
//! grouping of member repo paths. Nothing is seeded: a row exists only once a
//! human names a group or attaches a setting (ADR-0046).

use axum::extract::{Path as AxumPath, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::attributes::AttributeFilter;
use pdo_kernel::Actor;
use tracing::error;

use crate::application::{MemberRemoved, WorkspaceError};
use crate::domain::project::Project;

use super::dto::{
    CreateProjectRequest, DeletedProjectDto, PatchProjectRequest, ProjectDto, ProjectMemberRequest,
    ProjectMemberRoleRequest,
};
use super::{error as error_body, Http, ProjectSettings};

fn store_error() -> Response {
    error_body(
        StatusCode::INTERNAL_SERVER_ERROR,
        "project store unavailable",
    )
}

fn no_such_project() -> Response {
    (StatusCode::NOT_FOUND, "no such project").into_response()
}

/// `project` on the wire, with its attributes.
async fn project_json<S: ProjectSettings>(http: &Http<S>, project: Project) -> Response {
    let project = http.workspace.with_attributes(project).await;
    Json(ProjectDto::from_project::<S>(project)).into_response()
}

/// The response of a use case that failed, in the project routes' vocabulary.
fn failure(err: WorkspaceError) -> Response {
    match err {
        WorkspaceError::Denied(d) => d.into_response(),
        WorkspaceError::Invalid(message) => error_body(StatusCode::BAD_REQUEST, message),
        WorkspaceError::NotFound => no_such_project(),
        WorkspaceError::Storage(e) => {
            error!("{e}");
            store_error()
        }
        WorkspaceError::Git(e) => {
            error!("{e}");
            store_error()
        }
    }
}

/// `GET /projects[?attr.<id>/<key>=<value>…]`: the Projets the caller may
/// read (CORE-5).
pub(super) async fn list<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    RawQuery(query): RawQuery,
) -> Response {
    let filter = AttributeFilter::from_query(query.as_deref());
    match http.workspace.readable_projects(&actor, filter).await {
        Ok(projects) => Json(
            projects
                .into_iter()
                .map(ProjectDto::from_project::<S>)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => {
            error!("failed to list projects: {e}");
            store_error()
        }
    }
}

/// `GET /projects/deleted`: the deleted Projets the caller may read (CORE-96).
pub(super) async fn deleted<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    match http.workspace.readable_deleted_projects(&actor).await {
        Ok(projects) => Json(
            projects
                .into_iter()
                .map(|p| DeletedProjectDto {
                    id: p.id,
                    name: p.name,
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => {
            error!("failed to list deleted projects: {e}");
            store_error()
        }
    }
}

/// `GET /projects/{id}`: `403` when the caller may not read it (CORE-5).
pub(super) async fn get<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    match http.workspace.readable_project(&actor, &project_id).await {
        Ok(project) => Json(ProjectDto::from_project::<S>(project)).into_response(),
        Err(e) => failure(e),
    }
}

pub(super) async fn create<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    Json(req): Json<CreateProjectRequest>,
) -> Response {
    match http
        .workspace
        .create_project(&actor, &req.name, &req.members)
        .await
    {
        Ok(project) => (
            StatusCode::CREATED,
            Json(ProjectDto::from_project::<S>(project)),
        )
            .into_response(),
        Err(e) => failure(e),
    }
}

pub(super) async fn patch<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
    Json(req): Json<PatchProjectRequest<S::AgentChoice, S::Skill>>,
) -> Response {
    let update = req.into_update::<S>();
    match http
        .workspace
        .update_project(&actor, &project_id, update)
        .await
    {
        Ok(project) => project_json::<S>(&http, project).await,
        Err(e) => failure(e),
    }
}

pub(super) async fn delete<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    match http.workspace.delete_project(&actor, &project_id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => failure(e),
    }
}

pub(super) async fn add_member<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
    Json(req): Json<ProjectMemberRequest>,
) -> Response {
    match http
        .workspace
        .add_project_member(&actor, &project_id, &req.path)
        .await
    {
        Ok(Some(project)) => project_json::<S>(&http, project).await,
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => failure(e),
    }
}

pub(super) async fn remove_member<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
    Json(req): Json<ProjectMemberRequest>,
) -> Response {
    match http
        .workspace
        .remove_project_member(&actor, &project_id, &req.path)
        .await
    {
        Ok(MemberRemoved::Untouched(project)) | Ok(MemberRemoved::Detached(Some(project))) => {
            project_json::<S>(&http, project).await
        }
        Ok(MemberRemoved::Detached(None)) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => failure(e),
    }
}

/// `PATCH /projects/{id}/members`: the Rôle de dépôt of one member, and the
/// branche source it fixes. A body naming neither is a 400.
pub(super) async fn set_member_role<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
    Json(req): Json<ProjectMemberRoleRequest>,
) -> Response {
    if req.role.is_none() && req.source_branch.is_none() {
        return error_body(
            axum::http::StatusCode::BAD_REQUEST,
            "name a `role` or a `source_branch` for the repository".to_string(),
        );
    }
    // A bad branch name is refused before anything is written.
    if let Some(branch) = &req.source_branch {
        if let Err(message) = crate::domain::project::member_branch(branch.as_deref()) {
            return error_body(axum::http::StatusCode::BAD_REQUEST, message);
        }
    }
    let mut project = None;
    if let Some(role) = req.role {
        match http
            .workspace
            .set_project_member_role(&actor, &project_id, &req.path, role.into())
            .await
        {
            Ok(updated) => project = Some(updated),
            Err(e) => return failure(e),
        }
    }
    if let Some(branch) = &req.source_branch {
        match http
            .workspace
            .set_project_member_branch(&actor, &project_id, &req.path, branch.as_deref())
            .await
        {
            Ok(updated) => project = Some(updated),
            Err(e) => return failure(e),
        }
    }
    match project {
        Some(project) => project_json::<S>(&http, project).await,
        None => failure(crate::application::WorkspaceError::NotFound),
    }
}
