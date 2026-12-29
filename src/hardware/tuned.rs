use crate::system::busctl::{BusTarget, bus_command, call_bus, first_result, texts_from};
use crate::system::change::apply_checked_change;
use crate::system::ports::{CommandRunner, FileStore, Ports, Reading};
use serde_json::Value;

const TUNED: BusTarget<'static> = BusTarget {
    service: "com.redhat.tuned",
    path: "/Tuned",
    interface: "com.redhat.tuned.control",
};

const ACTIVE_PROFILE: &str = "/etc/tuned/active_profile";

/// The profiles of tuned-next. TuneD brings some 40 more, nearly all for servers.
const LAPTOP_PROFILES: [&str; 4] = ["Ultra-Saver", "Balanced", "Gaming-mode", "Kernel-comp"];

/// Read from the file, not D-Bus: it is asked every second and also follows other programs.
pub fn read_active_profile(files: &dyn FileStore) -> Option<String> {
    let text = files.read_text(ACTIVE_PROFILE)?;
    let name = text.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The tuned-next profiles when they are installed, otherwise everything TuneD has.
pub fn list_profiles(commands: &dyn CommandRunner) -> Reading<Vec<String>> {
    let installed = texts_from(&call_bus(commands, TUNED, "profiles", &[])?)?;
    let laptop: Vec<String> = LAPTOP_PROFILES
        .into_iter()
        .filter(|name| installed.iter().any(|item| item == name))
        .map(str::to_owned)
        .collect();
    Ok(if laptop.is_empty() { installed } else { laptop })
}

/// Switches through TuneD and nothing else: a direct write to platform_profile would leave
/// ryzen-klock with the wrong power limits.
pub fn switch_profile(ports: &Ports, profile: &str) -> Reading<String> {
    let command = bus_command(TUNED, "switch_profile", &["s", profile]);
    apply_checked_change(
        ports,
        &command,
        &format!("Profile set to {profile}"),
        ensure_accepted,
    )
}

/// TuneD answers a refused switch with a normal reply: `[false, "reason"]`.
fn ensure_accepted(stdout: &str) -> Reading<()> {
    let reply = first_result(stdout)?;
    if reply.get(0) == Some(&Value::Bool(true)) {
        return Ok(());
    }
    let reason = reply.get(1).and_then(Value::as_str).unwrap_or(stdout);
    Err(format!("TuneD refused the profile: {reason}"))
}
