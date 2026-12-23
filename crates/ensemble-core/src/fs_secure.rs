use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;

#[cfg(windows)]
pub mod win_acl {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, BOOL, ERROR_SUCCESS, HANDLE};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, ACL,
        DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn to_wide_null(s: &OsStr) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_wide().collect();
        v.push(0);
        v
    }

    pub fn current_user_sid_string() -> std::io::Result<String> {
        let mut token: HANDLE = 0;
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }

        let res = (|| -> std::io::Result<String> {
            let mut needed: u32 = 0;
            unsafe {
                GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
            }
            if needed == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut buf = vec![0u8; needed as usize];
            let got = unsafe {
                GetTokenInformation(
                    token,
                    TokenUser,
                    buf.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                )
            };
            if got == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let token_user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
            let mut sid_pwstr: *mut u16 = ptr::null_mut();
            let conv = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) };
            if conv == 0 || sid_pwstr.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let sid_str = unsafe {
                let mut len = 0usize;
                while *sid_pwstr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(sid_pwstr, len);
                let s = String::from_utf16_lossy(slice);
                LocalFree(sid_pwstr.cast());
                s
            };
            Ok(sid_str)
        })();

        unsafe {
            CloseHandle(token);
        }
        res
    }

    pub fn owner_only_sddl(is_dir: bool) -> std::io::Result<String> {
        let sid = current_user_sid_string()?;
        if is_dir {
            Ok(format!("D:P(A;OICI;GA;;;{})(A;OICI;GA;;;SY)", sid))
        } else {
            Ok(format!("D:P(A;;GA;;;{})(A;;GA;;;SY)", sid))
        }
    }

    pub fn apply_owner_only_dacl(path: &Path, is_dir: bool) -> std::io::Result<()> {
        let sddl = owner_only_sddl(is_dir)?;
        let sddl_wide = to_wide_null(OsStr::new(&sddl));
        let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
        let conv = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl_wide.as_ptr(),
                1,
                &mut sd,
                ptr::null_mut(),
            )
        };
        if conv == 0 || sd.is_null() {
            return Err(std::io::Error::last_os_error());
        }

        let res = (|| -> std::io::Result<()> {
            let mut dacl_present: BOOL = 0;
            let mut dacl_defaulted: BOOL = 0;
            let mut dacl: *mut ACL = ptr::null_mut();
            let got = unsafe {
                GetSecurityDescriptorDacl(sd, &mut dacl_present, &mut dacl, &mut dacl_defaulted)
            };
            if got == 0 || dacl_present == 0 || dacl.is_null() {
                return Err(std::io::Error::last_os_error());
            }

            let path_wide = to_wide_null(path.as_os_str());
            let status = unsafe {
                SetNamedSecurityInfoW(
                    path_wide.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    dacl,
                    ptr::null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                return Err(std::io::Error::from_raw_os_error(status as i32));
            }
            Ok(())
        })();

        unsafe {
            LocalFree(sd);
        }
        res
    }

    pub struct OwnerOnlySecurityDescriptor {
        sd: PSECURITY_DESCRIPTOR,
    }

    // SAFETY: The self-relative security descriptor returned by
    // ConvertStringSecurityDescriptorToSecurityDescriptorW is immutable after allocation
    // and exclusively freed with LocalFree in Drop.
    unsafe impl Send for OwnerOnlySecurityDescriptor {}
    unsafe impl Sync for OwnerOnlySecurityDescriptor {}

    impl OwnerOnlySecurityDescriptor {
        pub fn new() -> std::io::Result<Self> {
            let sddl = owner_only_sddl(false)?;
            let sddl_wide = to_wide_null(OsStr::new(&sddl));
            let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
            let conv = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl_wide.as_ptr(),
                    1,
                    &mut sd,
                    ptr::null_mut(),
                )
            };
            if conv == 0 || sd.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self { sd })
        }

        pub fn security_attributes(&self) -> SECURITY_ATTRIBUTES {
            SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.sd,
                bInheritHandle: 0,
            }
        }
    }

    impl Drop for OwnerOnlySecurityDescriptor {
        fn drop(&mut self) {
            if !self.sd.is_null() {
                unsafe {
                    LocalFree(self.sd);
                }
            }
        }
    }
}

/// Ensures `dir` exists and restricts directory permissions to owner-only (`0700` on Unix, explicit DACL on Windows).
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    if !dir.as_os_str().is_empty() {
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
        #[cfg(windows)]
        {
            let _ = win_acl::apply_owner_only_dacl(dir, true);
        }
    }
    Ok(())
}

/// Applies owner-only permissions (`0600` on Unix, explicit DACL on Windows) to an existing file.
pub fn set_private_file_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    {
        win_acl::apply_owner_only_dacl(path, false)?;
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
    }
    Ok(())
}

/// Atomically creates or truncates `path` with owner-only permissions and writes `bytes` to it.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    let _ = set_private_file_permissions(path);
    Ok(())
}

/// Opens `path` for create+write+truncate with owner-only permissions.
pub fn open_private_truncate(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let file = opts.open(path)?;
    let _ = set_private_file_permissions(path);
    Ok(file)
}

/// Opens `path` for create+append with owner-only permissions.
/// Only creates parent directories and applies owner-only permissions when creating a new file
/// so hot append paths (such as debug logging) do not re-apply ACLs on every write.
pub fn open_private_append(path: &Path) -> std::io::Result<File> {
    let existed = path.exists();
    if !existed {
        if let Some(parent) = path.parent() {
            ensure_private_dir(parent)?;
        }
    }

    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let file = opts.open(path)?;
    if !existed {
        let _ = set_private_file_permissions(path);
    }
    Ok(file)
}
