//! Keep control tied to a per-run OS object. We never enumerate or kill global Java processes.
#[cfg(windows)]
mod imp {
    use anyhow::{Context, Result, bail, ensure};
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    use std::{
        io,
        process::{Child, Command},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, HWND,
            LPARAM,
        },
        System::{
            JobObjects::*,
            SystemServices::{JOB_OBJECT_QUERY, JOB_OBJECT_TERMINATE},
            Threading::*,
        },
        UI::WindowsAndMessaging::*,
    };

    pub fn background(cmd: &mut Command) {
        // Prevent the service/runner from retaining the invoker's inherited pipe
        // handles. Otherwise Command::output() can block until the service exits,
        // even though all three standard streams on the child are redirected.
        use windows_sys::Win32::Foundation::{
            HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
        };
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            unsafe {
                let h = GetStdHandle(which);
                if !h.is_null() && h != INVALID_HANDLE_VALUE {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    fn name(id: &str) -> Vec<u16> {
        format!("Local\\MCDev-{id}\0").encode_utf16().collect()
    }

    pub struct Group(HANDLE);
    // SAFETY: a job handle is not tied to the thread that created it. Group owns it.
    unsafe impl Send for Group {}
    impl Drop for Group {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    impl Group {
        pub fn attach(child: &Child, id: &str) -> Result<Self> {
            // The child blocks on a bootstrap message until it has joined this job.
            unsafe {
                let h = CreateJobObjectW(null(), name(id).as_ptr());
                if h.is_null() {
                    return Err(io::Error::last_os_error().into());
                }
                let job = Self(h);
                ensure!(GetLastError() != ERROR_ALREADY_EXISTS, "运行实例已存在");
                if AssignProcessToJobObject(h, child.as_raw_handle()) == 0 {
                    return Err(io::Error::last_os_error())
                        .context("无法创建独立的 Windows 进程组");
                }
                Ok(job)
            }
        }
        pub fn recover(id: &str, _pid: u32) -> Result<Option<Self>> {
            unsafe {
                let h = OpenJobObjectW(
                    JOB_OBJECT_QUERY | JOB_OBJECT_TERMINATE,
                    0,
                    name(id).as_ptr(),
                );
                if h.is_null() {
                    if GetLastError() == ERROR_FILE_NOT_FOUND {
                        return Ok(None);
                    }
                    return Err(io::Error::last_os_error().into());
                }
                Ok(Some(Self(h)))
            }
        }
        pub fn alive(&self) -> Result<bool> {
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
                if QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    std::mem::size_of_val(&info) as u32,
                    null_mut(),
                ) == 0
                {
                    return Err(io::Error::last_os_error().into());
                }
                Ok(info.ActiveProcesses > 0)
            }
        }
        pub fn force(&self) -> Result<()> {
            if unsafe { TerminateJobObject(self.0, 130) } == 0 {
                return Err(io::Error::last_os_error().into());
            }
            Ok(())
        }
        pub fn client_window(&self, focus: bool) -> Result<()> {
            struct Search {
                job: HANDLE,
                focus: bool,
                found: bool,
            }
            unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
                unsafe {
                    let search = &mut *(data as *mut Search);
                    if IsWindowVisible(hwnd) == 0 {
                        return 1;
                    }
                    let mut class = [0u16; 128];
                    let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
                    if len <= 0 {
                        return 1;
                    }
                    let class = String::from_utf16_lossy(&class[..len as usize]);
                    if !class.starts_with("GLFW") && !class.starts_with("LWJGL") {
                        return 1;
                    }
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if process.is_null() {
                        return 1;
                    }
                    let mut inside = 0;
                    let ok = IsProcessInJob(process, search.job, &mut inside);
                    CloseHandle(process);
                    if ok == 0 || inside == 0 {
                        return 1;
                    }
                    search.found = if search.focus {
                        if IsIconic(hwnd) != 0 {
                            ShowWindowAsync(hwnd, SW_RESTORE);
                        }
                        SetForegroundWindow(hwnd) != 0
                    } else {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0
                    };
                    if search.found { 0 } else { 1 }
                }
            }
            let mut s = Search {
                job: self.0,
                focus,
                found: false,
            };
            unsafe {
                EnumWindows(Some(visit), (&mut s as *mut Search) as isize);
            }
            if !s.found {
                bail!("未找到该实例可操作的游戏窗口，可能正在加载或系统阻止了焦点切换")
            }
            Ok(())
        }
    }
}

#[cfg(unix)]
mod imp {
    use anyhow::{Result, bail};
    use std::{
        io,
        os::unix::process::CommandExt,
        process::{Child, Command},
    };
    pub fn background(cmd: &mut Command) {
        cmd.process_group(0);
    }
    pub struct Group(i32);
    impl Group {
        pub fn attach(child: &Child, _id: &str) -> Result<Self> {
            Ok(Self(child.id() as i32))
        }
        pub fn recover(_id: &str, _pid: u32) -> Result<Option<Self>> {
            Ok(None)
        }
        pub fn alive(&self) -> Result<bool> {
            if unsafe { libc::kill(-self.0, 0) } == 0 {
                return Ok(true);
            }
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::ESRCH) {
                Ok(false)
            } else {
                Err(e.into())
            }
        }
        pub fn force(&self) -> Result<()> {
            if unsafe { libc::kill(-self.0, libc::SIGKILL) } != 0 {
                return Err(io::Error::last_os_error().into());
            }
            Ok(())
        }
        pub fn client_window(&self, _focus: bool) -> Result<()> {
            bail!("请从游戏窗口正常退出或使用系统窗口切换器")
        }
    }
}
pub use imp::*;
