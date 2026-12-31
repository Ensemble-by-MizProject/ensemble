use crate::server::EnsembleMcpService;
use crate::tools::project::EmptyParams;
use crate::tools::{check_read, err_text, ok_json};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ErrorData as McpError};
use serde_json::json;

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

}
