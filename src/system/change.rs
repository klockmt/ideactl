use super::ports::{Ports, Reading};

/// Runs a command that changes the system and returns the message to show.
/// With DRY_RUN=1 it only tells what it would run.
///
/// ```ignore
/// apply_change(ports, &["busctl", …], "Profile set to Balanced")
/// ```
pub fn apply_change(ports: &Ports, argv: &[&str], success: &str) -> Reading<String> {
    apply_checked_change(ports, argv, success, |_| Ok(()))
}

/// Also fails when the command ended well but `verify` finds a refusal in its output.
pub fn apply_checked_change(
    ports: &Ports,
    argv: &[&str],
    success: &str,
    verify: impl Fn(&str) -> Reading<()>,
) -> Reading<String> {
    if ports.dry_run {
        return Ok(format!("DRY_RUN: would run {}", argv.join(" ")));
    }
    let result = ports.commands.run(argv);
    if result.code != 0 {
        let reason = result.stderr.trim();
        let unknown = || format!("{} failed", argv[0]);
        return Err(if reason.is_empty() {
            unknown()
        } else {
            reason.to_owned()
        });
    }
    verify(&result.stdout)?;
    Ok(success.to_owned())
}
