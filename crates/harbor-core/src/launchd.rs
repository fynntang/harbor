//! One-shot launchd bootstrap. Launch configuration travels only over a private local socket.
use crate::{fsutil, AppInfo, Profile};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: usize = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaunchSpec {
    bundle: PathBuf,
    executable: PathBuf,
    identifier: String,
    gui_home: PathBuf,
    cwd: PathBuf,
    log: PathBuf,
    env: Vec<(Vec<u8>, Vec<u8>)>,
}

fn check_peer(stream: &UnixStream) -> Result<()> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: both outputs are valid pointers; getpeereid only inspects this socket.
    ensure!(
        unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } == 0
            && uid == unsafe { libc::geteuid() },
        "Unexpected launch socket owner"
    );
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(())
}

fn frame_write(stream: &mut UnixStream, value: &LaunchSpec) -> Result<()> {
    let data = serde_json::to_vec(value)?;
    ensure!(
        data.len() <= LIMIT,
        "Launch configuration exceeds size limit"
    );
    stream.write_all(&(data.len() as u32).to_be_bytes())?;
    stream.write_all(&data)?;
    Ok(())
}

fn frame_read(stream: &mut UnixStream) -> Result<LaunchSpec> {
    let mut size = [0; 4];
    stream.read_exact(&mut size)?;
    let size = u32::from_be_bytes(size) as usize;
    ensure!(size <= LIMIT, "Launch configuration exceeds size limit");
    let mut data = vec![0; size];
    stream.read_exact(&mut data)?;
    serde_json::from_slice(&data).context("Invalid launch configuration")
}

/// Called only by the bundled CLI's hidden launchd entrypoint. Never prints the specification.
pub fn exec_from_socket(socket: &Path) -> Result<()> {
    crate::process::require_macos()?;
    let parent = socket.parent().context("Missing launch socket directory")?;
    let directory = fs::symlink_metadata(parent)?;
    let metadata = fs::symlink_metadata(socket)?;
    // SAFETY: geteuid has no preconditions.
    let uid = unsafe { libc::geteuid() };
    ensure!(
        directory.is_dir()
            && directory.uid() == uid
            && directory.permissions().mode() & 0o077 == 0
            && parent.canonicalize()? == parent
            && metadata.file_type().is_socket()
            && metadata.uid() == uid,
        "Unsafe launch socket"
    );
    let mut stream = UnixStream::connect(socket)?;
    check_peer(&stream)?;
    let spec = frame_read(&mut stream)?;
    let app = AppInfo::inspect(&spec.bundle)?;
    ensure!(
        app.executable == spec.executable && app.bundle_id == spec.identifier,
        "App identity changed before native launch"
    );
    ensure!(
        spec.cwd.is_absolute() && spec.cwd.is_dir() && spec.gui_home.is_absolute(),
        "Invalid launch directories"
    );
    let log = fsutil::private_append(&spec.log)?;
    let mut command = Command::new(&spec.executable);
    let mut argument = OsString::from("--user-data-dir=");
    argument.push(&spec.gui_home);
    command
        .arg(argument)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(
            spec.env
                .into_iter()
                .map(|(key, value)| (OsString::from_vec(key), OsString::from_vec(value))),
        )
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    // The socket closes on successful exec. The PID and launchd resource coalition stay the same.
    // SAFETY: umask changes only this short-lived, single-threaded CLI process.
    unsafe {
        libc::umask(0o077);
    }
    stream.write_all(&std::process::id().to_be_bytes())?;
    let error = command.exec();
    // Send only a fixed marker. OS errors and environment values never enter the protocol/log.
    let _ = stream.write_all(b"exec_failed");
    Err(error).context("Could not execute client")
}

