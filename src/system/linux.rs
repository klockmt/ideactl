use super::ports::Ports;

/// The real machine. `variable` looks a name up in the environment.
pub fn linux_ports(_variable: impl Fn(&str) -> Option<String>) -> Ports {
    todo!("port of linux.ts")
}
