use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use thiserror::Error;

/// Errors returned by the local RouteLoom daemon.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("{0}")]
    BadRequest(String),

    #[error("{0}")]
    Unauthorized(String),

    #[error("{0}")]
    Forbidden(String),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Conflict(String),

    #[error(transparent)]
    Store(#[from] routeloom_store::StoreError),

    #[error(transparent)]
    Graph(#[from] routeloom_graph::GraphError),

    #[error(transparent)]
    Port(#[from] routeloom_ports::PortError),

    #[error(transparent)]
    Model(#[from] routeloom_model::ModelError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

impl ServerError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) | Self::Model(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_)
            | Self::Graph(
                routeloom_graph::GraphError::EntityNotFound(_)
                | routeloom_graph::GraphError::DecisionNotFound(_)
                | routeloom_graph::GraphError::SurfaceNotFound(_)
                | routeloom_graph::GraphError::ZoneNotFound(_),
            )
            | Self::Store(routeloom_store::StoreError::ProposalNotFound(_)) => {
                StatusCode::NOT_FOUND
            }
            Self::Conflict(_)
            | Self::Store(
                routeloom_store::StoreError::ProposalNotPending(_, _)
                | routeloom_store::StoreError::AlreadyInitialized(_),
            ) => StatusCode::CONFLICT,
            Self::Store(_) | Self::Graph(_) | Self::Port(_) | Self::Io(_) | Self::Json(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }
}

impl IntoResponse for ServerError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = Json(json!({ "error": self.to_string() }));
        (status, body).into_response()
    }
}
