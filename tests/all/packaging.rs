use std::fs;
use std::path::Path;

/// The value after `prefix` and before `suffix` on the first line that has both.
fn version_in(file: &str, prefix: &str, suffix: &str) -> Option<String> {
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file))
        .expect("read the packaging file");
    text.split('\n').find_map(|line| {
        let value = line.strip_prefix(prefix)?.strip_suffix(suffix)?;
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[test]
fn the_program_the_packages_and_the_kernel_module_share_one_version() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        version_in("packaging/PKGBUILD", "pkgver=", "").as_deref(),
        Some(version)
    );
    assert_eq!(
        version_in("module/dkms.conf", "PACKAGE_VERSION=\"", "\"").as_deref(),
        Some(version)
    );
}
