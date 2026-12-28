use crate::server::EnsembleMcpService;
use crate::tools::project::EmptyParams;
use crate::tools::{check_read, err_text, ok_json};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ErrorData as McpError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetPreviewScreenshotParams {
    pub chapter_index: Option<i64>,
}

#[tool_router(router = diagnostics_router, vis = "pub")]
impl EnsembleMcpService {
    #[tool(
        name = "test_firewall_connection",
        description = "Probes the active Local OS IPC socket (and opt-in Streamable HTTP loopback endpoint if enabled) and returns measured latency and discovery status.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_test_firewall_connection(
        &self,
        Parameters(_params): Parameters<EmptyParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "test_firewall_connection") {
            return err_text(msg);
        }
        let res = self.handler.test_connection().await;
        ok_json(json!(res))
    }

    #[tool(
        name = "get_preview_screenshot",
        description = "Captures a PNG screenshot of the live AO3 preview pane. Currently migrating to the Tauri v2 WebView and returns an unsupported notice.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn tool_get_preview_screenshot(
        &self,
        Parameters(_params): Parameters<GetPreviewScreenshotParams>,
    ) -> Result<CallToolResult, McpError> {
        if let Err(msg) = check_read(self, "get_preview_screenshot") {
            return err_text(msg);
        }
        err_text(
            "Preview screenshot capture is not supported yet; this feature is currently migrating to the Tauri v2 WebView.",
        )
    }
}
