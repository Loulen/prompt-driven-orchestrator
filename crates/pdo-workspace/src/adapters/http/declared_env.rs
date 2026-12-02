//! The declared variables over HTTP: `GET`/`PUT /settings/env` (the instance)
//! and `/projects/{id}/env` (a Projet). Every read masks the secrets; a write
//! with a reserved name is a `400` naming it.

use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use pdo_kernel::Actor;
use tracing::error;

use crate::application::WorkspaceError;
use crate::domain::declared_env::{DeclaredVar, EnvOwner};

use super::{error as error_body, Http, ProjectSettings};

fn layer_response(result: Result<Vec<DeclaredVar>, WorkspaceError>) -> Response {
    match result {
        Ok(vars) => (StatusCode::OK, Json(vars)).into_response(),
        Err(WorkspaceError::Denied(d)) => d.into_response(),
        Err(WorkspaceError::NotFound) => error_body(StatusCode::NOT_FOUND, "project not found"),
        Err(WorkspaceError::Invalid(message)) => error_body(StatusCode::BAD_REQUEST, message),
        Err(WorkspaceError::Storage(e)) => {
            error!("{e}");
            error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "variables store unavailable",
            )
        }
        Err(WorkspaceError::Git(e)) => {
            error!("{e}");
            error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "variables store unavailable",
            )
        }
    }
}

pub(super) async fn get_instance<S: ProjectSettings>(State(http): State<Http<S>>) -> Response {
    layer_response(http.workspace.declared_env_view(&EnvOwner::Instance).await)
}

pub(super) async fn put_instance<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    Json(vars): Json<Vec<DeclaredVar>>,
) -> Response {
    layer_response(
        http.workspace
            .save_declared_env(&actor, EnvOwner::Instance, vars)
            .await,
    )
}

pub(super) async fn get_project<S: ProjectSettings>(
    State(http): State<Http<S>>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    layer_response(
        http.workspace
            .declared_env_view(&EnvOwner::Project(project_id))
            .await,
    )
}

pub(super) async fn put_project<S: ProjectSettings>(
    State(http): State<Http<S>>,
    Extension(actor): Extension<Actor>,
    AxumPath(project_id): AxumPath<String>,
    Json(vars): Json<Vec<DeclaredVar>>,
) -> Response {
    layer_response(
        http.workspace
            .save_declared_env(&actor, EnvOwner::Project(project_id), vars)
            .await,
    )
}
