#![forbid(unsafe_code)]

pub mod behavioral;
pub mod evaluator;
pub mod guard;
pub mod lexer;
pub mod logger;
pub mod manager;
pub mod parser;
pub mod permissions;
pub mod sandbox;
pub mod value;

pub use behavioral::{
    run_plugin_behavioral_audit, PluginBehavioralAuditReport, PluginBehavioralCheckResult,
};
pub use evaluator::{Environment, ScriptEvaluator};
pub use guard::{ResourceGuard, ResourceLimits, ScriptTrap};
pub use lexer::{ScriptLexer, Token, TokenType};
pub use logger::PluginLogger;
pub use manager::{
    PluginContextMenuAction, PluginManager, PluginMetadata, PluginToolbarAction,
    SecurityQuarantineEvent,
};
pub use parser::{AstNode, BlockNode, DecoratorNode, FuncDefNode, ScriptParser};
pub use permissions::{
    analyze_url_security, format_link_as_character_ids, PluginPermissions, PluginScanReport,
    PluginScanner, PluginStaticSecurityAudit, SuspiciousCharInfo, UrlSecurityAnalysis,
};
pub use sandbox::{
    ChapterSummary, PluginActionType, PluginDiagnosticDescriptor, PluginHostContext,
    PluginOverlayDescriptor, PluginPendingAction, PluginSandbox,
};
pub use value::ScriptValue;
