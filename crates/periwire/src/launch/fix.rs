//! `periwire doctor --fix`: do what the health checks say to do.
//!
//! `plan` turns the checks into actions (a pure function: easy to test), `apply` does them. Everything that needs administrator rights is done in
//! one elevated run (one password prompt). Things only a person can decide stay on the list as "yours to do": trusting a computer (the fingerprint has
//! to be compared out of band), another program holding the devices, a broken exporter port.
use super::{restart_inner, run_steps, start_inner, StartOpts, Step};
use crate::backend::Backend;
use crate::ui::*;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::io::IsTerminal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    LoadModule,
    Usbmuxd,
    /// Linux: the daemon must run as root to import. Starts it, or restarts it if it runs without.
    DaemonAsRoot,
    StartDaemon,
    RestartDaemon,
    SelfInstall,
    WindowsDriver,
}

/// What `doctor --fix` knows about this computer.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub linux: bool,
    pub windows: bool,
    pub vhci_loaded: bool,
    pub service: bool,
    /// The running daemon: (pid, runs as root).
    pub daemon: Option<(u64, bool)>,
}

impl Ctx {
    pub fn detect(daemon: Option<&Value>) -> Ctx {
        Ctx {
            linux: cfg!(target_os = "linux"),
            windows: cfg!(windows),
            #[cfg(target_os = "linux")]
            vhci_loaded: crate::import::vhci::loaded(),
            #[cfg(not(target_os = "linux"))]
            vhci_loaded: false,
            service: crate::service::installed(),
            daemon: daemon.map(|st| (st["pid"].as_u64().unwrap_or(0), st["root"].as_bool() == Some(true))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub action: Action,
    /// One line for the person: what will be done.
    pub what: String,
    /// Needs administrator rights.
    pub root: bool,
}

#[derive(Debug, Clone)]
pub struct Manual {
    pub id: String,
    pub title: String,
    pub how: String,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub items: Vec<Item>,
    pub manual: Vec<Manual>,
}

/// Can `doctor --fix` fix the check with this id (on this system)? Shown by the app as a button.
pub fn auto(id: &str) -> bool {
    match id {
        "import" | "usb-perms" | "usbmuxd" => cfg!(target_os = "linux"),
        "usbip-win2" => cfg!(windows),
        "daemon" | "daemon-version" | "cli-path" | "cli-link" => true,
        _ => false,
    }
}

fn is_bad(c: &Value) -> bool {
    matches!(c["status"].as_str(), Some("warn" | "fail"))
}

pub fn plan(checks: &[Value], ctx: &Ctx) -> Plan {
    let bad: Vec<&str> = checks.iter().filter(|c| is_bad(c)).filter_map(|c| c["id"].as_str()).collect();
    let has = |id: &str| bad.contains(&id);
    let mut p = Plan::default();
    let mut covered: Vec<&str> = vec![];
    fn add<'a>(p: &mut Plan, covered: &mut Vec<&'a str>, action: Action, what: String, root: bool, ids: &[&'a str]) {
        p.items.push(Item { action, what, root });
        covered.extend(ids.iter().copied());
    }
    let daemon_root = ctx.daemon.is_some_and(|(_, r)| r);

    if ctx.linux && has("import") && !ctx.vhci_loaded {
        add(&mut p, &mut covered, Action::LoadModule, "make the kernel's vhci-hcd module available and load it now and at every boot".into(), true, &[]);
    }
    if ctx.linux && has("usbmuxd") {
        add(&mut p, &mut covered, Action::Usbmuxd, "unmask and start usbmuxd (an iPhone or iPad cannot finish connecting without it)".into(), true, &["usbmuxd"]);
    }
    let needs_root_daemon = ctx.linux && !daemon_root && (has("import") || has("usb-perms") || has("daemon"));
    if needs_root_daemon {
        let what = match (ctx.service, ctx.daemon.is_some()) {
            (true, _) => "restart the PeriWire service (it runs as root)".to_string(),
            (false, true) => "restart the daemon as root, so it can attach devices (it is running without)".to_string(),
            (false, false) => "start the daemon as root, so it can attach devices".to_string(),
        };
        add(&mut p, &mut covered, Action::DaemonAsRoot, what, true, &["import", "usb-perms", "daemon", "daemon-version"]);
    } else if has("daemon") && ctx.daemon.is_none() {
        add(&mut p, &mut covered, Action::StartDaemon, "start the daemon".into(), false, &["daemon"]);
    } else if has("daemon-version") {
        add(
            &mut p,
            &mut covered,
            Action::RestartDaemon,
            "restart the daemon so it runs the program that is installed now".into(),
            daemon_root, // a daemon new enough to restart itself needs no rights, an older one is restarted through them
            &["daemon-version"],
        );
    }
    if has("cli-path") || has("cli-link") {
        add(&mut p, &mut covered, Action::SelfInstall, "set up the `periwire` command in your shells (a link in ~/.local/bin, or your user PATH on Windows)".into(), false, &["cli-path", "cli-link"]);
    }
    if ctx.windows && has("usbip-win2") {
        add(&mut p, &mut covered, Action::WindowsDriver, "install the Windows virtual USB host controller driver (Windows asks for administrator rights)".into(), true, &["usbip-win2"]);
    }
    if ctx.linux && has("import") {
        covered.push("import");
    }
    if ctx.linux && has("usb-perms") {
        covered.push("usb-perms");
    }
    for c in checks.iter().filter(|c| is_bad(c)) {
        let id = c["id"].as_str().unwrap_or("");
        if covered.contains(&id) {
            continue;
        }
        p.manual.push(Manual { id: id.into(), title: c["title"].as_str().unwrap_or(id).into(), how: c["fix"].as_str().unwrap_or(c["detail"].as_str().unwrap_or("")).into() });
    }
    p
}

/// What happened to one action.
#[derive(Debug)]
pub struct Outcome {
    pub what: String,
    pub ok: bool,
    pub notes: Vec<String>,
}

fn out(what: &str, r: Result<Vec<String>>) -> Outcome {
    match r {
        Ok(notes) => Outcome { what: what.into(), ok: true, notes },
        Err(e) => Outcome { what: what.into(), ok: false, notes: vec![format!("{e:#}")] },
    }
}

/// Do the plan. Administrator steps run first, together, in one elevated run; nothing else is attempted when that is refused.
pub async fn apply(p: &Plan, ctx: &Ctx, user: Option<&str>) -> Vec<Outcome> {
    let mut done = vec![];
    let mut root_steps = vec![];
    for it in &p.items {
        match it.action {
            Action::LoadModule => root_steps.push(Step::LoadModule),
            Action::Usbmuxd => root_steps.push(Step::Usbmuxd),
            Action::DaemonAsRoot if ctx.service => root_steps.push(Step::ServiceRestart),
            Action::DaemonAsRoot => {
                if ctx.daemon.is_some() {
                    root_steps.push(Step::StopDaemon);
                }
                root_steps.push(Step::StartDaemon);
            }
            _ => {}
        }
    }
    if !root_steps.is_empty() {
        let r = run_steps(&root_steps, user).await;
        let failed = r.is_err();
        done.push(out("the steps that need administrator rights", r));
        if failed {
            return done;
        }
    }
    let opts = StartOpts { user: false, wait: 30 };
    for it in &p.items {
        let r = match it.action {
            Action::StartDaemon => start_inner(&opts).await.map(|(st, mut l, _)| {
                l.push(format!("running as process {}", st["pid"].as_u64().unwrap_or(0)));
                l
            }),
            Action::RestartDaemon => restart_inner(&opts).await.map(|(st, mut l)| {
                l.push(format!("running {} as process {}", st["version"].as_str().unwrap_or(""), st["pid"].as_u64().unwrap_or(0)));
                l
            }),
            Action::SelfInstall => crate::selfinstall::self_install(true, false, false, true, false).map(|_| vec!["done".to_string()]),
            Action::WindowsDriver => crate::driver_cli::driver_cmd(crate::args::DriverCmd::Install { elevate: true }, false).map(|_| vec!["done".to_string()]),
            _ => continue,
        };
        done.push(out(&it.what, r));
    }
    done
}

fn ask(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("this changes the system: run it again with --yes (or in a terminal to be asked)");
    }
    eprint!("{question} [Y/n] ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(!matches!(line.trim().to_lowercase().as_str(), "n" | "no"))
}

async fn checks_now() -> Result<(Vec<Value>, Option<Value>)> {
    let mut b = Backend::open(false).await.map_err(|e| anyhow::anyhow!("{}", e.message))?;
    let mut v = crate::cli::call(&mut b, "doctor", json!({})).await?;
    crate::cli::add_version_check(&mut b, &mut v).await;
    let st = if b.has_daemon() { crate::cli::call(&mut b, "status", json!({})).await.ok() } else { None };
    Ok((v.as_array().cloned().unwrap_or_default(), st))
}

fn print_manual(m: &[Manual]) {
    if m.is_empty() {
        return;
    }
    println!("\n{}", bold("Only you can do these:"));
    for x in m {
        println!("  {} {}", yellow("!"), x.title);
        println!("      {}", x.how);
    }
}

/// `periwire doctor --fix`
pub async fn doctor_fix(yes: bool, dry_run: bool, json_out: bool) -> Result<i32> {
    let (checks, st) = checks_now().await?;
    let ctx = Ctx::detect(st.as_ref());
    let p = plan(&checks, &ctx);
    let user = super::current_user();
    if json_out && !dry_run && !yes {
        bail!("this changes the system: add --yes (or --dry-run to see what it would do)");
    }
    if p.items.is_empty() {
        if json_out {
            println!("{}", json!({"plan": [], "done": [], "manual": p.manual.iter().map(|m| json!({"id": m.id, "title": m.title, "how": m.how})).collect::<Vec<_>>()}));
        } else {
            println!("{}", green("nothing needs fixing that this can fix."));
            print_manual(&p.manual);
        }
        return Ok(if p.manual.is_empty() { 0 } else { 4 });
    }
    if !json_out {
        println!("{}", bold("This will:"));
        for it in &p.items {
            println!("  {} {}{}", cyan("•"), it.what, if it.root { dim("  (needs administrator rights)") } else { String::new() });
        }
    }
    if dry_run {
        if json_out {
            println!(
                "{}",
                json!({"plan": p.items.iter().map(|i| json!({"what": i.what, "admin": i.root})).collect::<Vec<_>>(), "manual": p.manual.iter().map(|m| json!({"id": m.id, "title": m.title, "how": m.how})).collect::<Vec<_>>()})
            );
        } else {
            print_manual(&p.manual);
        }
        return Ok(0);
    }
    if !yes && !ask("Go ahead?")? {
        bail!("cancelled; nothing was changed");
    }
    let done = apply(&p, &ctx, user.as_deref()).await;
    let (after, _) = checks_now().await?;
    let left = plan(&after, &Ctx::detect(None));
    // The command is set up in new terminals: this process's PATH cannot change, so the check stays red until one is opened.
    let linked = done.iter().any(|o| o.ok && o.what.contains("`periwire` command"));
    let bad = after.iter().filter(|c| is_bad(c) && !(linked && matches!(c["id"].as_str(), Some("cli-path" | "cli-link")))).count();
    let fails = after.iter().filter(|c| c["status"] == "fail").count();
    if json_out {
        println!(
            "{}",
            json!({
                "done": done.iter().map(|o| json!({"what": o.what, "ok": o.ok, "notes": o.notes})).collect::<Vec<_>>(),
                "remaining": after.iter().filter(|c| is_bad(c)).collect::<Vec<_>>(),
                "manual": left.manual.iter().map(|m| json!({"id": m.id, "title": m.title, "how": m.how})).collect::<Vec<_>>(),
            })
        );
    } else {
        println!();
        for o in &done {
            println!("{} {}", if o.ok { green("✔") } else { red("✘") }, o.what);
            o.notes.iter().for_each(|n| println!("    {}", dim(n)));
        }
        print_manual(&left.manual);
        if linked {
            println!("\nOpen a new terminal so that `periwire` is found there.");
        }
        println!(
            "\n{}",
            if bad == 0 {
                green("all good now")
            } else if fails > 0 {
                red(&format!("{bad} thing(s) still need attention"))
            } else {
                yellow(&format!("{bad} warning(s) left"))
            }
        );
    }
    Ok(if done.iter().any(|o| !o.ok) || fails > 0 { 4 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chk(id: &str, status: &str) -> Value {
        json!({"id": id, "title": id, "status": status, "detail": "d", "fix": "do it by hand"})
    }
    fn linux(daemon: Option<(u64, bool)>) -> Ctx {
        Ctx { linux: true, windows: false, vhci_loaded: false, service: false, daemon }
    }
    fn actions(p: &Plan) -> Vec<Action> {
        p.items.iter().map(|i| i.action).collect()
    }

    #[test]
    fn a_fresh_linux_install_gets_the_module_and_a_root_daemon_and_the_command() {
        // the doctor output a user pasted: no daemon, not root, no module loaded, no command on the PATH, nobody trusted
        let checks = vec![chk("usb-perms", "warn"), chk("cli-path", "warn"), chk("import", "warn"), chk("daemon", "warn"), chk("trust", "warn")];
        let p = plan(&checks, &linux(None));
        assert_eq!(actions(&p), vec![Action::LoadModule, Action::DaemonAsRoot, Action::SelfInstall]);
        assert!(p.items[0].root && p.items[1].root && !p.items[2].root);
        assert_eq!(p.manual.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["trust"], "trusting a computer is a decision for a person");
    }

    #[test]
    fn an_out_of_date_daemon_is_restarted_and_a_root_one_may_need_the_password_to_be() {
        let p = plan(&[chk("daemon-version", "warn")], &linux(Some((10, true))));
        assert_eq!(actions(&p), vec![Action::RestartDaemon]);
        assert!(p.items[0].root, "a root daemon from before `restart` existed is restarted through administrator rights");
        let p = plan(&[chk("daemon-version", "warn")], &linux(Some((10, false))));
        assert!(!p.items[0].root, "a user's own daemon never needs them");
    }

    #[test]
    fn a_daemon_without_root_is_restarted_as_root_for_importing() {
        let p = plan(&[chk("import", "warn"), chk("usb-perms", "warn"), chk("daemon-version", "warn")], &Ctx { vhci_loaded: true, ..linux(Some((10, false))) });
        assert_eq!(actions(&p), vec![Action::DaemonAsRoot], "one restart covers all three");
        assert!(p.manual.is_empty());
    }

    #[test]
    fn a_service_is_restarted_as_a_service() {
        let p = plan(&[chk("import", "warn")], &Ctx { service: true, vhci_loaded: true, ..linux(Some((10, false))) });
        assert!(p.items[0].what.contains("service"));
    }

    #[test]
    fn what_cannot_be_fixed_by_a_program_is_left_to_the_person() {
        let checks = vec![chk("conflict:vhusbd", "warn"), chk("export", "fail"), chk("trust", "warn"), chk("libusb", "ok")];
        let p = plan(&checks, &linux(Some((10, true))));
        assert!(p.items.is_empty());
        assert_eq!(p.manual.len(), 3);
        assert_eq!(p.manual[0].how, "do it by hand");
    }

    #[test]
    fn on_other_systems_a_missing_importer_is_not_something_to_fix_here() {
        let mac = Ctx { linux: false, windows: false, vhci_loaded: false, service: false, daemon: Some((5, false)) };
        let p = plan(&[chk("import", "warn"), chk("daemon", "ok")], &mac);
        assert!(p.items.is_empty());
        assert_eq!(p.manual[0].id, "import", "the entitlement is Apple's to give");
        let win = Ctx { windows: true, ..Default::default() };
        let p = plan(&[chk("usbip-win2", "warn"), chk("daemon", "warn")], &win);
        assert_eq!(actions(&p), vec![Action::StartDaemon, Action::WindowsDriver]);
    }

    #[test]
    fn only_checks_with_a_fix_are_marked_automatic() {
        assert!(auto("daemon") && auto("cli-path") && auto("daemon-version"));
        assert!(!auto("trust") && !auto("export") && !auto("conflict:vhusbd"));
    }
}
