#[cfg(unix)]
use crate::security::ensure_secure_dir;
use crate::server::McpHandler;
#[cfg(unix)]
use ensemble_core::AppPaths;
#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
pub type IpcStream = tokio::net::UnixStream;

#[cfg(windows)]
pub type IpcStream = tokio::net::windows::named_pipe::NamedPipeClient;

pub fn default_ipc_path() -> String {
    if let Ok(override_path) = std::env::var("ENSEMBLE_MCP_IPC_PATH") {
        if !override_path.trim().is_empty() {
            return override_path.trim().to_string();
        }
    }

    if let Ok(cfg_dir) = std::env::var("ENSEMBLE_MCP_CONFIG_DIR") {
        if !cfg_dir.trim().is_empty() {
            #[cfg(unix)]
            {
                return PathBuf::from(cfg_dir.trim())
                    .join("mcp.sock")
                    .to_string_lossy()
                    .to_string();
            }
            #[cfg(windows)]
            {
                use sha2::{Digest, Sha256};
                let mut h = Sha256::new();
                h.update(cfg_dir.trim().as_bytes());
                let digest = h.finalize();
                let mut hex = String::with_capacity(16);
                for b in &digest[..8] {
                    hex.push_str(&format!("{:02x}", b));
                }
                return format!(r"\\.\pipe\ensemble-mcp-{}", hex);
            }
        }
    }

    #[cfg(unix)]
    {
        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() && Path::new(trimmed).exists() {
                return PathBuf::from(trimmed)
                    .join("ensemble")
                    .join("mcp.sock")
                    .to_string_lossy()
                    .to_string();
            }
        }
        AppPaths::app_config_dir()
            .join("mcp.sock")
            .to_string_lossy()
            .to_string()
    }

    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "user".to_string());
        let safe_user: String = user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        format!(
            r"\\.\pipe\ensemble-mcp-{}",
            if safe_user.is_empty() {
                "default"
            } else {
                &safe_user
            }
        )
    }
}

#[cfg(unix)]
pub async fn connect_ipc(ipc_path: &str) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(ipc_path).await
}

#[cfg(windows)]
pub async fn connect_ipc(
    ipc_path: &str,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut attempts = 0u32;
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(ipc_path) {
            Ok(client) => return Ok(client),
            Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 40 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(unix)]
pub(crate) fn verify_peer_same_uid(fd: std::os::unix::io::RawFd) -> bool {
    #[cfg(target_os = "linux")]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        };
        rc == 0
            && len as usize == std::mem::size_of::<libc::ucred>()
            && cred.uid == unsafe { libc::geteuid() }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut euid: libc::uid_t = 0;
        let mut egid: libc::gid_t = 0;
        let rc = unsafe { libc::getpeereid(fd, &mut euid, &mut egid) };
        rc == 0 && euid == unsafe { libc::geteuid() }
    }
}