fn launchctl(args: &[&str]) -> Result<String> {
    let mut child = Command::new("/bin/launchctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "launchctl {} failed", args[0]);
            let mut text = String::new();
            child
                .stdout
                .take()
                .context("Missing launchctl output")?
                .take(4096)
                .read_to_string(&mut text)?;
            return Ok(text);
        }
        if Instant::now() >= deadline {
            // Only this launchctl command is stopped, never a client or its tools.
            let _ = child.kill();
            let _ = child.wait();
            bail!("launchctl {} timed out", args[0]);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

// Before the private configuration is delivered, the job can only be the waiting CLI.
// Unload that job on errors so a failed bootstrap cannot leave a dormant task behind.
struct PendingJob(Option<String>);
impl Drop for PendingJob {
    fn drop(&mut self) {
        if let Some(target) = &self.0 {
            let _ = launchctl(&["bootout", target]);
        }
    }
}

fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 is a liveness query and sends no signal.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

pub(crate) fn spawn(
    profile: &Profile,
    environment: BTreeMap<OsString, OsString>,
    log: &Path,
) -> Result<u32> {
    let temporary = tempfile::Builder::new()
        .prefix("harbor-launch-")
        .tempdir_in("/private/tmp")?;
    let directory = temporary.path().canonicalize()?;
    let socket = directory.join("launch.sock");
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    let spec = LaunchSpec {
        bundle: profile.app_bundle.clone(),
        executable: profile.executable.clone(),
        identifier: profile.bundle_id.clone(),
        gui_home: profile.gui_home.clone(),
        cwd: profile.working_directory.clone(),
        log: log.to_path_buf(),
        env: environment
            .into_iter()
            .map(|(key, value)| (key.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect(),
    };
    // Validate the bound before loading a system job.
    ensure!(
        serde_json::to_vec(&spec)?.len() <= LIMIT,
        "Launch configuration exceeds size limit"
    );
    let executable = std::env::current_exe()?;
    let label = format!(
        "local.harbor.launch.{}",
        directory.file_name().unwrap().to_string_lossy()
    );
    // SAFETY: geteuid has no preconditions.
    let domain = format!("gui/{}", unsafe { libc::geteuid() });
    let target = format!("{domain}/{label}");
    let definition = directory.join("launch.plist");
    let mut job = plist::Dictionary::new();
    job.insert("Label".into(), label.into());
    job.insert(
        "ProgramArguments".into(),
        plist::Value::Array(vec![
            executable.to_str().context("Non-UTF-8 CLI path")?.into(),
            "__exec".into(),
            socket.to_str().context("Non-UTF-8 socket path")?.into(),
        ]),
    );
    for (key, value) in [
        ("RunAtLoad", false),
        ("KeepAlive", false),
        ("LaunchOnlyOnce", true),
        ("AbandonProcessGroup", true),
    ] {
        job.insert(key.into(), value.into());
    }
    job.insert("ProcessType".into(), "Interactive".into());
    job.insert("StandardInPath".into(), "/dev/null".into());
    job.insert("StandardOutPath".into(), "/dev/null".into());
    job.insert(
        "StandardErrorPath".into(),
        log.to_str().context("Non-UTF-8 log path")?.into(),
    );
    job.insert("Umask".into(), 63.into());
    plist::Value::Dictionary(job).to_file_xml(&definition)?;
    let mut pending = PendingJob(Some(target.clone()));
    launchctl(&["bootstrap", &domain, definition.to_str().unwrap()])?;
    fs::remove_file(&definition)?;
    let started = launchctl(&["kickstart", "-p", &target]);
    let pid =
        match started.and_then(|text| text.trim().parse::<u32>().context("Invalid launchd PID")) {
            Ok(pid) if pid > 0 => pid,
            _ => {
                // No launch configuration was sent, so the target application cannot have executed.
                let _ = launchctl(&["bootout", &target]);
                bail!("Could not start the one-shot launch task");
            }
        };
    let deadline = Instant::now() + TIMEOUT;
    let result = (|| -> Result<()> {
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
            // kickstart can report a PID before the task is visible to signal-0 queries.
            // Keep the private endpoint alive until the bounded handshake deadline.
            ensure!(
                Instant::now() < deadline,
                "App exited during startup or the launch task connection timed out"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        check_peer(&stream)?;
        use std::os::fd::AsRawFd;
        let mut peer_pid: libc::pid_t = 0;
        let mut length = std::mem::size_of_val(&peer_pid) as libc::socklen_t;
        // SAFETY: LOCAL_PEERPID writes a pid_t into a correctly sized writable buffer.
        ensure!(
            unsafe {
                libc::getsockopt(
                    stream.as_raw_fd(),
                    0,
                    libc::LOCAL_PEERPID,
                    (&mut peer_pid as *mut libc::pid_t).cast(),
                    &mut length,
                )
            } == 0
                && peer_pid == pid as libc::pid_t,
            "Unexpected launch socket process"
        );
        // Configuration may cause exec immediately; never signal this job after delivery starts.
        pending.0 = None;
        frame_write(&mut stream, &spec)?;
        let mut actual = [0; 4];
        stream
            .read_exact(&mut actual)
            .context("Launch task rejected configuration")?;
        ensure!(
            u32::from_be_bytes(actual) == pid,
            "Unexpected launch task PID"
        );
        let mut failure = [0; 1];
        ensure!(
            stream.read(&mut failure)? == 0,
            "App could not execute during startup"
        );
        Ok(())
    })();
    // After a successful exec this task becomes the app; never boot it out on a late error.
    result?;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        ensure!(
            alive(pid),
            "App exited during startup; inspect its launch log"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let running = crate::process::find_running(&profile.executable)?;
    ensure!(
        running
            .iter()
            .any(|p| p.pid == pid && crate::process::matches_profile(p, profile)),
        "App exited during startup or its launch identity changed; inspect the selected instance"
    );
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_oversized_frame_before_allocation() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        writer
            .write_all(&((LIMIT + 1) as u32).to_be_bytes())
            .unwrap();
        assert!(frame_read(&mut reader)
            .err()
            .unwrap()
            .to_string()
            .contains("size limit"));
    }
    #[test]
    fn unsafe_socket_parent_is_rejected_before_connecting() {
        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("launch.sock");
        let _listener = UnixListener::bind(&socket).unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(exec_from_socket(&socket)
            .unwrap_err()
            .to_string()
            .contains("Unsafe launch socket"));
    }
}
