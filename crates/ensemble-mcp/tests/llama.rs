use axum::{
    routing::{get, post},
    Json, Router,
};
use ensemble_mcp::{
    llama::{ask, LlamaError},
    McpHandler, McpServer,
};
use serde_json::{json, Value};

#[tokio::test]
async fn invalid_endpoints_are_rejected_before_connecting() {
    for endpoint in [
        "http://127.1",
        "http://localhost.test",
        "http://localhost@remote.test",
        "http://user@localhost",
        "http://localhost:0",
        "http://[::1]",
        "https://example.com",
        "http://127.0.0.1/mcp",
        "http://localhost/v1?key=a",
        "file:///v1",
    ] {
        assert!(
            matches!(
                ask(endpoint, "", "Hi", None).await,
                Err(LlamaError::Endpoint)
            ),
            "{endpoint}"
        );
    }
}

#[tokio::test]
async fn handles_server_errors_and_does_not_follow_redirects() {
    let routes = Router::new()
        .route(
            "/v1/models",
            get(|| async { axum::response::Redirect::temporary("/other") }),
        )
        .route(
            "/v1/chat/completions",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(
                    body["messages"],
                    json!([{"role":"user", "content":"Hello"}])
                );
                if body["model"] == "busy" {
                    (http::StatusCode::SERVICE_UNAVAILABLE, "unavailable")
                } else {
                    (http::StatusCode::OK, "{}")
                }
            }),
        );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://localhost:{}", socket.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(socket, routes).await.unwrap() });
    assert!(matches!(
        ask(&base, "", "Hello", None).await,
        Err(LlamaError::Redirect)
    ));
    assert!(matches!(
        ask(&base, "busy", "Hello", None).await,
        Err(LlamaError::Status(503))
    ));
    assert!(matches!(
        ask(&base, "broken", "Hello", None).await,
        Err(LlamaError::Reply)
    ));
}

#[test]
fn shares_only_selected_fields_over_real_mcp_ipc() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("ENSEMBLE_MCP_CONFIG_DIR", temp.path());
    std::env::remove_var("ENSEMBLE_MCP_IPC_PATH");
    let server = McpServer::new();
    let handler = McpHandler::new(&server);
    handler.open_new_project();
    handler.with_project_mut(|p| {
        p.title = "Harbor Lanterns".into();
        p.author = "Private author".into();
        p.file_path = "private.ao3proj".into();
        p.chapters[0].set_html_modified("<p>Secret prose</p>".into());
    });
    assert!(server.start(0));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let routes = Router::new()
            .route(
                "/v1/models",
                get(|| async { Json(json!({"data":[{"id":"test"}]})) }),
            )
            .route(
                "/v1/chat/completions",
                post(|Json(body): Json<Value>| async move {
                    assert_eq!(body["model"], "test");
                    assert_eq!(body["stream"], false);
                    let context = body["messages"][0]["content"].as_str().unwrap();
                    assert!(context.contains("Harbor Lanterns"));
                    for forbidden in [
                        "Private author",
                        "private.ao3proj",
                        "Secret prose",
                        "fileName",
                        "author",
                    ] {
                        assert!(!body.to_string().contains(forbidden));
                    }
                    Json(json!({"choices":[{"message":{"content":"Harbor Lanterns"}}]}))
                }),
            );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}/v1/chat/completions",
            socket.local_addr().unwrap()
        );
        tokio::spawn(async move { axum::serve(socket, routes).await.unwrap() });
        let prompt = "Reply with only the exact project title.";
        let path = server.ipc_path();
        let reply = ask(&url, "", prompt, Some(&path)).await.unwrap();
        assert_eq!(reply.text, "Harbor Lanterns");
        if let Ok(endpoint) = std::env::var("ENSEMBLE_TEST_LLAMA_URL") {
            let live = ask(&endpoint, "", prompt, Some(&path)).await.unwrap();
            println!("{} replied: {}", live.model, live.text);
            assert!(live.text.contains("Harbor Lanterns"));
        }
        let mut cfg = handler.security().config();
        cfg.allow_mcp_access = false;
        handler.update_security_config(cfg);
        assert!(matches!(
            ask(&url, "test", prompt, Some(&path)).await,
            Err(LlamaError::Project)
        ));
    });
    server.stop();
}
