//! Starting, restarting and stopping the daemon from the command line, and the steps that need administrator rights.
//!
//! `periwire start` starts the daemon in the background (as root on Linux, because importing needs it: it asks for the password itself, through
//! sudo or the desktop's polkit prompt). `periwire restart` does the same to a daemon that runs. Both pick the right way by themselves: the service
//! manager when the daemon is a service, the daemon's own restart when it is not. `doctor --fix` (see `fix`) and `self-update` use the same pieces.
mod elevate;
pub mod fix;

use crate::{daemon, identity, service};
use anyhow::{anyhow, bail, Context, Result};
use periwire_client::Client;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Where a daemon that this program starts as root on Linux keeps its state (the same place the system service uses).
pub const ROOT_HOME: &str = "/var/lib/periwire";

/// One thing to do. Some need administrator rights; `needs_root` says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Linux: make the kernel's vhci-hcd module available, load it, and have it loaded at every boot.
    LoadModule,
    /// Linux: unmask and start usbmuxd (an iPhone or iPad cannot finish connecting without it).
    Usbmuxd,
    /// Stop the running daemon (it ejects imports and gives shared devices back first).
    StopDaemon,
    /// Start the daemon in the background: as root on Linux, as the person running this elsewhere.
    StartDaemon,
    /// The same, but never with administrator rights (`periwire start --user`).
    StartDaemonAsUser,
    /// Start or restart the installed system service.
    ServiceStart,
    ServiceRestart,
}

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::LoadModule => "load-module",
            Step::Usbmuxd => "usbmuxd",
            Step::StopDaemon => "stop-daemon",
            Step::StartDaemon => "start-daemon",
            Step::StartDaemonAsUser => "start-daemon-user",
            Step::ServiceStart => "service-start",
            Step::ServiceRestart => "service-restart",
        }
    }

    pub fn parse(s: &str) -> Option<Step> {
        [Step::LoadModule, Step::Usbmuxd, Step::StopDaemon, Step::StartDaemon, Step::StartDaemonAsUser, Step::ServiceStart, Step::ServiceRestart].into_iter().find(|x| x.name() == s)
    }

    /// Does this step need administrator rights on this system?
    pub fn needs_root(self) -> bool {
        match self {
            Step::LoadModule | Step::Usbmuxd => cfg!(target_os = "linux"),
            Step::ServiceStart | Step::ServiceRestart => cfg!(unix),
            Step::StartDaemon => cfg!(target_os = "linux"),
            Step::StopDaemon | Step::StartDaemonAsUser => false,
        }
    }
}

/// What the running daemon reports, or `None` when nothing answers.
pub async fn running() -> Option<Value> {
    let mut c = Client::connect_default().await.ok()?;
    c.call("status", json!({})).await.ok()
}

