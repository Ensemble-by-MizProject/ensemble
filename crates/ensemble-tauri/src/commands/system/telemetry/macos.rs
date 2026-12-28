use super::OsProcessTelemetryDto;

// WKWebView services are managed by the OS. Don't infer ownership from an app name.
pub(super) fn processes() -> Vec<OsProcessTelemetryDto> {
    let pid = std::process::id();
    let mut info = std::mem::MaybeUninit::<libc::proc_taskallinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_taskallinfo>() as i32;
    // SAFETY: proc_pidinfo writes exactly the requested structure on a full read.
    let info = unsafe {
        if libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKALLINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) != size
        {
            return Vec::new();
        }
        info.assume_init()
    };
    vec![OsProcessTelemetryDto {
        pid,
        name: "Ensemble".into(),
        start_id: format!(
            "{}-{}",
            info.pbsd.pbi_start_tvsec, info.pbsd.pbi_start_tvusec
        ),
        cpu_time_ms: (info.ptinfo.pti_total_user + info.ptinfo.pti_total_system) as f64
            / 1_000_000.,
        resident_bytes: info.ptinfo.pti_resident_size,
    }]
}
