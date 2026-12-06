//! Asking for administrator rights, and the Linux steps that need them.
//!
//! The steps are run by this same program, started again through `sudo` (in a terminal, or with a password-less sudo), `pkexec` (the desktop's own
//! password dialog, when there is a desktop and no terminal) or `osascript` (macOS). The elevated copy is told which steps to run by name and runs
//! nothing else; one prompt covers all of them.
use super::Step;
use anyhow::{anyhow, bail, Result};
use std::io::IsTerminal;
use std::path::Path;
use std::process::{Command, Stdio};

fn quiet(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn have(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

#[cfg(target_os = "linux")]
fn run_checked(cmd: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(cmd).args(args).stdin(Stdio::null()).output().map_err(|e| anyhow!("could not run `{cmd}`: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    bail!("`{cmd} {}` failed: {}", args.join(" "), text.trim().lines().last().unwrap_or("no message"))
}

/// How to get administrator rights right now, if at all.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum How {
    /// sudo without a password prompt (a cached ticket or a NOPASSWD rule).
    SudoQuiet,
    /// sudo, which asks on this terminal.
    SudoTerminal,
    /// The desktop's password dialog.
    Pkexec,
    /// macOS's password dialog.
    Osascript,
}

/// What can be used, given what is installed and where this runs.
pub fn choose(sudo: bool, sudo_quiet: bool, terminal: bool, pkexec: bool, desktop: bool, osascript: bool) -> Option<How> {
    if sudo && sudo_quiet {
        Some(How::SudoQuiet)
    } else if sudo && terminal {
        Some(How::SudoTerminal)
    } else if pkexec && desktop {
        Some(How::Pkexec)
    } else if osascript && !terminal {
        Some(How::Osascript)
    } else if sudo {
        Some(How::SudoTerminal) // no terminal to ask on, but let sudo say why it cannot
    } else {
        None
    }
}

fn how() -> Option<How> {
    let sudo = have("sudo");
    let desktop = std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
    choose(sudo, sudo && quiet("sudo", &["-n", "true"]), std::io::stdin().is_terminal(), have("pkexec"), desktop, cfg!(target_os = "macos") && have("osascript"))
}

/// The arguments the elevated copy gets.
pub fn elevated_args(steps: &[Step], user: Option<&str>, stop_socket: Option<&Path>) -> Vec<String> {
    let mut a = vec!["elevated".to_string()];
    if let Some(u) = user {
        a.extend(["--for-user".into(), u.into()]);
    }
    if let Some(s) = stop_socket {
        a.extend(["--stop-socket".into(), s.display().to_string()]);
    }
    a.extend(steps.iter().map(|s| s.name().to_string()));
    a
}

/// Run `steps` as administrator. Returns what the elevated copy printed, one line per step.
pub fn run(steps: &[Step], user: Option<&str>, stop_socket: Option<&Path>) -> Result<Vec<String>> {
    let exe = super::exe()?;
    let args = elevated_args(steps, user, stop_socket);
    let how = how().ok_or_else(|| anyhow!("this needs administrator rights and there is no way to ask for them here: run `sudo periwire {}`", args.join(" ")))?;
    eprintln!(
        "this needs administrator rights ({}); asking...",
        match how {
            How::SudoQuiet | How::SudoTerminal => "sudo",
            How::Pkexec => "the desktop's password dialog",
            How::Osascript => "macOS's password dialog",
        }
    );
    let out = match how {
        How::SudoQuiet => Command::new("sudo").arg("-n").arg("--").arg(&exe).args(&args).stdin(Stdio::null()).stderr(Stdio::inherit()).output(),
        How::SudoTerminal => Command::new("sudo").arg("--").arg(&exe).args(&args).stderr(Stdio::inherit()).output(), // stdin stays the terminal for the password
        How::Pkexec => Command::new("pkexec").arg(&exe).args(&args).stdin(Stdio::null()).stderr(Stdio::inherit()).output(),
        How::Osascript => {
            let words: Vec<String> = std::iter::once(exe.display().to_string()).chain(args.iter().cloned()).collect();
            if words.iter().any(|w| w.chars().any(|c| !(c.is_ascii_alphanumeric() || "/._-:=@ ".contains(c)))) {
                bail!("a path or name here has characters that cannot be passed to macOS's password dialog safely: run `sudo periwire {}` in a terminal", args.join(" "));
            }
            let cmd = words.iter().map(|w| format!("'{w}'")).collect::<Vec<_>>().join(" ");
            Command::new("osascript").args(["-e", &format!("do shell script \"{cmd}\" with administrator privileges")]).stdin(Stdio::null()).output()
        }
    }
    .map_err(|e| anyhow!("could not ask for administrator rights: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        let why = match out.status.code() {
            Some(126 | 127) if how == How::Pkexec => "the password dialog was dismissed or not allowed",
            _ => "administrator rights were not granted, or a step failed",
        };
        bail!("{why}{}", text.lines().last().map(|l| format!(": {l}")).unwrap_or_default());
    }
    Ok(text.lines().map(String::from).filter(|l| !l.trim().is_empty()).collect())
}

// ------------------------------------------------------------ the steps that need the rights

#[cfg(target_os = "linux")]
pub fn load_module() -> Result<String> {
    use crate::import::vhci;
    let mut did = vec![];
    if !vhci::available() {
        let rel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string();
        if !have("apt-get") || rel.is_empty() {
            bail!("the kernel module vhci-hcd is not installed and this system has no apt: install the package of your distribution that carries the usbip kernel modules");
        }
        // Ubuntu keeps the usbip modules in the "extra" modules package of the running kernel.
        run_checked("apt-get", &["install", "-y", &format!("linux-modules-extra-{rel}")])?;
        did.push(format!("installed linux-modules-extra-{rel}"));
    }
    if !vhci::loaded() {
        run_checked("modprobe", &["vhci-hcd"])?;
        did.push("loaded vhci-hcd".into());
    }
    let conf = Path::new("/etc/modules-load.d/periwire.conf");
    if conf.parent().is_some_and(Path::is_dir) && std::fs::read_to_string(conf).ok().as_deref() != Some("vhci-hcd\n") {
        std::fs::write(conf, "vhci-hcd\n").map_err(|e| anyhow!("writing {}: {e}", conf.display()))?;
        did.push(format!("vhci-hcd now loads at every boot ({})", conf.display()));
    }
    Ok(if did.is_empty() { "vhci-hcd was already loaded and set to load at boot".into() } else { did.join("; ") })
}

#[cfg(not(target_os = "linux"))]
pub fn load_module() -> Result<String> {
    Ok("nothing to load on this system".into())
}

#[cfg(target_os = "linux")]
pub fn usbmuxd() -> Result<String> {
    let _ = run_checked("systemctl", &["unmask", "usbmuxd"]);
    run_checked("systemctl", &["start", "usbmuxd"])?;
    Ok("usbmuxd is running again".into())
}

#[cfg(not(target_os = "linux"))]
pub fn usbmuxd() -> Result<String> {
    Ok("nothing to do on this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quietest_way_to_get_rights_wins_and_a_terminal_is_used_for_a_password() {
        assert_eq!(choose(true, true, false, true, true, false), Some(How::SudoQuiet), "a password-less sudo needs nobody");
        assert_eq!(choose(true, false, true, true, true, false), Some(How::SudoTerminal), "in a terminal, ask there");
        assert_eq!(choose(true, false, false, true, true, false), Some(How::Pkexec), "from the app there is no terminal: the desktop's dialog");
        assert_eq!(choose(true, false, false, false, false, true), Some(How::Osascript));
        assert_eq!(choose(false, false, true, false, false, false), None);
        assert_eq!(choose(true, false, false, false, false, false), Some(How::SudoTerminal), "sudo gets to explain why it cannot ask");
    }

    #[test]
    fn the_elevated_copy_is_told_steps_by_name() {
        let a = elevated_args(&[Step::LoadModule, Step::StartDaemon], Some("sam"), Some(Path::new("/run/user/1000/periwire.sock")));
        assert_eq!(a, vec!["elevated", "--for-user", "sam", "--stop-socket", "/run/user/1000/periwire.sock", "load-module", "start-daemon"]);
        assert_eq!(elevated_args(&[Step::Usbmuxd], None, None), vec!["elevated", "usbmuxd"]);
    }
}
