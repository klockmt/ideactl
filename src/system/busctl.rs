use super::ports::{CommandRunner, Reading};
use serde_json::{Map, Value};

/// One D-Bus object and the interface to talk to.
#[derive(Clone, Copy)]
pub struct BusTarget<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

/// Builds the busctl command for a method call. `args` starts with the signature, as in busctl.
pub fn bus_command<'a>(target: BusTarget<'a>, method: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let BusTarget {
        service,
        path,
        interface,
    } = target;
    let call = [
        "busctl",
        "--system",
        "--json=short",
        "call",
        service,
        path,
        interface,
        method,
    ];
    [&call, args].concat()
}

/// Calls a method and returns its first result.
///
/// ```ignore
/// call_bus(commands, TUNED, "active_profile", &[])? // "Balanced"
/// ```
pub fn call_bus(
    commands: &dyn CommandRunner,
    target: BusTarget,
    method: &str,
    args: &[&str],
) -> Reading<Value> {
    let result = commands.run(&bus_command(target, method, args));
    if result.code != 0 {
        return Err(format!(
            "{} {method}: {}",
            target.service,
            result.stderr.trim()
        ));
    }
    first_result(&result.stdout)
}

pub fn read_bus_properties(
    commands: &dyn CommandRunner,
    target: BusTarget,
) -> Reading<BusProperties> {
    let properties = BusTarget {
        interface: "org.freedesktop.DBus.Properties",
        ..target
    };
    let reply = call_bus(commands, properties, "GetAll", &["s", target.interface])?;
    BusProperties::from_variants(&reply)
}

pub fn first_result(json: &str) -> Reading<Value> {
    let reply: Value = serde_json::from_str(json).map_err(|error| format!("busctl: {error}"))?;
    match reply.get("data").and_then(Value::as_array) {
        Some(results) => Ok(results.first().cloned().unwrap_or(Value::Null)),
        None => Err(format!("busctl reply without a data list: {json}")),
    }
}

/// D-Bus properties by name, already out of their variant wrappers.
#[derive(Debug)]
pub struct BusProperties(Map<String, Value>);

impl BusProperties {
    /// Takes `{ Name: { type, data } }`.
    pub fn from_variants(dictionary: &Value) -> Reading<Self> {
        let Value::Object(entries) = dictionary else {
            return Err(format!("expected a D-Bus dictionary, got {dictionary}"));
        };
        let unwrapped = |(name, variant): (&String, &Value)| {
            (name.clone(), variant.get("data").unwrap_or(variant).clone())
        };
        Ok(Self(entries.iter().map(unwrapped).collect()))
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub fn number(&self, name: &str) -> Reading<f64> {
        let value = self.get(name).unwrap_or(&Value::Null);
        value
            .as_f64()
            .ok_or_else(|| format!("{name}: expected a number, got {value}"))
    }
}

pub fn texts_from(value: &Value) -> Reading<Vec<String>> {
    let texts = value.as_array().and_then(|items| {
        items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    });
    texts.ok_or_else(|| format!("expected a list of texts, got {value}"))
}
