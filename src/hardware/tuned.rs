use crate::system::ports::{CommandRunner, FileStore, Ports, Reading};

/// Read from the file, not D-Bus: it is asked every second and also follows other programs.
pub fn read_active_profile(_files: &dyn FileStore) -> Option<String> {
    todo!()
}

/// The tuned-next profiles when they are installed, otherwise everything TuneD has.
pub fn list_profiles(_commands: &dyn CommandRunner) -> Reading<Vec<String>> {
    todo!()
}

/// Switches through TuneD and nothing else: a direct write to platform_profile would leave
/// ryzen-klock with the wrong power limits.
pub fn switch_profile(_ports: &Ports, _profile: &str) -> Reading<String> {
    todo!()
}
