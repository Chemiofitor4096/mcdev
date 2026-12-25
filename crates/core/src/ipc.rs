//! Length-prefixed JSON. One short-lived request per local connection.
#[cfg(windows)]
use crate::hash;
use crate::{
    service::{Manager, Request},
    supervisor::platform,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::{sleep, timeout},
};

const MAX: usize = 16 * 1024 * 1024;
pub fn home() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("缺少可执行文件目录")?;
    let home = if let Some(path) = std::env::var_os("MCDEV_HOME") {
        ensure!(!path.is_empty(), "MCDEV_HOME 不能为空");
        PathBuf::from(path)
    } else if dir.join("portable.flag").is_file() {
        dir.join("data")
    } else {
        dirs::data_local_dir()
            .context("找不到本机数据目录")?
            .join("MCDev")
    };
    fs::create_dir_all(&home)?;
    let home = dunce::canonicalize(home)?;
    Ok(home)
}

#[cfg(windows)]
fn addr(home: &Path) -> String {
    let key = hash(home.to_string_lossy().to_ascii_lowercase().as_bytes());
    format!(r"\\.\pipe\mcdev-{}", &key[..24])
}

#[cfg(unix)]
fn addr(home: &Path) -> PathBuf {
    home.join("ipc").join("service.sock")
}

#[cfg(windows)]
fn listener(home: &Path, first: bool) -> Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use std::ptr::null_mut;
    use tokio::net::windows::named_pipe::ServerOptions;
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SECURITY_ATTRIBUTES,
        },
    };
    let acl: Vec<u16> = "D:P(A;;GA;;;OW)(A;;GA;;;SY)\0".encode_utf16().collect();
    // Only owner and SYSTEM. The descriptor is copied by CreateNamedPipeW.
    unsafe {
        let mut desc = null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            1,
            &mut desc,
            null_mut(),
        ) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: desc,
            bInheritHandle: 0,
        };
        let pipe = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(
                addr(home),
                (&mut sa as *mut SECURITY_ATTRIBUTES).cast(),
            );
        LocalFree(desc);
        Ok(pipe?)
    }
}

async fn write<W: AsyncWrite + Unpin, T: serde::Serialize>(
    writer: &mut W,
    value: &T,
) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= MAX, "本地消息过大");
    writer.write_u32(bytes.len() as u32).await?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}
async fn read<R: AsyncRead + Unpin, T: serde::de::DeserializeOwned>(reader: &mut R) -> Result<T> {
    let n = reader.read_u32().await? as usize;
    ensure!(n <= MAX, "本地消息过大");
    let mut data = vec![0; n];
    reader.read_exact(&mut data).await?;
    Ok(serde_json::from_slice(&data)?)
}

async fn respond<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    shared: Arc<Mutex<Manager>>,
) -> Result<()> {
    let request: Request = timeout(Duration::from_secs(8), read(&mut stream)).await??;
    let result = tokio::task::spawn_blocking(move || {
        let mut manager = shared
            .lock()
            .map_err(|_| anyhow::anyhow!("本地管理服务异常"))?;
        ensure!(!manager.shutdown, "服务正在退出");
        manager.handle(request)
    })
    .await?;
    let mut response = match result {
        Ok(data) => json!({"ok":true,"data":data}),
        Err(e) => json!({"ok":false,"error":format!("{e:#}")}),
    };
    if serde_json::to_vec(&response)?.len() > MAX {
        response = json!({"ok":false,"error":"记录过多，请缩小查询范围"})
    }
    timeout(Duration::from_secs(10), write(&mut stream, &response)).await??;
    Ok(())
}

pub async fn serve(home: PathBuf) -> Result<()> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(home.join("service.lock"))?;
    lock.try_lock().context("该数据目录已有 MCDev 服务")?;
    let shared = Arc::new(Mutex::new(Manager::open(&home)?));
    #[cfg(windows)]
    let mut server = listener(&home, true)?;
    #[cfg(unix)]
    let server = {
        use std::os::unix::fs::PermissionsExt;
        let dir = home.join("ipc");
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        let path = addr(&home);
        if path.exists() {
            fs::remove_file(&path)?;
        }
        tokio::net::UnixListener::bind(path)?
    };
    let mut ticks = tokio::time::interval(Duration::from_millis(180));
    let semaphore = Arc::new(tokio::sync::Semaphore::new(32));
    loop {
        #[cfg(windows)]
        let connection = server.connect();
        #[cfg(unix)]
        let connection = server.accept();
        tokio::select! {
            _=ticks.tick()=>{
                if let Ok(mut m)=shared.try_lock(){
                    m.tick();if m.shutdown{break}
                }
            }
            connected=connection=>{
                #[cfg(windows)]let stream={connected?;std::mem::replace(&mut server,listener(&home,false)?)};
                #[cfg(unix)]let stream=connected?.0;
                let Ok(permit)=semaphore.clone().try_acquire_owned()else{continue};
                let shared=shared.clone();
                tokio::spawn(async move{let _permit=permit;if let Err(e)=respond(stream,shared).await{eprintln!("IPC {e:#}")}});
            }
        }
    }
    sleep(Duration::from_millis(200)).await;
    #[cfg(unix)]
    let _ = fs::remove_file(addr(&home));
    drop(lock);
    Ok(())
}
fn spawn(home: &Path, exe: &Path) -> Result<()> {
    let log = File::options()
        .create(true)
        .append(true)
        .open(home.join("service.log"))?;
    let mut cmd = Command::new(exe);
    platform::background(&mut cmd);
    let mut child = cmd
        .args(["service", "run"])
        .env("MCDEV_HOME", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .context("启动 MCDev 后台服务失败")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
pub fn cli_path() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("mcdev{}", std::env::consts::EXE_SUFFIX)))
}
pub async fn call(request: Request, auto: bool) -> Result<Value> {
    let dir = home()?;
    let mut tries = 0;
    let mut stream = loop {
        #[cfg(windows)]
        let result = tokio::net::windows::named_pipe::ClientOptions::new().open(addr(&dir));
        #[cfg(unix)]
        let result = tokio::net::UnixStream::connect(addr(&dir)).await;
        match result {
            Ok(pipe) => break pipe,
            Err(e) => {
                let busy = cfg!(windows) && e.raw_os_error() == Some(231);
                let absent = matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                );
                if !absent && !busy {
                    return Err(e).context("连接本地运行服务失败");
                }
                if tries == 0 && auto && absent {
                    spawn(&dir, &cli_path()?)?
                }
                if !auto && !busy || tries > 100 {
                    bail!(
                        "未连接到 MCDev 服务，详见 {}",
                        dir.join("service.log").display()
                    )
                }
                sleep(Duration::from_millis(60)).await;
                tries += 1;
            }
        }
    };
    // A request is never retried after being written, even if the reply gets lost.
    let result: Value = timeout(Duration::from_secs(90), async {
        write(&mut stream, &request).await?;
        read(&mut stream).await
    })
    .await
    .context("服务响应超时，请先查询 status 再重试")??;
    if result["ok"] != true {
        bail!("{}", result["error"].as_str().unwrap_or("本地服务响应异常"))
    }
    Ok(result["data"].clone())
}
