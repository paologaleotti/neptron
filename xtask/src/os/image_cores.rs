//! The core libraries that an image holds, read from the data of its build:
//! the defconfig of the target turns on core packages, and the make file of
//! each package installs its libraries in [`CORE_DIR`](super::trace::CORE_DIR).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{Arch, OsError, defconfig};

/// The file names of the core libraries in the image of `arch`, from its
/// defconfig in `os/configs` and the core packages in `os/package` of the
/// checkout at `root`.
pub fn read(root: &Path, arch: Arch) -> Result<BTreeSet<String>, OsError> {
    let path = root.join("os").join("configs").join(arch.defconfig());
    let options = defconfig::parse(&read_text(&path)?);
    let dir = root.join("os").join("package");
    let entries = std::fs::read_dir(&dir).map_err(|source| OsError::Io {
        path: dir.clone(),
        source,
    })?;
    let mut packages = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| OsError::Io {
            path: dir.clone(),
            source,
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PACKAGE_PREFIX) && enabled(&options, &name) {
            let mk = read_text(&entry.path().join(format!("{name}.mk")))?;
            packages.push((name, mk));
        }
    }
    libraries(&options, &packages)
}

/// The libraries that the core packages of `packages` (name and make file)
/// install, for each package that `options` turns on. A package that is on
/// and installs no library is an error: the image would hold no core for it.
pub fn libraries(
    options: &BTreeMap<String, String>,
    packages: &[(String, String)],
) -> Result<BTreeSet<String>, OsError> {
    let mut out = BTreeSet::new();
    for (name, mk) in packages.iter().filter(|(n, _)| enabled(options, n)) {
        let found = installed(mk);
        if found.is_empty() {
            return Err(OsError::Usage(format!(
                "the core package {name} installs no library in {}",
                super::trace::CORE_DIR
            )));
        }
        out.extend(found);
    }
    Ok(out)
}

const PACKAGE_PREFIX: &str = "libretro-";

/// The package `name` is on: `BR2_PACKAGE_<NAME>=y`, with the name in upper
/// case and `-` as `_`, as Buildroot names the option.
fn enabled(options: &BTreeMap<String, String>, name: &str) -> bool {
    let option = format!(
        "BR2_PACKAGE_{}",
        name.to_ascii_uppercase().replace('-', "_")
    );
    options.get(&option).is_some_and(|v| v == "y")
}

/// The file names that a make file installs in the core directory of the
/// target: each word `$(TARGET_DIR)/usr/lib/libretro/<file>.so`.
fn installed(mk: &str) -> Vec<String> {
    let prefix = format!("$(TARGET_DIR){}/", super::trace::CORE_DIR);
    mk.split_whitespace()
        .filter_map(|word| word.strip_prefix(&prefix))
        .filter(|file| file.ends_with(".so") && !file.contains('/'))
        .map(str::to_owned)
        .collect()
}

fn read_text(path: &Path) -> Result<String, OsError> {
    std::fs::read_to_string(path).map_err(|source| OsError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
    }

    fn package(name: &str, mk: &str) -> (String, String) {
        (name.to_owned(), mk.to_owned())
    }

    #[test]
    fn only_the_packages_that_are_on_give_libraries() {
        let options =
            defconfig::parse("BR2_PACKAGE_LIBRETRO_A_B=y\n# BR2_PACKAGE_LIBRETRO_C is not set\n");
        let packages = [
            package(
                "libretro-a-b",
                "\t$(INSTALL) -D -m 0755 $(@D)/a_libretro.so \\\n\
                 \t\t$(TARGET_DIR)/usr/lib/libretro/a_libretro.so\n",
            ),
            package(
                "libretro-c",
                "$(INSTALL) x $(TARGET_DIR)/usr/lib/libretro/c_libretro.so\n",
            ),
            package(
                "libretro-d",
                "$(INSTALL) x $(TARGET_DIR)/usr/lib/libretro/d_libretro.so\n",
            ),
        ];
        let libs = libraries(&options, &packages).unwrap();
        assert_eq!(libs.into_iter().collect::<Vec<_>>(), ["a_libretro.so"]);
    }

    #[test]
    fn a_package_that_is_on_and_installs_no_core_is_an_error() {
        let options = defconfig::parse("BR2_PACKAGE_LIBRETRO_E=y\n");
        let packages = [package(
            "libretro-e",
            "$(INSTALL) x $(TARGET_DIR)/usr/lib/e.so $(TARGET_DIR)/usr/lib/libretro/sub/e.so\n",
        )];
        let err = libraries(&options, &packages).unwrap_err().to_string();
        assert!(err.contains("libretro-e installs no library"), "{err}");
    }

    #[test]
    fn the_pc_image_has_beetle_psx_hw_and_not_pcsx_rearmed() {
        let pc = read(root(), Arch::X86_64).unwrap();
        assert!(pc.contains("mednafen_psx_hw_libretro.so"), "{pc:?}");
        assert!(!pc.contains("pcsx_rearmed_libretro.so"), "{pc:?}");
        let qemu = read(root(), Arch::Aarch64).unwrap();
        assert!(qemu.contains("mednafen_psx_hw_libretro.so"), "{qemu:?}");
        assert!(qemu.contains("pcsx_rearmed_libretro.so"), "{qemu:?}");
    }

    #[test]
    fn every_case_core_is_in_one_image_at_least() {
        let all: BTreeSet<String> = [Arch::X86_64, Arch::Aarch64]
            .into_iter()
            .flat_map(|arch| read(root(), arch).unwrap())
            .collect();
        for case in super::super::trace::CASES {
            assert!(all.contains(case.library), "{}", case.name);
        }
    }
}
