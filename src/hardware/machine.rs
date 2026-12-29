use crate::system::ports::FileStore;

const DMI: &str = "/sys/class/dmi/id";

/// The only machine type this program was tested on: IdeaPad Slim 3 15ARP10.
pub const TESTED_PRODUCT: &str = "83MM";

#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub product: String,
    pub model: String,
    pub bios_version: String,
    pub bios_date: String,
}

pub fn read_machine(files: &dyn FileStore) -> Machine {
    let read = |name: &str| {
        files
            .read_text(&format!("{DMI}/{name}"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    Machine {
        product: read("product_name"),
        model: read("product_version"),
        bios_version: read("bios_version"),
        bios_date: read("bios_date"),
    }
}
