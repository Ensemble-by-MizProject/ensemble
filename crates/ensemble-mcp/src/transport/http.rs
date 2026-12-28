use crate::security::verify_bearer_token;
use crate::server::McpHandler;
use axum::extract::{Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Router;
use http::{header::AUTHORIZATION, StatusCode};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
struct HttpAuthState {
    token: String,
    handler: Arc<McpHandler>,
}

async fn bearer_auth_middleware(
    State(auth): State<HttpAuthState>,
    req: Request,
    next: Next,
) -> Response {
    let provided = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");

    if !verify_bearer_token(&auth.token, provided) {
        auth.handler.security().audit.record(
            "auth_rejected",
            "http-client",
            "/mcp",
            "Rejected unauthenticated or invalid Bearer token request",
        );
        return (
            StatusCode::UNAUTHORIZED,
            "Unauthorized: valid Bearer token required",
        )
            .into_response();
    }

    next.run(req).await
}

pub async fn bind_loopback_http(preferred_port: u16, base_default: u16) -> Result<(TcpListener, u16), String> {
    let base = if preferred_port == 0 {
        base_default
    } else {
        preferred_port
    };

    for offset in 0..=20u16 {
        if let Some(candidate) = base.checked_add(offset) {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", candidate)).await {
                let port = listener
                    .local_addr()
                    .map(|a| a.port())
                    .unwrap_or(candidate);
                return Ok((listener, port));
            }
        }
    }

    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("Failed to bind Streamable HTTP listener: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed to read bound HTTP port: {}", e))?
        .port();
    Ok((listener, port))
}

pub async fn serve_streamable_http(
    handler: Arc<McpHandler>,
    listener: TcpListener,
    port: u16,
    bearer_token: String,
    shutdown: CancellationToken,
) -> Result<(), String> {
    let mut config = StreamableHttpServerConfig::default().enforce_origin_validation();
    config.cancellation_token = shutdown.clone();
    config.allowed_hosts = vec![
        format!("127.0.0.1:{}", port),
        format!("localhost:{}", port),
        "127.0.0.1".to_string(),
        "localhost".to_string(),
    ];

    let svc_handler = Arc::clone(&handler);
    let mcp_service = StreamableHttpService::new(
        move || Ok(svc_handler.service_for_session("streamable-http")),
        Arc::new(LocalSessionManager::default()),
        config,
    );

    let auth_state = HttpAuthState {
        token: bearer_token,
        handler: Arc::clone(&handler),
    };

    let app = Router::new()
        .route_service("/mcp", mcp_service)
        .layer(middleware::from_fn_with_state(
            auth_state,
            bearer_auth_middleware,
        ));

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown.cancelled_owned())
        .await
        .map_err(|e| format!("Streamable HTTP server error: {}", e))
}