/// Wait until a daemon answers (with a pid other than `not_pid`), or (`want_running` false) until none does. `None` on timeout.
pub async fn wait_for(timeout: Duration, want_running: bool, not_pid: Option<u64>) -> Option<Value> {
    let end = Instant::now() + timeout;
    loop {
        match (running().await, want_running) {
            (Some(st), true) if not_pid.is_none() || st["pid"].as_u64() != not_pid => return Some(st),
            (None, false) => return Some(json!({})),
            _ => {}
        }
        if Instant::now() >= end {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// This program's own path. Linux adds " (deleted)" to the path of a program that was replaced while it ran (an update): the new one is at the same path.
pub fn exe() -> Result<PathBuf> {
    let p = std::env::current_exe().context("cannot tell where this program is")?;
    let s = p.to_string_lossy();
    Ok(PathBuf::from(s.strip_suffix(" (deleted)").unwrap_or(&s).to_string()))
}

/// Who runs this: the login name (for `--socket-user`), whoever started sudo when this is root already.
pub fn current_user() -> Option<String> {
    #[cfg(unix)]
    {
        if daemon::is_root() {
            return std::env::var("SUDO_USER").ok().filter(|u| !u.is_empty() && u != "root");
        }
        let pw = unsafe { libc::getpwuid(libc::geteuid()) };
        if !pw.is_null() {
            return Some(unsafe { std::ffi::CStr::from_ptr((*pw).pw_name) }.to_string_lossy().into_owned());
        }
        std::env::var("USER").ok()
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The file a background daemon's output goes to (a daemon nobody can read the log of is one nobody can fix).
pub fn log_path() -> PathBuf {
    std::env::var_os("PERIWIRE_LOG_FILE").map(PathBuf::from).unwrap_or_else(|| identity::home().join("daemon.log"))
}

/// Run `program` in the background, away from this terminal, with its output appended to `log`.
pub fn spawn_detached(program: &Path, args: &[String], env: &[(&str, String)], env_remove: &[&str], log: Option<&Path>) -> Result<u32> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null());
    env.iter().for_each(|(k, v)| {
        cmd.env(k, v);
    });
    env_remove.iter().for_each(|k| {
        cmd.env_remove(k);
    });
    let file = log.and_then(|p| {
        std::fs::create_dir_all(p.parent()?).ok()?;
        std::fs::OpenOptions::new().create(true).append(true).open(p).ok()
    });
    match file.and_then(|f| f.try_clone().ok().map(|c| (f, c))) {
        Some((a, b)) => cmd.stdout(Stdio::from(a)).stderr(Stdio::from(b)),
        None => cmd.stdout(Stdio::null()).stderr(Stdio::null()),
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid(); // its own session: closing this terminal must not take the daemon with it
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0800_0000); // DETACHED_PROCESS | CREATE_NO_WINDOW
    }
    Ok(cmd.spawn().with_context(|| format!("starting {}", program.display()))?.id())
}

/// The arguments of the daemon this program starts: it belongs to whoever asked, even when it runs as root.
fn daemon_args(for_user: Option<&str>) -> Vec<String> {
    let mut a = vec!["daemon".to_string()];
    if let (true, Some(u)) = (cfg!(unix), for_user.filter(|u| !u.is_empty() && *u != "root")) {
        a.extend(["--socket-user".into(), u.into()]);
    }
    a
}

/// Start the daemon in the background. As root on Linux it keeps its state where the service does.
fn start_background(for_user: Option<&str>) -> Result<String> {
    let args = daemon_args(for_user);
    let mut env = vec![];
    let mut home_note = String::new();
    if cfg!(target_os = "linux") && daemon::is_root() && std::env::var_os("PERIWIRE_HOME").is_none() {
        env.push(("PERIWIRE_HOME", ROOT_HOME.to_string()));
        home_note = format!(" (state in {ROOT_HOME})");
    }
    let log = match env.first() {
        Some((_, h)) => PathBuf::from(h).join("daemon.log"),
        None => log_path(),
    };
    env.push(("PERIWIRE_LOG_FILE", log.display().to_string()));
    let pid = spawn_detached(&exe()?, &args, &env, &[], Some(&log))?;
    Ok(format!("started the daemon{home_note}, log {} (process {pid})", log.display()))
}

/// Do `steps` here: the caller has the rights they need. Returns one line for each.
pub async fn perform(steps: &[Step], for_user: Option<&str>, stop_socket: Option<&Path>) -> Result<Vec<String>> {
    let mut lines = vec![];
    for &st in steps {
        let line = match st {
            Step::LoadModule => elevate::load_module()?,
            Step::Usbmuxd => elevate::usbmuxd()?,
            Step::StopDaemon => stop_daemon(stop_socket).await?,
            Step::StartDaemon | Step::StartDaemonAsUser => start_background(for_user)?,
            Step::ServiceStart => service::start().map(|_| "started the PeriWire service".to_string())?,
            Step::ServiceRestart => service::restart().map(|_| "restarted the PeriWire service".to_string())?,
        };
        lines.push(line);
    }
    Ok(lines)
}

async fn stop_daemon(socket: Option<&Path>) -> Result<String> {
    let client = match socket {
        Some(p) => Client::connect(p).await.ok(),
        None => Client::connect_default().await.ok(),
    };
    let Some(mut c) = client else { return Ok("no daemon was running".into()) };
    let path = c.path.clone();
    let _ = c.call("shutdown", json!({})).await;
    drop(c);
    let end = Instant::now() + Duration::from_secs(25);
    while Client::connect(&path).await.is_ok() {
        if Instant::now() >= end {
            bail!("the daemon did not stop within 25 s (it is still ejecting devices); try again in a moment");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Ok("stopped the daemon".into())
}

/// Do `steps`, asking for administrator rights for those that need them (once, for all of them together).
pub async fn run_steps(steps: &[Step], for_user: Option<&str>) -> Result<Vec<String>> {
    let need = steps.iter().any(|s| s.needs_root());
    if !need || daemon::is_root() {
        return perform(steps, for_user, None).await;
    }
    // Run in order, so that a stop comes before the start it is for: the elevated program does all of it.
    let stop_socket = Client::connect_default().await.ok().map(|c| c.path.clone());
    elevate::run(steps, current_user().as_deref().or(for_user), stop_socket.as_deref())
}

/// What `start` and `restart` were asked.
pub struct StartOpts {
    /// Start without administrator rights (Linux: sharing needs udev access for the devices, and importing is not available).
    pub user: bool,
    /// Seconds to wait for the daemon to answer.
    pub wait: u64,
}

fn say(json_out: bool, what: &str, st: &Value, lines: &[String]) {
    if json_out {
        println!("{}", json!({"result": what, "version": st["version"], "pid": st["pid"], "root": st["root"], "notes": lines}));
        return;
    }
    let v = st["version"].as_str().unwrap_or("");
    println!(
        "{} periwire {v}, process {}{}",
        match what {
            "already_running" => "the daemon is already running:",
            "restarted" => "restarted:",
            _ => "started:",
        },
        st["pid"].as_u64().unwrap_or(0),
        if st["root"].as_bool() == Some(true) { " (root)" } else { "" }
    );
    for l in lines {
        println!("  {l}");
    }
    if cfg!(target_os = "linux") && st["root"].as_bool() != Some(true) {
        println!("  not running as root: devices can be shared if udev lets this user open them, but importing needs root (`periwire doctor fix` restarts it as root)");
    }
}

/// Start the daemon unless one answers. Returns what it reports, what was done, and whether it was already running.
pub async fn start_inner(opts: &StartOpts) -> Result<(Value, Vec<String>, bool)> {
    if let Some(st) = running().await {
        return Ok((st, vec![], true));
    }
    let step = if opts.user {
        Step::StartDaemonAsUser // asked for without administrator rights: not through the service either
    } else if service::installed() {
        Step::ServiceStart
    } else {
        Step::StartDaemon
    };
    let lines = run_steps(&[step], current_user().as_deref()).await?;
    let st = wait_for(Duration::from_secs(opts.wait), true, None).await.ok_or_else(|| anyhow!("the daemon did not answer within {} s; see the log: {}", opts.wait, log_path().display()))?;
    Ok((st, lines, false))
}

/// `periwire start`
pub async fn start(opts: StartOpts, json_out: bool) -> Result<i32> {
    let (st, lines, already) = start_inner(&opts).await?;
    say(json_out, if already { "already_running" } else { "started" }, &st, &lines);
    Ok(0)
}

/// Restart the daemon so that it runs the program that is installed now, with the rights it had. Starts it when it was not running.
pub async fn restart_inner(opts: &StartOpts) -> Result<(Value, Vec<String>)> {
    let Some(old) = running().await else {
        let (st, lines, _) = start_inner(opts).await?;
        return Ok((st, lines));
    };
    let old_pid = old["pid"].as_u64();
    let was_service = old_pid.is_some_and(service::runs_pid);
    let mut lines = vec![];
    let mut c = Client::connect_default().await.map_err(|e| anyhow!("{e}"))?;
    match c.call("restart", json!({})).await {
        Ok(_) => {
            drop(c);
            lines.push("asked the daemon to restart itself".into());
        }
        // A daemon from before `restart` existed: do what it would have done, stop it and start it again, as one step so that a refused password changes nothing.
        Err(e) if e.code == "not_found" => {
            drop(c);
            let steps: Vec<Step> = if was_service {
                vec![Step::ServiceRestart]
            } else if old["root"].as_bool() == Some(true) {
                vec![Step::StopDaemon, Step::StartDaemon]
            } else {
                vec![Step::StopDaemon, if opts.user { Step::StartDaemonAsUser } else { Step::StartDaemon }]
            };
            lines.extend(run_steps(&steps, current_user().as_deref()).await?);
        }
        Err(e) => bail!("{}", e.message),
    }
    let st = match wait_for(Duration::from_secs(opts.wait), true, old_pid).await {
        Some(st) => st,
        None if was_service => {
            // The service manager did not bring it back (an old unit without a restart rule): start it.
            lines.extend(run_steps(&[Step::ServiceStart], current_user().as_deref()).await?);
            wait_for(Duration::from_secs(opts.wait), true, old_pid).await.ok_or_else(|| anyhow!("the daemon did not come back; see `systemctl status periwire` and {}", log_path().display()))?
        }
        None => bail!("the daemon stopped but did not come back within {} s; see the log: {}", opts.wait, log_path().display()),
    };
    Ok((st, lines))
}

/// `periwire restart`
pub async fn restart(opts: StartOpts, json_out: bool) -> Result<i32> {
    let (st, lines) = restart_inner(&opts).await?;
    say(json_out, "restarted", &st, &lines);
    Ok(0)
}

// ---------------------------------------------------------------- the daemon's side of `restart`

static RESTART: AtomicBool = AtomicBool::new(false);

/// The daemon was asked to restart itself (`restart` in the control API): check that it can, then stop; `finish_restart` does the rest once everything is released.
pub fn request_restart() -> Result<()> {
    let exe = exe()?;
    let s = exe.to_string_lossy();
    if s.contains("/.mount_") || s.contains("/AppImage") {
        bail!("this daemon runs from an AppImage, which cannot start itself again: stop it (`periwire stop`) and start the app or `periwire start` again");
    }
    if !exe.is_file() {
        bail!("the program this daemon runs from ({}) is gone, so it cannot start itself again: `periwire stop`, then `periwire start`", exe.display());
    }
    RESTART.store(true, Ordering::SeqCst);
    Ok(())
}

pub fn restart_requested() -> bool {
    RESTART.load(Ordering::SeqCst)
}

/// Linux (systemd) and macOS (launchd) bring a service back when it exits with an error; anywhere else the daemon starts its successor itself.
/// `INVOCATION_ID` is not proof of a service on Linux (it is inherited by everything a desktop session starts): the daemon's own control group is.
fn under_service_manager() -> bool {
    #[cfg(target_os = "linux")]
    {
        return in_service_cgroup(&std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default());
    }
    #[allow(unreachable_code)]
    {
        cfg!(target_os = "macos") && std::env::var("XPC_SERVICE_NAME").is_ok_and(|n| n.contains("periwire"))
    }
}

/// Does this `/proc/<pid>/cgroup` text say the process lives in the periwire service's control group?
#[cfg(any(target_os = "linux", test))]
fn in_service_cgroup(text: &str) -> bool {
    text.lines().any(|l| l.rsplit('/').next().is_some_and(|leaf| leaf == "periwire.service"))
}

/// Called last, after the daemon released everything: come back as the program that is installed now.
pub fn finish_restart() {
    if under_service_manager() {
        crate::logln!("restarting: the service manager starts the new program");
        std::process::exit(75); // "try again": not a success, so `Restart=on-failure` brings it back (launchd's KeepAlive does on any exit)
    }
    let Ok(exe) = exe() else { return };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let log = log_path();
    let env = vec![("PERIWIRE_LOG_FILE", log.display().to_string())];
    #[cfg(unix)]
    let (program, full) = (PathBuf::from("sh"), [vec!["-c".to_string(), "sleep 1; exec \"$0\" \"$@\"".into(), exe.display().to_string()], args].concat());
    #[cfg(windows)]
    let (program, full) = (exe.clone(), args);
    match spawn_detached(&program, &full, &env, &[], Some(&log)) {
        Ok(pid) => crate::logln!("restarting: the new daemon is starting (process {pid}), log {}", log.display()),
        Err(e) => crate::logln!("could not start the new daemon: {e:#}; start it with `periwire start`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_round_trip_through_their_names_and_only_the_privileged_ones_ask_for_rights() {
        for s in [Step::LoadModule, Step::Usbmuxd, Step::StopDaemon, Step::StartDaemon, Step::StartDaemonAsUser, Step::ServiceStart, Step::ServiceRestart] {
            assert_eq!(Step::parse(s.name()), Some(s));
        }
        assert_eq!(Step::parse("rm -rf"), None, "the elevated program runs only steps it knows by name");
        assert!(!Step::StartDaemonAsUser.needs_root() && !Step::StopDaemon.needs_root(), "stopping needs only the control socket, and --user never asks");
    }

    #[test]
    fn the_daemon_belongs_to_the_person_who_asked_not_to_root() {
        assert_eq!(daemon_args(None), vec!["daemon"]);
        if cfg!(unix) {
            assert_eq!(daemon_args(Some("sam")), vec!["daemon", "--socket-user", "sam"]);
            assert_eq!(daemon_args(Some("root")), vec!["daemon"]);
            assert_eq!(daemon_args(Some("")), vec!["daemon"]);
        }
    }

    #[test]
    fn only_a_process_in_the_service_control_group_counts_as_a_service() {
        assert!(in_service_cgroup("0::/system.slice/periwire.service\n"));
        assert!(in_service_cgroup("0::/user.slice/user-1000.slice/user@1000.service/app.slice/periwire.service\n"));
        assert!(!in_service_cgroup("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-claude.scope\n"), "a desktop session is not the service");
        assert!(!in_service_cgroup("0::/system.slice/not-periwire.service\n"));
    }

    #[test]
    fn a_replaced_program_is_found_at_its_old_path() {
        let p = exe().unwrap();
        assert!(!p.to_string_lossy().ends_with("(deleted)"));
    }
}
