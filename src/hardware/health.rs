use super::battery::Battery;
use super::disk::Disk;

/// What needs attention. Empty means healthy.
pub type Problems = Vec<String>;

pub fn battery_problems(_battery: &Battery) -> Problems {
    todo!()
}

pub fn disk_problems(_disk: &Disk) -> Problems {
    todo!()
}
