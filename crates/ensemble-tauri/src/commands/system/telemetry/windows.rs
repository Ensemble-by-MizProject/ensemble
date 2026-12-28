use super::OsProcessTelemetryDto;
use ::windows::core::Interface;
use ::windows::Win32::Foundation::{CloseHandle, FILETIME};
use ::windows::Win32::System::{
    ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ},
};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8;

// Keep COM on the WebView thread. The frontend never supplies process IDs.
pub(in crate::commands::system) async fn webview_pids(webview: tauri::Webview) -> Vec<u32> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let dispatched = webview.with_webview(move |view| {
        let mut pids = Vec::new();
        // SAFETY: all COM objects remain on the owning thread, with valid out pointers.
        unsafe {
            if let Ok(infos) = view
                .environment()
                .cast::<ICoreWebView2Environment8>()
                .and_then(|environment| environment.GetProcessInfos())
            {
                let mut count = 0;
                if infos.Count(&mut count).is_ok() {
                    for index in 0..count {
                        let mut pid = 0;
                        if infos
                            .GetValueAtIndex(index)
                            .and_then(|info| info.ProcessId(&mut pid))
                            .is_ok()
                            && pid > 0
                        {
                            pids.push(pid as u32);
                        }
                    }
                }
            }
        }
        let _ = send.send(pids);
    });
    if dispatched.is_err() {
        return Vec::new();
    }
    receive.await.unwrap_or_default()
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn process(pid: u32) -> Option<OsProcessTelemetryDto> {
    let mut created = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut user = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut memory = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: only the app or WebView2's own PIDs are queried. Close the handle
    // before propagating errors, including when a renderer exits mid-sample.
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
            false,
            pid,
        )
        .ok()?;
        let times = GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user);
        let usage = GetProcessMemoryInfo(
            handle,
            &mut memory,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        let _ = CloseHandle(handle);
        times.ok()?;
        usage.ok()?;
    }
    Some(OsProcessTelemetryDto {
        pid,
        name: if pid == std::process::id() {
            "Ensemble"
        } else {
            "WebView2"
        }
        .into(),
        start_id: ticks(created).to_string(),
        cpu_time_ms: (ticks(kernel) + ticks(user)) as f64 / 10_000.,
        resident_bytes: memory.WorkingSetSize as u64,
    })
}

pub(super) fn processes(mut pids: Vec<u32>) -> Vec<OsProcessTelemetryDto> {
    let main = std::process::id();
    pids.retain(|pid| *pid != main);
    pids.sort_unstable();
    pids.dedup();
    std::iter::once(main)
        .chain(pids)
        .filter_map(process)
        .collect()
}