#[cfg(unix)]
pub async fn serve_ipc(
    handler: Arc<McpHandler>,
    ipc_path: String,
    shutdown: CancellationToken,
    ready_tx: Option<tokio::sync::oneshot::Sender<Result<(), String>>>,
) -> Result<(), String> {
    let sock_path = PathBuf::from(&ipc_path);
    if let Some(parent) = sock_path.parent() {
        if let Err(e) = ensure_secure_dir(parent) {
            let msg = format!("Failed to prepare IPC directory {:?}: {}", parent, e);
            if let Some(tx) = ready_tx {
                let _ = tx.send(Err(msg.clone()));
            }
            return Err(msg);
        }
    }
    if sock_path.exists() {
        let _ = std::fs::remove_file(&sock_path);
    }

    let listener = match tokio::net::UnixListener::bind(&sock_path) {
        Ok(listener) => listener,
        Err(e) => {
            let msg = format!("Failed to bind IPC socket '{}': {}", ipc_path, e);
            if let Some(tx) = ready_tx {
                let _ = tx.send(Err(msg.clone()));
            }
            return Err(msg);
        }
    };

    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600));
    }

    if let Some(tx) = ready_tx {
        let _ = tx.send(Ok(()));
    }

    loop {
        tokio::select! {
            _ = shutdown.cancelled() => {
                break;
            }
            accepted = listener.accept() => {
                let (stream, _) = match accepted {
                    Ok(pair) => pair,
                    Err(e) => {
                        log::warn!("MCP IPC accept error: {}", e);
                        continue;
                    }
                };
                {
                    use std::os::unix::io::AsRawFd;
                    if !verify_peer_same_uid(stream.as_raw_fd()) {
                        log::warn!("Rejected MCP IPC connection from mismatched peer UID");
                        drop(stream);
                        continue;
                    }
                }
                let conn_handler = Arc::clone(&handler);
                let conn_ct = shutdown.child_token();
                tokio::spawn(async move {
                    let service = conn_handler.service_for_session("local-ipc");
                    match rmcp::service::serve_server_with_ct(service, stream, conn_ct).await {
                        Ok(running) => {
                            let _ = running.waiting().await;
                        }
                        Err(e) => {
                            log::debug!("MCP IPC session ended before initialization: {}", e);
                        }
                    }
                });
            }
        }
    }

    let _ = std::fs::remove_file(&sock_path);
    Ok(())
}

#[cfg(windows)]
pub async fn serve_ipc(
    handler: Arc<McpHandler>,
    ipc_path: String,
    shutdown: CancellationToken,
    ready_tx: Option<tokio::sync::oneshot::Sender<Result<(), String>>>,
) -> Result<(), String> {
    use ensemble_core::fs_secure::win_acl::OwnerOnlySecurityDescriptor;
    use tokio::net::windows::named_pipe::ServerOptions;

    let sd = OwnerOnlySecurityDescriptor::new().map_err(|e| {
        let msg = format!("Failed to construct owner-only pipe DACL: {}", e);
        msg
    });
    let sd = match sd {
        Ok(sd) => sd,
        Err(msg) => {
            if let Some(tx) = ready_tx {
                let _ = tx.send(Err(msg.clone()));
            }
            return Err(msg);
        }
    };

    let create_pipe = |first: bool| -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
        let mut sa = sd.security_attributes();
        let mut opts = ServerOptions::new();
        opts.reject_remote_clients(true);
        if first {
            opts.first_pipe_instance(true);
        }
        unsafe {
            opts.create_with_security_attributes_raw(
                &ipc_path,
                (&mut sa as *mut _).cast::<std::ffi::c_void>(),
            )
        }
    };

    let mut server = match create_pipe(true) {
        Ok(server) => server,
        Err(e) => {
            let msg = format!("Failed to create named pipe '{}': {}", ipc_path, e);
            if let Some(tx) = ready_tx {
                let _ = tx.send(Err(msg.clone()));
            }
            return Err(msg);
        }
    };

    if let Some(tx) = ready_tx {
        let _ = tx.send(Ok(()));
    }

    loop {
        tokio::select! {
            _ = shutdown.cancelled() => {
                break;
            }
            res = server.connect() => {
                if let Err(e) = res {
                    log::warn!("MCP named pipe connect error: {}", e);
                    continue;
                }
                let connected = server;
                server = match create_pipe(false) {
                    Ok(next) => next,
                    Err(e) => {
                        log::error!("Failed to recreate named pipe '{}': {}", ipc_path, e);
                        break;
                    }
                };
                let conn_handler = Arc::clone(&handler);
                let conn_ct = shutdown.child_token();
                tokio::spawn(async move {
                    let service = conn_handler.service_for_session("local-ipc");
                    match rmcp::service::serve_server_with_ct(service, connected, conn_ct).await {
                        Ok(running) => {
                            let _ = running.waiting().await;
                        }
                        Err(e) => {
                            log::debug!("MCP pipe session ended before initialization: {}", e);
                        }
                    }
                });
            }
        }
    }

    Ok(())
}
