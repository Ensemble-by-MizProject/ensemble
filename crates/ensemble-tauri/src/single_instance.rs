use chrono::Utc;
use ensemble_core::fs_secure::{ensure_private_dir, write_private_file};
#[cfg(unix)]
use ensemble_core::fs_secure::set_private_file_permissions;
use ensemble_core::AppPaths;
use rand::rngs::OsRng;
use rand::RngCore;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleInstanceAction {
    ProceedAsPrimary,
    ExitApplication,
}

pub struct SingleInstanceManager {
    is_listening: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    worker_handle: Option<std::thread::JoinHandle<()>>,
}

impl Default for SingleInstanceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleInstanceManager {
    pub fn new() -> Self {
        Self {
            is_listening: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker_handle: None,
        }
    }

    pub fn runtime_dir() -> String {
        #[cfg(unix)]
        {
            if let Ok(xdg) = env::var("XDG_RUNTIME_DIR") {
                if !xdg.trim().is_empty() && PathBuf::from(&xdg).exists() {
                    let dir = PathBuf::from(xdg).join("ensemble");
                    if ensure_private_dir(&dir).is_ok() {
                        return dir.to_string_lossy().to_string();
                    }
                }
            }
        }
        let dir = AppPaths::app_data_dir().join("runtime");
        let _ = ensure_private_dir(&dir);
        dir.to_string_lossy().to_string()
    }

