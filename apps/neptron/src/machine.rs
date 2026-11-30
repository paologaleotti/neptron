//! The machine class of the run, for the defaults of the core files (ADR
//! 0025): from the GPU that `neptron-platform` detects. Pure code, but for
//! [`detect`].

use std::path::Path;

use neptron_library::MachineClass;
use neptron_platform::Platform;

/// The device tree compatible string of the GPU of the Raspberry Pi 3 and
/// the Zero 2 W.
const PI3_GPU: &str = "brcm,bcm2835-vc4";
/// The compatible string of the GPU of the Raspberry Pi 4.
const PI4_GPU: &str = "brcm,bcm2711-vc5";
/// The compatible string of the GPU of the Raspberry Pi 5.
const PI5_GPU: &str = "brcm,bcm2712-vc6";
/// The drivers of the RP1 outputs, which only a Raspberry Pi 5 has.
const PI5_DRIVERS: [&str; 2] = ["drm-rp1-dpi", "drm-rp1-vec"];

/// The class of the machine of `platform`. `arm` is true on an ARM build,
/// whose machine is a Raspberry Pi: with no known GPU it is the slowest,
/// the Pi 3. Every other build is a PC.
pub fn machine_class(platform: &Platform, arm: bool) -> MachineClass {
    let compatible = |name: &str| {
        platform
            .gpus
            .iter()
            .any(|gpu| gpu.of_compatible.iter().any(|c| c == name))
    };
    let pi5_driver = platform.gpus.iter().any(|gpu| {
        gpu.driver
            .as_deref()
            .is_some_and(|d| PI5_DRIVERS.contains(&d))
    });
    if compatible(PI5_GPU) || pi5_driver {
        MachineClass::Pi5
    } else if compatible(PI4_GPU) {
        MachineClass::Pi4
    } else if compatible(PI3_GPU) || arm {
        MachineClass::Pi3
    } else {
        MachineClass::Pc
    }
}

/// The class of the machine of this build, from the GPUs below `sysfs`. A
/// folder that cannot be read counts as no GPU.
pub fn detect(sysfs: &Path) -> MachineClass {
    let arm = cfg!(any(target_arch = "aarch64", target_arch = "arm"));
    let platform = neptron_platform::detect(sysfs).unwrap_or_default();
    machine_class(&platform, arm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use neptron_platform::Gpu;

    fn gpu(driver: &str, compatible: &[&str]) -> Gpu {
        Gpu {
            card: "card0".to_owned(),
            driver: Some(driver.to_owned()),
            pci_id: None,
            of_compatible: compatible.iter().map(|c| (*c).to_owned()).collect(),
        }
    }

    fn platform(gpus: Vec<Gpu>) -> Platform {
        Platform {
            gpus,
            connectors: Vec::new(),
        }
    }

    #[test]
    fn a_raspberry_pi_is_known_by_its_gpu() {
        let cases = [
            (gpu("vc4-drm", &["brcm,bcm2835-vc4"]), MachineClass::Pi3),
            (gpu("vc4-drm", &["brcm,bcm2711-vc5"]), MachineClass::Pi4),
            (gpu("vc4-drm", &["brcm,bcm2712-vc6"]), MachineClass::Pi5),
            (
                gpu("drm-rp1-vec", &["raspberrypi,rp1vec"]),
                MachineClass::Pi5,
            ),
        ];
        for (gpu, class) in cases {
            assert_eq!(machine_class(&platform(vec![gpu.clone()]), true), class);
            assert_eq!(
                machine_class(&platform(vec![gpu.clone()]), false),
                class,
                "the GPU decides on any build"
            );
        }
    }

    #[test]
    fn an_unknown_machine_is_a_pc_or_on_arm_the_slowest_pi() {
        let intel = platform(vec![gpu("i915", &[])]);
        assert_eq!(machine_class(&intel, false), MachineClass::Pc);
        assert_eq!(
            machine_class(&platform(Vec::new()), false),
            MachineClass::Pc
        );
        assert_eq!(
            machine_class(&platform(Vec::new()), true),
            MachineClass::Pi3
        );
    }
}