    fn generate_auth_token() -> String {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for (x, y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }

    /// Validates an incoming `AUTH:<token> <COMMAND>` message line.
    /// Rejects empty tokens or unauthenticated commands so arbitrary local processes cannot inject commands.
    pub fn authenticate_and_extract_command<'a>(
        line: &'a str,
        expected_token: &str,
    ) -> Option<&'a str> {
        if expected_token.is_empty() {
            return None;
        }
        let rest = line.trim().strip_prefix("AUTH:")?;
        let (token, command) = rest.split_once(' ')?;
        if !Self::constant_time_eq(token.as_bytes(), expected_token.as_bytes()) {
            return None;
        }
        let trimmed_cmd = command.trim();
        if trimmed_cmd.is_empty() {
            return None;
        }
        Some(trimmed_cmd)
    }

    /// Validates that an `OPEN:<path>` target refers to an existing non-symlink `.ao3proj`, `.ao3projasve`, or `.eff` file.
    pub fn validate_open_file_argument(raw_path: &str) -> Option<PathBuf> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return None;
        }
        let path = Path::new(trimmed);
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                e.eq_ignore_ascii_case("ao3proj")
                    || e.eq_ignore_ascii_case("ao3projasve")
                    || e.eq_ignore_ascii_case("eff")
            })
            .unwrap_or(false);
        if !ext_ok {
            return None;
        }
        let sym_meta = fs::symlink_metadata(path).ok()?;
        if sym_meta.file_type().is_symlink() {
            return None;
        }
        let canon = fs::canonicalize(path).ok()?;
        if crate::path_guard::is_sensitive_path(&canon) {
            return None;
        }
        let canon_ext_ok = canon
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                e.eq_ignore_ascii_case("ao3proj")
                    || e.eq_ignore_ascii_case("ao3projasve")
                    || e.eq_ignore_ascii_case("eff")
            })
            .unwrap_or(false);
        if !canon_ext_ok || !canon.is_file() {
            return None;
        }
        Some(canon)
    }

    pub fn socket_name() -> String {
        if let Ok(user) = env::var("USER").or_else(|_| env::var("USERNAME")) {
            if !user.trim().is_empty() {
                return format!("ensemble_app_socket_{}", user.trim());
            }
        }
        let mut hasher = DefaultHasher::new();
        env::temp_dir().hash(&mut hasher);
        format!("ensemble_app_socket_{:x}", hasher.finish())
    }

    pub fn socket_path() -> String {
        #[cfg(unix)]
        {
            PathBuf::from(Self::runtime_dir())
                .join(Self::socket_name())
                .to_string_lossy()
                .to_string()
        }
        #[cfg(not(unix))]
        {
            Self::socket_name()
        }
    }

    pub fn pid_file_path() -> String {
        PathBuf::from(Self::runtime_dir())
            .join(format!("{}.pid", Self::socket_name()))
            .to_string_lossy()
            .to_string()
    }

    pub fn current_boot_id() -> String {
        #[cfg(target_os = "linux")]
        {
            if let Ok(raw) = fs::read_to_string("/proc/sys/kernel/random/boot_id") {
                let id = raw.trim().to_string();
                if !id.is_empty() {
                    return id;
                }
            }
        }
        let uptime_secs = System::uptime();
        let now_secs = Utc::now().timestamp().max(0) as u64;
        let boot_minute = now_secs.saturating_sub(uptime_secs) / 60;
        boot_minute.to_string()
    }

    pub fn get_process_executable(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        let mut sys = System::new();
        let sys_pid = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[sys_pid]), true);
        if let Some(proc_info) = sys.process(sys_pid) {
            if let Some(exe) = proc_info.exe() {
                let s = exe.to_string_lossy().to_string();
                if !s.is_empty() {
                    return s;
                }
            }
            return proc_info.name().to_string_lossy().to_string();
        }
        String::new()
    }

    pub fn is_ensemble_process(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        if pid == std::process::id() {
            return true;
        }
        let exe_path = Self::get_process_executable(pid);
        if exe_path.is_empty() {
            return false;
        }
        let file_name = PathBuf::from(&exe_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&exe_path)
            .to_ascii_lowercase();

        let current_app = env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_default();

        if !current_app.is_empty()
            && (file_name == current_app || file_name.starts_with(&current_app))
        {
            return true;
        }
        file_name.contains("ensemble") || file_name.starts_with("test_")
    }

    pub fn is_process_running(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        let mut sys = System::new();
        let sys_pid = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[sys_pid]), true);
        if sys.process(sys_pid).is_some() {
            return Self::is_ensemble_process(pid);
        }
        false
    }

    pub fn terminate_process(pid: u32) -> bool {
        if pid == 0 || !Self::is_ensemble_process(pid) {
            return false;
        }
        let mut sys = System::new();
        let sys_pid = Pid::from_u32(pid);
        sys.refresh_processes(ProcessesToUpdate::Some(&[sys_pid]), true);
        if let Some(proc_info) = sys.process(sys_pid) {
            return proc_info.kill();
        }
        false
    }

    pub fn check_and_handle(
        allow_multiple: bool,
        file_path_to_open: Option<&str>,
    ) -> SingleInstanceAction {
        if allow_multiple {
            return SingleInstanceAction::ProceedAsPrimary;
        }

        let sock_path = Self::socket_path();
        let pid_path = Self::pid_file_path();
        let current_boot = Self::current_boot_id();

        let mut saved_pid: u32 = 0;
        let mut saved_boot_id = String::new();
        let mut saved_tcp_port: u16 = 0;
        let mut saved_auth_token = String::new();

        if let Ok(raw) = fs::read_to_string(&pid_path) {
            let trimmed = raw.trim();
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                saved_pid = val.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                saved_boot_id = val
                    .get("bootId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                saved_tcp_port = val.get("tcpPort").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                saved_auth_token = val
                    .get("authToken")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            } else if let Ok(p) = trimmed.parse::<u32>() {
                saved_pid = p;
            }
        }

        if !saved_boot_id.is_empty() && !current_boot.is_empty() && saved_boot_id != current_boot {
            let _ = fs::remove_file(&sock_path);
            let _ = fs::remove_file(&pid_path);
            return SingleInstanceAction::ProceedAsPrimary;
        }

        if let Some(ack) = Self::try_notify_running_instance(
            &sock_path,
            saved_tcp_port,
            &saved_auth_token,
            file_path_to_open.unwrap_or(""),
        ) {
            if ack || file_path_to_open.is_some() {
                return SingleInstanceAction::ExitApplication;
            }
        }

        if saved_pid > 0 && saved_pid != std::process::id() && Self::is_process_running(saved_pid) {
            Self::terminate_process(saved_pid);
        }

        let _ = fs::remove_file(&sock_path);
        let _ = fs::remove_file(&pid_path);
        SingleInstanceAction::ProceedAsPrimary
    }

    fn try_notify_running_instance(
        #[cfg_attr(not(unix), allow(unused_variables))] sock_path: &str,
        #[cfg_attr(unix, allow(unused_variables))] tcp_port: u16,
        auth_token: &str,
        file_path_to_open: &str,
    ) -> Option<bool> {
        if auth_token.trim().is_empty() {
            return None;
        }
        let inner_cmd = if !file_path_to_open.trim().is_empty() {
            format!("OPEN:{}", file_path_to_open.trim())
        } else {
            "RAISE".to_string()
        };
        let cmd = format!("AUTH:{} {}\n", auth_token.trim(), inner_cmd);

        #[cfg(unix)]
        {
            if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(sock_path) {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                let _ = stream.write_all(cmd.as_bytes());
                let _ = stream.flush();
                let mut resp = String::new();
                let _ = stream.read_to_string(&mut resp);
                return Some(resp.contains("STATUS:OK"));
            }
        }

        #[cfg(not(unix))]
        if tcp_port > 0 {
            if let Ok(mut stream) = std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::from(([127, 0, 0, 1], tcp_port)),
                Duration::from_millis(600),
            ) {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                let _ = stream.write_all(cmd.as_bytes());
                let _ = stream.flush();
                let mut resp = String::new();
                let _ = stream.read_to_string(&mut resp);
                return Some(resp.contains("STATUS:OK"));
            }
        }

        None
    }

    pub fn start_listening_with_callback<F>(&mut self, on_message: F) -> bool
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.stop_listening();
        let sock_path = Self::socket_path();
        let pid_path = Self::pid_file_path();
        let _ = fs::remove_file(&sock_path);

        #[cfg(not(unix))]
        let tcp_listener = std::net::TcpListener::bind("127.0.0.1:0").ok();
        #[cfg(not(unix))]
        let tcp_port = tcp_listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(0);
        #[cfg(unix)]
        let tcp_port: u16 = 0;

        #[cfg(unix)]
        let unix_listener = {
            if let Some(parent) = Path::new(&sock_path).parent() {
                let _ = ensure_private_dir(parent);
            }
            let l = std::os::unix::net::UnixListener::bind(&sock_path).ok();
            if let Some(ref listener) = l {
                let _ = set_private_file_permissions(Path::new(&sock_path));
                let _ = listener.set_nonblocking(true);
            }
            l
        };

        #[cfg(not(unix))]
        if let Some(ref listener) = tcp_listener {
            let _ = listener.set_nonblocking(true);
        }

        let auth_token = Self::generate_auth_token();
        let meta = json!({
            "pid": std::process::id(),
            "bootId": Self::current_boot_id(),
            "appPath": env::current_exe().ok().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            "tcpPort": tcp_port,
            "authToken": auth_token,
            "startedAt": Utc::now().timestamp()
        });
        let _ = write_private_file(
            Path::new(&pid_path),
            serde_json::to_string(&meta).unwrap_or_default().as_bytes(),
        );

        self.is_listening.store(true, Ordering::SeqCst);
        self.stop_flag.store(false, Ordering::SeqCst);
        let stop_clone = Arc::clone(&self.stop_flag);
        let callback: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(on_message);

        let handle = std::thread::spawn(move || {
            while !stop_clone.load(Ordering::SeqCst) {
                #[cfg(unix)]
                if let Some(ref ul) = unix_listener {
                    if let Ok((mut stream, _)) = ul.accept() {
                        if Self::verify_unix_peer_uid(&stream) {
                            Self::handle_client_stream(&mut stream, &auth_token, &callback);
                        } else {
                            let _ = stream.write_all(b"STATUS:DENIED\n");
                            let _ = stream.flush();
                        }
                    }
                }
                #[cfg(not(unix))]
                if let Some(ref tl) = tcp_listener {
                    if let Ok((mut stream, _)) = tl.accept() {
                        Self::handle_client_stream(&mut stream, &auth_token, &callback);
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        self.worker_handle = Some(handle);
        true
    }

    #[cfg(unix)]
    fn verify_unix_peer_uid(stream: &std::os::unix::net::UnixStream) -> bool {
        use std::os::unix::io::AsRawFd;
        let fd = stream.as_raw_fd();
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

    fn handle_client_stream<S: Read + Write>(
        stream: &mut S,
        expected_token: &str,
        callback: &Arc<dyn Fn(&str) + Send + Sync>,
    ) {
        let mut buf = [0u8; 2048];
        let mut authorized = false;
        if let Ok(n) = stream.read(&mut buf) {
            let msg = String::from_utf8_lossy(&buf[..n]);
            for line in msg.lines() {
                if let Some(cmd) = Self::authenticate_and_extract_command(line, expected_token) {
                    authorized = true;
                    if let Some(raw_open) = cmd.strip_prefix("OPEN:") {
                        if let Some(canon_path) = Self::validate_open_file_argument(raw_open) {
                            callback(&format!("OPEN:{}", canon_path.to_string_lossy()));
                        } else {
                            log::warn!("Ignored invalid OPEN path over single-instance IPC");
                        }
                    } else if cmd == "RAISE" {
                        callback("RAISE");
                    }
                }
            }
        }
        let reply = if authorized {
            format!("PID:{}\nSTATUS:OK\n", std::process::id())
        } else {
            "STATUS:DENIED\n".to_string()
        };
        let _ = stream.write_all(reply.as_bytes());
        let _ = stream.flush();
    }

    pub fn stop_listening(&mut self) {
        if self.is_listening.swap(false, Ordering::SeqCst) {
            self.stop_flag.store(true, Ordering::SeqCst);
            if let Some(h) = self.worker_handle.take() {
                let _ = h.join();
            }
            let _ = fs::remove_file(Self::socket_path());
            let _ = fs::remove_file(Self::pid_file_path());
        }
    }
}

impl Drop for SingleInstanceManager {
    fn drop(&mut self) {
        self.stop_listening();
    }
}
