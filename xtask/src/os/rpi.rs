//! Tests that pin the Raspberry Pi image: the defconfig and its development
//! fragment, the kernel pin and its fragments, the checks of the kernel,
//! `config.txt` and `cmdline.txt`, the SD card layout, and the licence
//! notes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::Board;
use super::defconfig::parse;

mod board_forms;

fn os_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../os")
}

fn read(rel: &str) -> String {
    let path = os_dir().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn defconfig() -> BTreeMap<String, String> {
    parse(&read(&format!("configs/{}", Board::RpiArm64.defconfig())))
}

fn dev_fragment() -> BTreeMap<String, String> {
    parse(&read(&format!(
        "configs/{}",
        Board::RpiArm64.dev_fragment().unwrap()
    )))
}

/// The pinned commit of the Raspberry Pi fork, from the tarball location.
fn kernel_commit() -> String {
    let location = &defconfig()["BR2_LINUX_KERNEL_CUSTOM_TARBALL_LOCATION"];
    let commit = location
        .strip_prefix("$(call github,raspberrypi,linux,")
        .and_then(|rest| rest.split_once(')'))
        .map(|(commit, _)| commit.to_owned())
        .unwrap_or_else(|| panic!("{location} is not a commit of raspberrypi/linux"));
    assert_eq!(
        location,
        &format!("$(call github,raspberrypi,linux,{commit})/linux-{commit}.tar.gz")
    );
    commit
}

/// A folder that is removed when the test ends, also when it fails.
struct TempDir(PathBuf);

impl TempDir {
    fn create(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("xtask-rpi-{name}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // A folder left in the system temp folder does no harm.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_sh(script: &Path, args: &[&Path]) -> Output {
    Command::new("sh").arg(script).args(args).output().unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_pi_image_makes_the_os_decisions_of_the_pc_image() {
    let pi = defconfig();
    let pc = parse(&read(&format!("configs/{}", Board::Pc.defconfig())));
    for name in [
        "BR2_TOOLCHAIN_BUILDROOT_GLIBC",
        "BR2_TOOLCHAIN_BUILDROOT_CXX",
        "BR2_KERNEL_HEADERS_AS_KERNEL",
        "BR2_PACKAGE_HOST_LINUX_HEADERS_CUSTOM_6_18",
        "BR2_INIT_BUSYBOX",
        "BR2_ROOTFS_DEVICE_CREATION_DYNAMIC_MDEV",
        "BR2_DOWNLOAD_FORCE_CHECK_HASHES",
        "BR2_TARGET_GENERIC_GETTY",
        "BR2_TARGET_GENERIC_REMOUNT_ROOTFS_RW",
        "BR2_TARGET_ROOTFS_EROFS",
        "BR2_ROOTFS_USERS_TABLES",
        "BR2_ROOTFS_POST_FAKEROOT_SCRIPT",
        "BR2_PACKAGE_BUSYBOX_CONFIG_FRAGMENT_FILES",
        "BR2_PACKAGE_E2FSPROGS",
        "BR2_PACKAGE_EXFATPROGS",
        "BR2_PACKAGE_UTIL_LINUX_BINARIES",
        "BR2_PACKAGE_UTIL_LINUX_PARTX",
        "BR2_PACKAGE_SDL3_KMSDRM",
        "BR2_PACKAGE_SDL3_OPENGLES",
        "BR2_PACKAGE_MESA3D_OPENGL_EGL",
        "BR2_PACKAGE_MESA3D_OPENGL_ES",
        "BR2_PACKAGE_ALSA_UTILS_AMIXER",
        "BR2_PACKAGE_LIBRETRO_FCEUMM",
        "BR2_PACKAGE_LIBRETRO_SNES9X",
        "BR2_PACKAGE_LIBRETRO_GENESIS_PLUS_GX",
        "BR2_PACKAGE_LIBRETRO_FBNEO",
        "BR2_PACKAGE_NEPTRON",
        "BR2_PACKAGE_NEPTRON_LAUNCH",
        "BR2_PACKAGE_NEPTRONCTL",
        "BR2_PACKAGE_KSMBD_TOOLS",
        "BR2_PACKAGE_MDNSD",
    ] {
        assert!(pi.contains_key(name), "{name} missing in the Pi defconfig");
        assert_eq!(pi.get(name), pc.get(name), "{name} differs from the PC");
    }
    assert_eq!(pi["BR2_aarch64"], "y");
    assert_eq!(pi["BR2_cortex_a53"], "y");
    // PlayStation runs on PCSX ReARMed on a Pi and on Beetle PSX HW on the
    // PC (OP-118).
    assert_eq!(pi["BR2_PACKAGE_LIBRETRO_PCSX_REARMED"], "y");
    assert!(!pi.contains_key("BR2_PACKAGE_LIBRETRO_BEETLE_PSX_HW"));
    assert!(!pc.contains_key("BR2_PACKAGE_LIBRETRO_PCSX_REARMED"));
    assert_eq!(pc["BR2_PACKAGE_LIBRETRO_BEETLE_PSX_HW"], "y");
    // The common post-build step (the network share files) runs first.
    assert!(
        pi["BR2_ROOTFS_POST_BUILD_SCRIPT"].starts_with(
            "$(BR2_EXTERNAL_NEPTRON_PATH)/board/common/post-build.sh \
             $(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/post-build.sh"
        ),
        "{}",
        pi["BR2_ROOTFS_POST_BUILD_SCRIPT"]
    );
    assert_eq!(
        pi["BR2_ROOTFS_POST_IMAGE_SCRIPT"],
        "$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/post-image.sh"
    );
    // The release image: no network login, no control commands, and no
    // test tool of the QEMU display.
    for absent in [
        "BR2_PACKAGE_DROPBEAR",
        "BR2_PACKAGE_NEPTRON_CONTROL",
        "BR2_PACKAGE_NEPTRON_VKMS_PROBE",
        "BR2_PACKAGE_NEPTRON_CAPTURE",
        "BR2_SYSTEM_DHCP",
        "BR2_PACKAGE_LINUX_FIRMWARE",
    ] {
        assert!(!pi.contains_key(absent), "{absent} is in the Pi defconfig");
    }
}

/// A power cut in a write of the boot partition can leave a temporary
/// file on the clusters of the file. Only a check of the boot partition
/// makes the removal of that leftover safe. Both images write the
/// partition, so both have fsck.fat.
#[test]
fn the_pi_image_checks_its_boot_partition_before_it_removes_a_leftover() {
    let pi = defconfig();
    let pc = parse(&read(&format!("configs/{}", Board::Pc.defconfig())));
    for image in [&pi, &pc] {
        assert_eq!(image["BR2_PACKAGE_DOSFSTOOLS"], "y");
        assert_eq!(image["BR2_PACKAGE_DOSFSTOOLS_FSCK_FAT"], "y");
    }
    let script = read("board/common/rootfs-overlay/etc/init.d/S07neptron-boot");
    let at = |text: &str| {
        script
            .find(text)
            .unwrap_or_else(|| panic!("the script has {text:?}"))
    };
    // Only a leftover starts a check, the repair runs with no mount, and
    // only a clean second check lets the removal run.
    let steps = [
        "mount -t vfat -o \"ro,$OPTIONS\" \"$boot\" \"$BOOT\"; then\n\tlog \"$boot does not mount at /boot; the settings stand\"",
        "[ -n \"$found\" ] || exit 0",
        "umount \"$BOOT\"",
        "fsck.fat -a \"$boot\"",
        "fsck.fat -n \"$boot\"",
        "does not mount at /boot after its check",
        "if [ \"$check\" -ne 0 ]; then",
        "mount -o \"remount,rw,$OPTIONS\" \"$BOOT\"",
        "rm -f \"$leftover\"",
    ];
    for pair in steps.windows(2) {
        assert!(
            at(pair[0]) < at(pair[1]),
            "{:?} before {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn mesa_gives_gles_on_vc4_and_v3d_without_llvm() {
    let pi = defconfig();
    assert_eq!(pi["BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_VC4"], "y");
    assert_eq!(pi["BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_V3D"], "y");
    assert_eq!(pi["BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_SOFTPIPE"], "y");
    for absent in [
        "BR2_PACKAGE_MESA3D_LLVM",
        "BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_LLVMPIPE",
        "BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_IRIS",
        "BR2_PACKAGE_MESA3D_VULKAN_DRIVER_BROADCOM",
    ] {
        assert!(!pi.contains_key(absent), "{absent}");
    }
}

#[test]
fn the_kernel_is_the_pi_fork_at_a_pinned_commit_with_its_hash() {
    let pi = defconfig();
    assert_eq!(pi["BR2_LINUX_KERNEL_CUSTOM_TARBALL"], "y");
    assert_eq!(pi["BR2_LINUX_KERNEL_DEFCONFIG"], "bcm2711");
    assert!(!pi.contains_key("BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE"));
    let commit = kernel_commit();
    assert!(
        commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "{commit}"
    );
    let tarball = format!("linux-{commit}.tar.gz");
    for pkg in ["linux", "linux-headers"] {
        let hashes = read(&format!("board/rpi/patches/{pkg}/{pkg}.hash"));
        assert!(hashes.contains("rpi-6.18.y"), "{pkg}: the branch is named");
        assert!(hashes.contains(&commit), "{pkg}: the commit is named");
        let pinned = hashes.lines().any(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == tarball
        });
        assert!(pinned, "{pkg}: no sha256 for {tarball}");
        for licence in [
            "COPYING",
            "LICENSES/preferred/GPL-2.0",
            "LICENSES/exceptions/Linux-syscall-note",
        ] {
            assert!(
                hashes.lines().any(|l| l.ends_with(&format!("  {licence}"))),
                "{pkg}: {licence}"
            );
        }
    }
    let notes = read("board/rpi/LICENCES.txt");
    assert!(notes.contains(&commit), "LICENCES.txt names the kernel");
}

#[test]
fn the_device_trees_and_overlays_come_from_the_kernel_not_the_firmware() {
    let pi = defconfig();
    assert_eq!(pi["BR2_LINUX_KERNEL_DTS_SUPPORT"], "y");
    assert_eq!(pi["BR2_LINUX_KERNEL_DTB_OVERLAY_SUPPORT"], "y");
    assert_eq!(
        pi["BR2_LINUX_KERNEL_INTREE_DTS_NAME"],
        "broadcom/bcm2710-rpi-3-b broadcom/bcm2710-rpi-3-b-plus broadcom/bcm2710-rpi-zero-2-w \
         broadcom/bcm2711-rpi-4-b broadcom/bcm2712-rpi-5-b broadcom/bcm2712d0-rpi-5-b \
         broadcom/bcm2712-d-rpi-5-b"
    );
    assert_eq!(
        pi["BR2_LINUX_KERNEL_INTREE_DTSO_NAMES"],
        "overlays/vc4-kms-v3d overlays/vc4-kms-v3d-pi4 overlays/vc4-kms-v3d-pi5 \
         overlays/disable-bt overlays/vc4-kms-dpi-generic overlays/audremap"
    );
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE"], "y");
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE_BOOTCODE_BIN"], "y");
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI"], "y");
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE_VARIANT_PI4"], "y");
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE_INSTALL_DTB_OVERLAYS"], "n");
    assert_eq!(pi["BR2_PACKAGE_RPI_FIRMWARE_CMDLINE_FILE"], "");
    assert!(!pi.contains_key("BR2_PACKAGE_RPI_FIRMWARE_CONFIG_FILE"));
    let post_image = read("board/rpi/post-image.sh");
    let genimage = read("board/rpi/genimage.cfg");
    for name in pi["BR2_LINUX_KERNEL_INTREE_DTS_NAME"].split_whitespace() {
        let dtb = name.rsplit('/').next().unwrap();
        assert!(post_image.contains(dtb), "post-image.sh misses {dtb}");
        assert!(
            genimage.contains(&format!("file {dtb}.dtb {{")),
            "genimage.cfg misses {dtb}"
        );
    }
    for file in ["start.elf", "fixup.dat", "start4.elf", "fixup4.dat"] {
        assert!(post_image.contains(file), "post-image.sh misses {file}");
        assert!(
            genimage.contains(&format!("file {file} {{")),
            "genimage.cfg misses {file}"
        );
    }
    assert!(post_image.contains(
        "for overlay in vc4-kms-v3d vc4-kms-v3d-pi4 vc4-kms-v3d-pi5 vc4-kms-dpi-generic audremap; do"
    ));
    assert!(post_image.contains("\"$part/overlays/$overlay.dtbo\""));
    assert!(post_image.contains("\"$part/overlays/disable-bt.dtbo\""));
    assert_eq!(pi["BR2_PACKAGE_HOST_DTC"], "y", "fdtoverlay and fdtget");
    assert!(
        post_image
            .contains("\"$board/check-device-trees.sh\" \"$part\" \"$HOST_DIR/bin\" || exit 1")
    );
    let check = read("board/rpi/check-device-trees.sh");
    for (tree, overlay) in [
        ("\"$tree\"", "vc4-kms-v3d composite"),
        ("bcm2711-rpi-4-b", "vc4-kms-v3d-pi4 -"),
        ("bcm2711-rpi-4-b", "vc4-kms-v3d-pi4 composite"),
        ("\"$tree\"", "vc4-kms-v3d-pi5 composite"),
    ] {
        assert!(
            check.contains(&format!("{tree} {overlay}")),
            "check-device-trees.sh misses {tree} {overlay}"
        );
    }
}

/// The pin overlay of the boards is NEPTRON source, built on the host with
/// its symbols, and the device tree check applies every board form of the
/// include fixtures of the frontend with dtmerge, in both orders.
#[test]
fn the_board_overlays_reach_the_boot_partition_and_each_board_form_is_checked() {
    let source = read("board/rpi/overlays/neptron-dpi-pins-overlay.dts");
    assert!(source.starts_with("// SPDX-License-Identifier: GPL-2.0-only\n"));
    for group in [
        "rgb666-gpio2 = <&dpi_pins>, \"pinctrl-0:0=\", <&dpi_18bit_gpio2>;",
        "rgb666-padhi-gpio2 = <&dpi_pins>, \"pinctrl-0:0=\", <&dpi_18bit_cpadhi_gpio2>;",
    ] {
        assert!(source.contains(group), "the overlay misses {group}");
    }
    assert!(!source.contains("gpio0>"), "no group drives GPIO 0 or 1");
    let post_image = read("board/rpi/post-image.sh");
    assert!(post_image.contains(
        "\"$HOST_DIR/bin/dtc\" -@ -q -I dts -O dtb -o \"$part/overlays/neptron-dpi-pins.dtbo\" \\\n\
         \t\"$board/overlays/neptron-dpi-pins-overlay.dts\""
    ));
    assert!(post_image.contains(
        "\"$board/check-board-forms.sh\" \"$part\" \"$HOST_DIR/bin\" \"$images\" \
         \"$images/merged-trees\" || exit 1"
    ));
    let check = read("board/rpi/check-board-forms.sh");
    assert!(
        check.contains("fixtures=${5:-$board/../../../apps/neptron/tests/fixtures}"),
        "the check reads the include fixtures of the frontend"
    );
}

/// dtmerge builds on the host from a pinned commit with a hash, and the
/// licence notes name that commit.
#[test]
fn dtmerge_is_a_pinned_host_tool_with_its_licence() {
    let pi = defconfig();
    assert_eq!(pi["BR2_PACKAGE_HOST_DTMERGE"], "y");
    assert!(
        read("Config.in")
            .contains("source \"$BR2_EXTERNAL_NEPTRON_PATH/package/dtmerge/Config.in.host\"")
    );
    assert!(read("package/dtmerge/Config.in.host").contains("select BR2_PACKAGE_HOST_DTC"));
    let mk = read("package/dtmerge/dtmerge.mk");
    let commit = mk
        .lines()
        .find_map(|l| l.strip_prefix("DTMERGE_VERSION = "))
        .expect("DTMERGE_VERSION");
    assert_eq!(commit.len(), 40, "a full commit id: {commit}");
    for line in [
        "DTMERGE_LICENSE = BSD-3-Clause",
        "DTMERGE_LICENSE_FILES = LICENCE",
        "HOST_DTMERGE_DEPENDENCIES = host-dtc",
        "$(eval $(host-generic-package))",
    ] {
        assert!(mk.contains(line), "dtmerge.mk misses {line}");
    }
    let hash = read("package/dtmerge/dtmerge.hash");
    assert!(hash.contains(&format!("  dtmerge-{commit}.tar.gz")));
    assert!(hash.contains("  LICENCE"));
    let notes = read("board/rpi/LICENCES.txt");
    assert!(
        notes.contains(commit),
        "LICENCES.txt names the dtmerge commit"
    );
    assert!(notes.contains("This image does not contain\nit."));
}

#[test]
fn each_kernel_fragment_holds_its_concern() {
    let pi = defconfig();
    let fragments = &pi["BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES"];
    for (file, option, value) in [
        ("system.config", "CONFIG_ARM64_4K_PAGES", "y"),
        ("system.config", "CONFIG_BCM2835_WDT", "y"),
        (
            "system.config",
            "CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE",
            "y",
        ),
        ("system.config", "CONFIG_CPU_FREQ_DEFAULT_GOV_ONDEMAND", "n"),
        ("system.config", "CONFIG_SENSORS_PWM_FAN", "y"),
        ("system.config", "CONFIG_OF_CONFIGFS", "n"),
        ("video.config", "CONFIG_DRM_VC4", "y"),
        ("video.config", "CONFIG_DRM_V3D", "y"),
        ("video.config", "CONFIG_DRM_RP1_VEC", "y"),
        ("video.config", "CONFIG_I2C_BCM2835", "y"),
        ("video.config", "CONFIG_I2C_BRCMSTB", "y"),
        ("video.config", "CONFIG_MEDIA_SUPPORT", "n"),
        ("video.config", "CONFIG_BACKLIGHT_CLASS_DEVICE", "y"),
        ("video.config", "CONFIG_DRM_PANEL_SIMPLE", "y"),
        ("video.config", "CONFIG_DRM_RP1_DPI", "y"),
        ("video.config", "CONFIG_RP1_PIO", "n"),
        ("video.config", "CONFIG_PWM_PIO_RP1", "n"),
        ("video.config", "CONFIG_WS2812_PIO_RP1", "n"),
        ("video.config", "CONFIG_SERIAL_RP1_PIO_UART", "n"),
        ("video.config", "CONFIG_DEBUG_FS", "y"),
        ("console.config", "CONFIG_EXPERT", "y"),
        ("console.config", "CONFIG_VT", "n"),
        ("input.config", "CONFIG_INPUT_EVDEV", "y"),
        ("input.config", "CONFIG_USB_HID", "y"),
        ("input.config", "CONFIG_INPUT_UINPUT", "y"),
        ("input.config", "CONFIG_KEYBOARD_GPIO", "y"),
        ("sound.config", "CONFIG_SND", "y"),
        ("sound.config", "CONFIG_SND_SOC", "y"),
        ("sound.config", "CONFIG_SND_BCM2835", "y"),
        ("sound.config", "CONFIG_SND_USB_AUDIO", "y"),
        ("storage.config", "CONFIG_MMC_BCM2835", "y"),
        ("storage.config", "CONFIG_EROFS_FS", "y"),
        ("storage.config", "CONFIG_EROFS_FS_ZIP", "y"),
        ("storage.config", "CONFIG_EXT4_FS", "y"),
        ("storage.config", "CONFIG_EXFAT_FS", "y"),
        ("storage.config", "CONFIG_VFAT_FS", "y"),
        ("network.config", "CONFIG_USB_NET_SMSC95XX", "y"),
        ("network.config", "CONFIG_USB_LAN78XX", "y"),
        ("network.config", "CONFIG_SMB_SERVER", "y"),
        ("network.config", "CONFIG_SMB_SERVER_KERBEROS5", "n"),
        ("network.config", "CONFIG_WLAN", "n"),
        ("network.config", "CONFIG_BT", "n"),
    ] {
        let rel = format!("board/rpi/{file}");
        assert!(
            fragments.contains(&format!("$(BR2_EXTERNAL_NEPTRON_PATH)/{rel}")),
            "{rel} is not in the defconfig"
        );
        assert_eq!(
            parse(&read(&rel)).get(option).map(String::as_str),
            Some(value),
            "{rel} {option}"
        );
    }
    // The kernel sets no mode of its own (the safety model, layer 8).
    let video = parse(&read("board/rpi/video.config"));
    for option in [
        "CONFIG_FB",
        "CONFIG_DRM_FBDEV_EMULATION",
        "CONFIG_FRAMEBUFFER_CONSOLE",
        "CONFIG_DRM_SIMPLEDRM",
        "CONFIG_SYSFB_SIMPLEFB",
        "CONFIG_DRM_PANIC",
        "CONFIG_DRM_CLIENT_LOG",
        "CONFIG_LOGO",
    ] {
        assert_eq!(video[option], "n", "{option}");
    }
    let pc_check = read("board/pc/check-kernel-config.sh");
    let pi_check = read("board/rpi/check-kernel-config.sh");
    let options = |text: &str| {
        text.lines()
            .skip_while(|l| !l.starts_with("OPTIONS="))
            .take_while(|l| !l.starts_with("SHARE_OFF="))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        options(&pi_check),
        options(&pc_check),
        "both kernels refuse the same mode options"
    );
    assert!(pi_check.contains("POWER_ON=\"BCM2835_WDT\""));
    assert!(pi_check.contains("BOARD_ON=\"KEYBOARD_GPIO SENSORS_PWM_FAN\""));
    assert!(
        pi_check.contains("DISPLAY_ON=\"DRM_VC4 DRM_V3D DRM_RP1_VEC I2C_BCM2835 I2C_BRCMSTB\"")
    );
    assert!(pi_check.contains("DPI_ON=\"DRM_PANEL_SIMPLE DRM_RP1_DPI DEBUG_FS\""));
    assert!(pi_check.contains("DPI_OFF=\"RP1_PIO\""));
    assert!(pi_check.contains("PIO_USERS_OFF=\"PWM_PIO_RP1 WS2812_PIO_RP1 SERIAL_RP1_PIO_UART\""));
    assert!(pi_check.contains("DPI_CMDLINE=\"force_csync default_bus_fmt\""));
    assert!(pi_check.contains(
        "ROOT_ON=\"MMC_BLOCK MMC_BCM2835 MMC_SDHCI_IPROC MMC_SDHCI_BRCMSTB EROFS_FS EROFS_FS_ZIP\""
    ));
}

/// Runs the kernel check of the Pi on a fake output: a Buildroot config
/// (`custom` gives the custom tarball line) and the `.config` of
/// `linux-custom` (no text for no file).
fn check_kernel_config(name: &str, custom: bool, config: Option<&str>) -> Output {
    check_kernel_config_with(name, custom, config, None)
}

/// Runs the kernel check of the Pi as [`check_kernel_config`] does, with
/// `cmdline` as the file of the kernel command line (none for the
/// cmdline.txt of the board).
fn check_kernel_config_with(
    name: &str,
    custom: bool,
    config: Option<&str>,
    cmdline: Option<&str>,
) -> Output {
    let dir = TempDir::create(&format!("kconfig-{name}"));
    let br2 = dir.0.join("br2.config");
    let line = if custom {
        "BR2_LINUX_KERNEL_CUSTOM_TARBALL=y\n"
    } else {
        "BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE=\"6.18.63\"\n"
    };
    std::fs::write(&br2, format!("BR2_aarch64=y\n{line}")).unwrap();
    let build = dir.0.join("build");
    std::fs::create_dir_all(build.join("linux-custom")).unwrap();
    if let Some(text) = config {
        std::fs::write(build.join("linux-custom/.config"), text).unwrap();
    }
    let script = os_dir().join("board/rpi/check-kernel-config.sh");
    match cmdline {
        Some(text) => {
            let file = dir.0.join("cmdline.txt");
            std::fs::write(&file, text).unwrap();
            run_sh(&script, &[&br2, &build, &file])
        }
        None => run_sh(&script, &[&br2, &build]),
    }
}

/// The display, DPI, card host, power button and fan options of the Pi 3,
/// 4 and 5.
const BOARD_CONFIG: &str = "CONFIG_DRM_VC4=y\nCONFIG_DRM_V3D=y\nCONFIG_DRM_RP1_VEC=y\n\
    CONFIG_DRM_PANEL_SIMPLE=y\nCONFIG_DRM_RP1_DPI=y\nCONFIG_DEBUG_FS=y\n\
    # CONFIG_RP1_PIO is not set\n\
    CONFIG_I2C_BCM2835=y\nCONFIG_I2C_BRCMSTB=y\nCONFIG_MMC_BCM2835=y\n\
    CONFIG_MMC_SDHCI_IPROC=y\nCONFIG_MMC_SDHCI_BRCMSTB=y\n\
    CONFIG_KEYBOARD_GPIO=y\nCONFIG_SENSORS_PWM_FAN=y\n";

/// The kernel options of the packet filter of the network share.
const FILTER_CONFIG: &str = "CONFIG_NETFILTER=y\nCONFIG_NETFILTER_XTABLES=y\n\
    CONFIG_NETFILTER_XTABLES_LEGACY=y\nCONFIG_IP_NF_IPTABLES=y\n\
    CONFIG_IP_NF_IPTABLES_LEGACY=y\nCONFIG_IP_NF_FILTER=y\n";

/// The Pi kernel check fails on IPv6 built in, and on the module of
/// `bcm2711_defconfig` unless the command line turns IPv6 off.
#[test]
fn the_kernel_check_refuses_ipv6_unless_it_is_off() {
    let base = "CONFIG_SMB_SERVER=y\nCONFIG_BCM2835_WDT=y\nCONFIG_MMC_BLOCK=y\n\
                CONFIG_EROFS_FS=y\nCONFIG_EROFS_FS_ZIP=y\n";
    let with = |ipv6: &str| format!("{base}{BOARD_CONFIG}{FILTER_CONFIG}{ipv6}");
    let off = check_kernel_config("ipv6off", true, Some(&with("# CONFIG_IPV6 is not set\n")));
    assert!(off.status.success(), "{off:?}");
    let builtin = check_kernel_config_with(
        "ipv6y",
        true,
        Some(&with("CONFIG_IPV6=y\n")),
        Some("root=x ipv6.disable=1\n"),
    );
    assert!(!builtin.status.success());
    assert!(
        stderr(&builtin).contains("CONFIG_IPV6 is built in"),
        "{builtin:?}"
    );
    let template = check_kernel_config("ipv6template", true, Some(&with("CONFIG_IPV6=m\n")));
    assert!(
        !template.status.success(),
        "cmdline.txt does not set ipv6.disable=1"
    );
    assert!(
        stderr(&template).contains("CONFIG_IPV6 is a module"),
        "{template:?}"
    );
    for (name, cmdline, ok) in [
        ("ipv6m", "root=x ipv6.disable=1 quiet\n", true),
        ("ipv6mfirst", "ipv6.disable=1 root=x\n", true),
        ("ipv6mnone", "root=x quiet\n", false),
        ("ipv6mzero", "root=x ipv6.disable=0\n", false),
    ] {
        let out =
            check_kernel_config_with(name, true, Some(&with("CONFIG_IPV6=m\n")), Some(cmdline));
        assert_eq!(out.status.success(), ok, "{name}: {out:?}");
    }
}

/// The two module parameters of the RP1 DPI driver change the sync and
/// the bus format of every mode, so the command line of the image holds
/// neither, with any module prefix or value.
#[test]
fn the_kernel_check_refuses_a_parameter_of_the_rp1_dpi_driver() {
    let config = format!(
        "CONFIG_SMB_SERVER=y\nCONFIG_BCM2835_WDT=y\nCONFIG_MMC_BLOCK=y\n\
         CONFIG_EROFS_FS=y\nCONFIG_EROFS_FS_ZIP=y\n# CONFIG_IPV6 is not set\n\
         {BOARD_CONFIG}{FILTER_CONFIG}"
    );
    let template = check_kernel_config("dpitemplate", true, Some(&config));
    assert!(template.status.success(), "{template:?}");
    for (name, cmdline, fault) in [
        (
            "csync",
            "root=x drm_rp1_dpi.force_csync=1 quiet\n",
            "sets force_csync",
        ),
        ("csyncbare", "force_csync root=x\n", "sets force_csync"),
        (
            "busfmt",
            "root=x rp1_dpi.default_bus_fmt=0x1009\n",
            "sets default_bus_fmt",
        ),
        (
            "busfmtlast",
            "root=x default_bus_fmt",
            "sets default_bus_fmt",
        ),
    ] {
        let out = check_kernel_config_with(name, true, Some(&config), Some(cmdline));
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(fault), "{name}: {}", stderr(&out));
    }
    let dir = TempDir::create("kconfig-nocmdline");
    let br2 = dir.0.join("br2.config");
    std::fs::write(&br2, "BR2_LINUX_KERNEL_CUSTOM_TARBALL=y\n").unwrap();
    let build = dir.0.join("build");
    std::fs::create_dir_all(build.join("linux-custom")).unwrap();
    std::fs::write(build.join("linux-custom/.config"), &config).unwrap();
    let missing = dir.0.join("cmdline.txt");
    let out = run_sh(
        &os_dir().join("board/rpi/check-kernel-config.sh"),
        &[&br2, &build, &missing],
    );
    assert!(!out.status.success(), "a missing command line is a fault");
    assert!(
        stderr(&out).contains("cmdline.txt' is missing"),
        "{}",
        stderr(&out)
    );
    for (name, cmdline) in [
        ("comment", "# drm_rp1_dpi.force_csync=1\nroot=x\n"),
        ("other", "root=x my_force_csync_x=1 default_bus_fmtx=1\n"),
    ] {
        let out = check_kernel_config_with(name, true, Some(&config), Some(cmdline));
        assert!(out.status.success(), "{name}: {}", stderr(&out));
    }
}

#[test]
fn the_kernel_check_refuses_a_mode_option_and_needs_the_watchdog() {
    let good = &format!(
        "# CONFIG_VT is not set\n# CONFIG_FB is not set\n\
         CONFIG_SMB_SERVER=y\nCONFIG_BCM2835_WDT=y\n\
         CONFIG_MMC_BLOCK=y\nCONFIG_MMC_BCM2835_MMC=y\n\
         CONFIG_EROFS_FS=y\nCONFIG_EROFS_FS_ZIP=y\n{BOARD_CONFIG}{FILTER_CONFIG}"
    );
    let ok = check_kernel_config("ok", true, Some(good));
    assert!(ok.status.success(), "{ok:?}");
    // A Pi has no PC speaker: its check does not ask for one, and a good
    // configuration without it passes.
    assert!(!good.contains("PCSPKR"), "{good}");
    assert!(!read("board/rpi/check-kernel-config.sh").contains("PCSPKR"));
    let missing = check_kernel_config("missing", true, None);
    assert!(!missing.status.success());
    assert!(stderr(&missing).contains("is missing"));
    let other = check_kernel_config("other", false, Some(good));
    assert!(!other.status.success());
    assert!(stderr(&other).contains("custom tarball"), "{other:?}");
    for (name, text, fault) in [
        ("fb", "CONFIG_FB=y\n", "CONFIG_FB is on"),
        (
            "fbdev",
            "CONFIG_DRM_FBDEV_EMULATION=y\n",
            "CONFIG_DRM_FBDEV_EMULATION is on",
        ),
        ("vt", "CONFIG_VT=y\n", "CONFIG_VT is on"),
        ("panic", "CONFIG_DRM_PANIC=y\n", "CONFIG_DRM_PANIC is on"),
        (
            "simpledrm",
            "CONFIG_DRM_SIMPLEDRM=m\n",
            "CONFIG_DRM_SIMPLEDRM is on",
        ),
        (
            "nowdt",
            "# CONFIG_BCM2835_WDT is not set\n",
            "CONFIG_BCM2835_WDT is not built in",
        ),
        (
            "wdtmodule",
            "CONFIG_BCM2835_WDT=m\n",
            "CONFIG_BCM2835_WDT is not built in",
        ),
        (
            "vc4module",
            "CONFIG_DRM_VC4=m\n",
            "CONFIG_DRM_VC4 is not built in",
        ),
        (
            "i2cmodule",
            "CONFIG_I2C_BCM2835=m\n",
            "CONFIG_I2C_BCM2835 is not built in",
        ),
        (
            "v3d",
            "CONFIG_DRM_V3D=m\n",
            "CONFIG_DRM_V3D is not built in",
        ),
        (
            "rp1vec",
            "CONFIG_DRM_RP1_VEC=m\n",
            "CONFIG_DRM_RP1_VEC is not built in",
        ),
        (
            "brcmstbi2c",
            "CONFIG_I2C_BRCMSTB=m\n",
            "CONFIG_I2C_BRCMSTB is not built in",
        ),
        (
            "iproc",
            "# CONFIG_MMC_SDHCI_IPROC is not set\n",
            "CONFIG_MMC_SDHCI_IPROC is not built in",
        ),
        (
            "brcmstbmmc",
            "CONFIG_MMC_SDHCI_BRCMSTB=m\n",
            "CONFIG_MMC_SDHCI_BRCMSTB is not built in",
        ),
        (
            "button",
            "CONFIG_KEYBOARD_GPIO=m\n",
            "CONFIG_KEYBOARD_GPIO is not built in",
        ),
        (
            "fan",
            "# CONFIG_SENSORS_PWM_FAN is not set\n",
            "CONFIG_SENSORS_PWM_FAN is not built in",
        ),
        (
            "mmcblock",
            "CONFIG_MMC_BLOCK=m\n",
            "CONFIG_MMC_BLOCK is not built in",
        ),
        (
            "sdhost",
            "# CONFIG_MMC_BCM2835 is not set\n",
            "CONFIG_MMC_BCM2835 is not built in",
        ),
        (
            "erofs",
            "CONFIG_EROFS_FS=m\n",
            "CONFIG_EROFS_FS is not built in",
        ),
        (
            "erofszip",
            "# CONFIG_EROFS_FS_ZIP is not set\n",
            "CONFIG_EROFS_FS_ZIP is not built in",
        ),
        (
            "smbmodule",
            "CONFIG_SMB_SERVER=m\n",
            "CONFIG_SMB_SERVER is not built in",
        ),
        (
            "kerberos",
            "CONFIG_SMB_SERVER_KERBEROS5=y\n",
            "CONFIG_SMB_SERVER_KERBEROS5 is on",
        ),
        (
            "filtermodule",
            "CONFIG_IP_NF_FILTER=m\n",
            "CONFIG_IP_NF_FILTER is not built in",
        ),
        (
            "nolegacy",
            "# CONFIG_NETFILTER_XTABLES_LEGACY is not set\n",
            "CONFIG_NETFILTER_XTABLES_LEGACY is not built in",
        ),
        (
            "panelmodule",
            "CONFIG_DRM_PANEL_SIMPLE=m\n",
            "CONFIG_DRM_PANEL_SIMPLE is not built in",
        ),
        (
            "rp1dpi",
            "# CONFIG_DRM_RP1_DPI is not set\n",
            "CONFIG_DRM_RP1_DPI is not built in",
        ),
        (
            "debugfs",
            "# CONFIG_DEBUG_FS is not set\n",
            "CONFIG_DEBUG_FS is not built in",
        ),
        ("piomodule", "CONFIG_RP1_PIO=m\n", "CONFIG_RP1_PIO is on"),
        ("pio", "CONFIG_RP1_PIO=y\n", "CONFIG_RP1_PIO is on"),
        (
            "piopwm",
            "CONFIG_PWM_PIO_RP1=m\n",
            "CONFIG_PWM_PIO_RP1 is on in",
        ),
        (
            "ws2812",
            "CONFIG_WS2812_PIO_RP1=y\n",
            "CONFIG_WS2812_PIO_RP1 is on in",
        ),
        (
            "piouart",
            "CONFIG_SERIAL_RP1_PIO_UART=m\n",
            "CONFIG_SERIAL_RP1_PIO_UART is on in",
        ),
        (
            "ofconfigfs",
            "CONFIG_OF_CONFIGFS=y\n",
            "CONFIG_OF_CONFIGFS is on in",
        ),
    ] {
        let text = good
            .lines()
            .filter(|l| {
                let option = text.split(['=', ' ']).find(|w| w.starts_with("CONFIG_"));
                !option.is_some_and(|o| {
                    l.starts_with(&format!("{o}=")) || l.starts_with(&format!("# {o} "))
                })
            })
            .chain(text.lines())
            .collect::<Vec<_>>()
            .join("\n");
        let out = check_kernel_config(name, true, Some(&text));
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(fault), "{name}: {}", stderr(&out));
    }
    let post_build = read("board/rpi/post-build.sh");
    for check in ["check-kernel-config.sh", "check-kernel-patches.sh"] {
        assert!(
            post_build.contains(&format!("\"$board/{check}\"")),
            "{check}"
        );
    }
}

/// The one patch of the Pi kernel, in the patch directory of the board.
const PI_PATCH: &str = "linux/0001-drm-vc4-dpi-accept-interlaced-modes.patch";

/// Runs the kernel patch check on `br2` (text of a Buildroot config) with
/// a copy of the Pi patch directory, plus the files of `extra`.
fn check_kernel_patches(name: &str, br2: &str, extra: &[&str]) -> Output {
    let patch = read(&format!("board/rpi/patches/{PI_PATCH}"));
    check_kernel_patches_with(name, br2, extra, Some(&patch))
}

/// Runs the kernel patch check as [`check_kernel_patches`] does, with
/// `patch` as the text of the one patch (none for no patch file).
fn check_kernel_patches_with(name: &str, br2: &str, extra: &[&str], patch: Option<&str>) -> Output {
    let dir = TempDir::create(&format!("patches-{name}"));
    let config = dir.0.join("br2.config");
    std::fs::write(&config, br2).unwrap();
    let external = dir.0.join("os");
    for pkg in ["linux", "linux-headers"] {
        let rel = format!("board/rpi/patches/{pkg}/{pkg}.hash");
        let path = external.join(&rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(os_dir().join(&rel), path).unwrap();
    }
    if let Some(text) = patch {
        std::fs::write(external.join(format!("board/rpi/patches/{PI_PATCH}")), text).unwrap();
    }
    for rel in extra {
        let path = external.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }
    run_sh(
        &os_dir().join("board/rpi/check-kernel-patches.sh"),
        &[&config, &external],
    )
}

/// The Pi kernel takes one patch, the vc4 DPI interlace patch, so the
/// 15 kHz patch set of the PC, which changes PC GPU drivers, can never
/// reach it.
#[test]
fn only_the_dpi_interlace_patch_reaches_the_pi_kernel() {
    let pi = defconfig();
    assert!(!pi.contains_key("BR2_LINUX_KERNEL_PATCH"));
    assert!(!dev_fragment().contains_key("BR2_LINUX_KERNEL_PATCH"));
    assert_eq!(
        pi["BR2_GLOBAL_PATCH_DIR"],
        "$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches"
    );
    let patches = os_dir().join("board/rpi/patches");
    let mut files: Vec<String> = Vec::new();
    for pkg in std::fs::read_dir(&patches).unwrap() {
        let pkg = pkg.unwrap().path();
        for file in std::fs::read_dir(&pkg).unwrap() {
            let file = file.unwrap().path();
            files.push(file.strip_prefix(&patches).unwrap().display().to_string());
        }
    }
    files.sort();
    assert_eq!(
        files,
        [
            "linux-headers/linux-headers.hash",
            PI_PATCH,
            "linux/linux.hash"
        ]
    );

    // The check on the real defconfig and patch directory.
    let real = run_sh(
        &os_dir().join("board/rpi/check-kernel-patches.sh"),
        &[
            &os_dir().join("configs/neptron_rpi_arm64_defconfig"),
            &os_dir(),
        ],
    );
    assert!(real.status.success(), "{real:?}");

    let good = "BR2_GLOBAL_PATCH_DIR=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches\"\n\
                BR2_LINUX_KERNEL_PATCH=\"\"\n";
    let ok = check_kernel_patches("ok", good, &[]);
    assert!(ok.status.success(), "{ok:?}");
    let pc = read(&format!("configs/{}", Board::Pc.defconfig()));
    let pc_patch = pc
        .lines()
        .find(|l| l.starts_with("BR2_LINUX_KERNEL_PATCH="))
        .unwrap();
    for (name, br2, extra, fault) in [
        (
            "pcpatch",
            format!("{good}{pc_patch}\n"),
            &[][..],
            "the Pi kernel takes only linux/0001-drm-vc4-dpi-accept-interlaced-modes.patch",
        ),
        (
            "pcdir",
            "BR2_GLOBAL_PATCH_DIR=\"$(BR2_EXTERNAL_NEPTRON_PATH)/patches\"\n".to_owned(),
            &[],
            "BR2_GLOBAL_PATCH_DIR is '$(BR2_EXTERNAL_NEPTRON_PATH)/patches', \
             not '$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches'",
        ),
        (
            "elsewhere",
            "BR2_GLOBAL_PATCH_DIR=\"/other/board/rpi/patches\"\n".to_owned(),
            &[],
            "BR2_GLOBAL_PATCH_DIR is '/other/board/rpi/patches'",
        ),
        (
            "both",
            "BR2_GLOBAL_PATCH_DIR=\"$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches \
             $(BR2_EXTERNAL_NEPTRON_PATH)/patches\"\n"
                .to_owned(),
            &[],
            "BR2_GLOBAL_PATCH_DIR is '$(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/patches \
             $(BR2_EXTERNAL_NEPTRON_PATH)/patches'",
        ),
        (
            "nodir",
            "BR2_LINUX_KERNEL_PATCH=\"\"\n".to_owned(),
            &[],
            "BR2_GLOBAL_PATCH_DIR is '', not",
        ),
        (
            "file",
            good.to_owned(),
            &["board/rpi/patches/linux/01_linux_15khz.patch"][..],
            "patches/linux/01_linux_15khz.patch is in the patch directory",
        ),
        (
            "versiondir",
            good.to_owned(),
            &["board/rpi/patches/linux/6.18.62/0001.patch"][..],
            "patches/linux/6.18.62/0001.patch is in the patch directory",
        ),
        (
            "hidden",
            good.to_owned(),
            &["board/rpi/patches/linux-headers/.0001.patch"][..],
            "patches/linux-headers/.0001.patch is in the patch directory",
        ),
        (
            "toplevel",
            good.to_owned(),
            &["board/rpi/patches/0001-vc4.patch"][..],
            "patches/0001-vc4.patch is in the patch directory",
        ),
        (
            "otherpackage",
            good.to_owned(),
            &["board/rpi/patches/rpi-firmware/0001.patch"][..],
            "patches/rpi-firmware/0001.patch is in the patch directory",
        ),
        (
            "secondpatch",
            good.to_owned(),
            &["board/rpi/patches/linux/0002-drm-vc4-dpi-more.patch"][..],
            "patches/linux/0002-drm-vc4-dpi-more.patch is in the patch directory",
        ),
    ] {
        let out = check_kernel_patches(name, &br2, extra);
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(fault), "{name}: {}", stderr(&out));
    }
    let patch = read(&format!("board/rpi/patches/{PI_PATCH}"));
    for (name, text, fault) in [
        (
            "nopatch",
            None,
            "0001-drm-vc4-dpi-accept-interlaced-modes.patch is missing",
        ),
        (
            "changed",
            Some(patch.replace("-\t\treturn MODE_NO_INTERLACE;\n", "")),
            "not d65ea06bb680a17eebd280a3a8ad0ac042b715b6f7291aa49d7f570e900aedbd of linux.hash",
        ),
    ] {
        let out = check_kernel_patches_with(name, good, &[], text.as_deref());
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(fault), "{name}: {}", stderr(&out));
    }
}

/// The patch deletes the interlace refusal of the vc4 DPI encoder and
/// nothing else, and names its licence. Its SHA-256 is in linux.hash.
#[test]
fn the_pi_kernel_patch_deletes_only_the_dpi_interlace_refusal() {
    let patch = read(&format!("board/rpi/patches/{PI_PATCH}"));
    let files: Vec<&str> = patch
        .lines()
        .filter(|l| l.starts_with("+++ ") || l.starts_with("--- a/"))
        .collect();
    assert_eq!(
        files,
        [
            "--- a/drivers/gpu/drm/vc4/vc4_dpi.c",
            "+++ b/drivers/gpu/drm/vc4/vc4_dpi.c"
        ]
    );
    let body = &patch[patch.find("\n@@ ").unwrap()..];
    let added = body.lines().filter(|l| l.starts_with('+')).count();
    let deleted: Vec<&str> = body.lines().filter(|l| l.starts_with('-')).collect();
    assert_eq!(added, 0, "the patch adds no line");
    assert_eq!(
        deleted,
        [
            "-\tif (mode->flags & DRM_MODE_FLAG_INTERLACE)",
            "-\t\treturn MODE_NO_INTERLACE;",
            "-",
        ]
    );
    assert!(body.contains(" static enum drm_mode_status vc4_dpi_encoder_mode_valid("));
    let flat = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("Licence: GPL-2.0-only, the licence of vc4_dpi.c."));
    assert!(flat.contains("Written for NEPTRON from the kernel source."));
    let hashes = read("board/rpi/patches/linux/linux.hash");
    let name = PI_PATCH.trim_start_matches("linux/");
    assert!(
        hashes.lines().any(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == name
        }),
        "linux.hash has no sha256 for {name}"
    );
}

/// The capability table says that the vc4 DPI takes an interlaced mode
/// only in an image whose kernel has the patch.
#[test]
fn the_vc4_dpi_has_interlace_only_with_the_kernel_patch() {
    let matrix = std::fs::read_to_string(os_dir().join("../data/hardware/matrix.toml")).unwrap();
    let patch = os_dir().join(format!("board/rpi/patches/{PI_PATCH}"));
    for id in ["pi_vc4_dpi", "pi4_vc4_dpi"] {
        let start = matrix
            .find(&format!("id = \"{id}\""))
            .unwrap_or_else(|| panic!("no {id}"));
        let entry = matrix[start..].split("[[gpu]]").next().unwrap();
        let on = entry.lines().any(|l| l.trim() == "interlace = true");
        assert_eq!(
            on,
            patch.is_file(),
            "{id}: interlace and the patch go together"
        );
        assert_eq!(
            entry.contains("interlace_needs_kernel_patch"),
            !patch.is_file(),
            "{id}: the quirk marks the image with no patch"
        );
    }
}

/// The lines of a file that are not comments or blank.
fn entries(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

#[test]
fn config_txt_holds_the_keys_of_the_spec_each_with_its_reason() {
    let text = read("board/rpi/config.txt");
    assert_eq!(
        entries(&text),
        [
            "dtoverlay=",
            "arm_64bit=1",
            "kernel=Image",
            "disable_splash=1",
            "disable_fw_kms_setup=1",
            "[pi3]",
            "core_freq_fixed=1",
            "dtparam=audio=on",
            "dtoverlay=vc4-kms-v3d,composite",
            "include neptron-output.txt",
            "[pi02]",
            "core_freq_fixed=1",
            "dtoverlay=vc4-kms-v3d,composite",
            "enable_tvout=1",
            "[pi4]",
            "dtparam=audio=on",
            "dtoverlay=vc4-kms-v3d-pi4",
            "include neptron-output.txt",
            "[pi5]",
            "dtoverlay=vc4-kms-v3d-pi5,composite",
            "include neptron-output.txt",
            "[all]",
        ]
    );
    assert!(text.starts_with("# Written by the NEPTRON image."));
    // A dtparam after a dtoverlay sets a parameter of that overlay, and
    // vc4-kms-v3d has an `audio` of its own: the jack then has no card.
    // Each model section has one overlay, after its audio line.
    let keys = entries(&text);
    let sections = keys
        .split(|l| l.starts_with('['))
        .skip(1)
        .filter(|s| s.iter().any(|l| l.starts_with("dtoverlay=")));
    assert_eq!(sections.clone().count(), 4, "one overlay for each model");
    for section in sections {
        let overlays = section
            .iter()
            .filter(|l| l.starts_with("dtoverlay="))
            .count();
        assert_eq!(overlays, 1, "{section:?}");
        let audio = section.iter().position(|l| *l == "dtparam=audio=on");
        let overlay = section.iter().position(|l| l.starts_with("dtoverlay="));
        assert!(audio < overlay, "dtparam=audio=on is after an overlay");
    }
    // An empty dtoverlay before any other overlay or parameter stops the
    // overlay of a HAT EEPROM.
    assert_eq!(keys[0], "dtoverlay=");
    let before_models = keys[1..].iter().take_while(|l| !l.starts_with('['));
    for line in before_models {
        assert!(
            !line.starts_with("dtoverlay=") && !line.starts_with("dtparam="),
            "{line} is for every model"
        );
    }
    for variant in ["release", "dev"] {
        let out = config_txt(variant);
        assert!(out.status.success(), "{variant}: {}", stderr(&out));
        let text = String::from_utf8(out.stdout).unwrap();
        assert_every_key_has_a_reason(&text);
        for line in entries(&text) {
            assert!(!line.contains("dpi"), "no GPIO DAC overlay: {line}");
            assert!(
                !line.contains("video="),
                "no mode from the firmware: {line}"
            );
        }
    }
    let cmdline = read("board/rpi/cmdline.txt");
    assert_eq!(
        cmdline,
        "root=PARTUUID=@SIGNATURE@-02 rootfstype=erofs ro rootwait quiet \
         console=serial0,115200 panic=10 usbcore.old_scheme_first=1\n"
    );
    assert!(!cmdline.contains("video="), "the kernel sets no mode");
    let post_image = read("board/rpi/post-image.sh");
    assert!(post_image.contains(
        "\"$board/config-txt.sh\" \"$board/config.txt\" \"$variant\" > \"$part/config.txt\"\n\
         \"$board/check-config-txt.sh\" \"$part/config.txt\" \"$variant\" || exit 1"
    ));
    assert!(
        post_image.contains(": > \"$part/neptron-output.txt\""),
        "the video output include is empty: the outputs of config.txt"
    );
    assert!(post_image.contains("signature=4e505052"), "release");
    assert!(post_image.contains("signature=4e505044"), "development");
}

/// Every key line has a comment with its reason above it. A model filter
/// such as [pi02] may sit between the reason and its key.
fn assert_every_key_has_a_reason(text: &str) {
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if (line.contains('=') || line.starts_with("include ")) && !line.starts_with('#') {
            let above = lines[..i].iter().rev().find(|l| !l.starts_with('['));
            assert!(
                above.is_some_and(|l| l.starts_with('#')),
                "{line} has no reason above it"
            );
        }
    }
}

/// Runs `config-txt.sh` on the real `config.txt`.
fn config_txt(variant: &str) -> Output {
    Command::new("sh")
        .arg(os_dir().join("board/rpi/config-txt.sh"))
        .arg(os_dir().join("board/rpi/config.txt"))
        .arg(variant)
        .output()
        .unwrap()
}

/// Runs `check-config-txt.sh` on `text` as the config.txt of `variant`.
fn check_config_txt(name: &str, text: &str, variant: &str) -> Output {
    let dir = TempDir::create(&format!("config-{name}"));
    let path = dir.0.join("config.txt");
    std::fs::write(&path, text).unwrap();
    Command::new("sh")
        .arg(os_dir().join("board/rpi/check-config-txt.sh"))
        .arg(&path)
        .arg(variant)
        .output()
        .unwrap()
}

/// The directive lines of the development config.txt, in the order of
/// the spec: the include stays the last line of its section, and
/// disable-bt comes before the vc4-kms-v3d line, so a dtparam of the
/// include reaches vc4-kms-v3d.
#[test]
fn the_development_config_txt_keeps_the_include_last_in_each_section() {
    let release = String::from_utf8(config_txt("release").stdout).unwrap();
    assert_eq!(release, read("board/rpi/config.txt"), "release is the file");
    let dev = String::from_utf8(config_txt("dev").stdout).unwrap();
    assert_eq!(
        entries(&dev),
        [
            "dtoverlay=",
            "arm_64bit=1",
            "kernel=Image",
            "disable_splash=1",
            "disable_fw_kms_setup=1",
            "enable_uart=1",
            "[pi3]",
            "core_freq_fixed=1",
            "dtparam=audio=on",
            "dtoverlay=disable-bt",
            "dtoverlay=vc4-kms-v3d,composite",
            "include neptron-output.txt",
            "[pi02]",
            "core_freq_fixed=1",
            "dtoverlay=disable-bt",
            "dtoverlay=vc4-kms-v3d,composite",
            "enable_tvout=1",
            "[pi4]",
            "dtparam=audio=on",
            "dtoverlay=disable-bt",
            "dtoverlay=vc4-kms-v3d-pi4",
            "include neptron-output.txt",
            "[pi5]",
            "dtoverlay=vc4-kms-v3d-pi5,composite",
            "include neptron-output.txt",
            "[all]",
        ]
    );
    for (variant, text) in [("release", &release), ("dev", &dev)] {
        let out = check_config_txt(variant, text, variant);
        assert!(out.status.success(), "{variant}: {}", stderr(&out));
    }
    let bad = config_txt("debug");
    assert!(!bad.status.success());
    assert!(stderr(&bad).contains("not 'debug'"), "{bad:?}");
}

#[test]
fn config_txt_with_no_place_for_a_development_line_gives_no_file() {
    let dir = TempDir::create("config-no-place");
    let path = dir.0.join("config.txt");
    let text = read("board/rpi/config.txt").replace("dtoverlay=vc4-kms-v3d-pi4\n", "");
    std::fs::write(&path, text).unwrap();
    let out = Command::new("sh")
        .arg(os_dir().join("board/rpi/config-txt.sh"))
        .arg(&path)
        .arg("dev")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "nothing is written");
    assert!(
        stderr(&out).contains("disable-bt 2 times"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn the_config_txt_check_finds_an_include_that_is_not_last_or_not_after_vc4() {
    let release = read("board/rpi/config.txt");
    let dev = String::from_utf8(config_txt("dev").stdout).unwrap();
    for (name, text, variant, fault) in [
        (
            "after-include",
            release.replacen(
                "include neptron-output.txt\n",
                "include neptron-output.txt\ndtparam=audio=on\n",
                1,
            ),
            "release",
            "the last line of [pi3] is \"dtparam=audio=on\"",
        ),
        (
            "no-pi5-include",
            release.replace(
                "dtoverlay=vc4-kms-v3d-pi5,composite\n# The video output that NEPTRON writes. The image ships it empty.\ninclude neptron-output.txt\n",
                "dtoverlay=vc4-kms-v3d-pi5,composite\n",
            ),
            "release",
            "the last line of [pi5] is \"dtoverlay=vc4-kms-v3d-pi5,composite\"",
        ),
        (
            "bt-after-vc4",
            dev.replacen(
                "dtoverlay=vc4-kms-v3d-pi4\n",
                "dtoverlay=vc4-kms-v3d-pi4\ndtoverlay=disable-bt\n",
                1,
            )
            .replacen("dtoverlay=disable-bt\ndtoverlay=vc4-kms-v3d-pi4", "dtoverlay=vc4-kms-v3d-pi4", 1),
            "dev",
            "the line before the include of [pi4] is \"dtoverlay=disable-bt\"",
        ),
        (
            "no-empty-overlay",
            release.replacen("dtoverlay=\n", "", 1),
            "release",
            "the first directive line is \"arm_64bit=1\", not \"dtoverlay=\"",
        ),
        (
            "dev-as-release",
            dev.clone(),
            "release",
            "not those of the release variant",
        ),
        (
            "release-as-dev",
            release.clone(),
            "dev",
            "not those of the dev variant",
        ),
    ] {
        let out = check_config_txt(name, &text, variant);
        assert!(!out.status.success(), "{name}");
        assert!(stderr(&out).contains(fault), "{name}: {}", stderr(&out));
    }
    let crlf = release.replace('\n', "\r\n");
    let out = check_config_txt("crlf", &crlf, "release");
    assert!(out.status.success(), "{}", stderr(&out));
}

/// A config.txt with the lines of the other variant fails with the diff
/// of the lines, and the check leaves no temporary file.
#[test]
fn a_failed_config_txt_check_shows_the_diff_and_leaves_no_file() {
    let dev = String::from_utf8(config_txt("dev").stdout).unwrap();
    let dir = TempDir::create("config-tmp");
    let path = dir.0.join("config.txt");
    std::fs::write(&path, &dev).unwrap();
    let tmp = dir.0.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let out = Command::new("sh")
        .arg(os_dir().join("board/rpi/check-config-txt.sh"))
        .arg(&path)
        .arg("release")
        .env("TMPDIR", &tmp)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("not those of the release variant"), "{err}");
    assert!(err.contains("> enable_uart=1"), "the diff: {err}");
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Runs `cmdline.sh` on the real template.
fn cmdline(signature: &str, variant: &str) -> Output {
    Command::new("sh")
        .arg(os_dir().join("board/rpi/cmdline.sh"))
        .arg(os_dir().join("board/rpi/cmdline.txt"))
        .arg(signature)
        .arg(variant)
        .output()
        .unwrap()
}

/// The release kernel is quiet on its console. The development kernel
/// prints its whole log on the serial port from the start, so a first boot
/// that stops early can be read there.
#[test]
fn only_the_release_kernel_command_line_is_quiet() {
    let release = cmdline("4e505052", "release");
    assert!(release.status.success(), "{release:?}");
    assert_eq!(
        String::from_utf8(release.stdout).unwrap(),
        "root=PARTUUID=4e505052-02 rootfstype=erofs ro rootwait quiet \
         console=serial0,115200 panic=10 usbcore.old_scheme_first=1\n"
    );
    let dev = cmdline("4e505044", "dev");
    assert!(dev.status.success(), "{dev:?}");
    assert_eq!(
        String::from_utf8(dev.stdout).unwrap(),
        "root=PARTUUID=4e505044-02 rootfstype=erofs ro rootwait \
         console=serial0,115200 panic=10 usbcore.old_scheme_first=1\n"
    );
    let bad = cmdline("4e505052", "debug");
    assert!(!bad.status.success());
    assert!(stderr(&bad).contains("not 'debug'"), "{bad:?}");
    let post_image = read("board/rpi/post-image.sh");
    assert!(
        post_image.contains(
            "\"$board/cmdline.sh\" \"$board/cmdline.txt\" \"$signature\" \"$variant\" \
             > \"$part/cmdline.txt\""
        ),
        "post-image.sh writes cmdline.txt through cmdline.sh"
    );
    assert!(post_image.contains("[ \"$dev\" = yes ] && variant=dev"));
}

/// The partitions of the SD card image, as (name, type, image, size).
fn genimage_partitions(text: &str) -> Vec<(String, String, String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(String, String, String, String)> = None;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix("partition ")
            .and_then(|r| r.strip_suffix(" {"))
        {
            current = Some((name.to_owned(), String::new(), String::new(), String::new()));
        } else if line == "}" {
            if let Some(p) = current.take() {
                out.push(p);
            }
        } else if let Some(p) = current.as_mut()
            && let Some((key, value)) = line.split_once(" = ")
        {
            let value = value.trim_matches('"').to_owned();
            match key {
                "partition-type" => p.1 = value,
                "image" => p.2 = value,
                "size" => p.3 = value,
                _ => {}
            }
        }
    }
    out
}

#[test]
fn the_sd_card_has_the_pc_layout_and_leaves_room_for_the_share() {
    let text = read("board/rpi/genimage.cfg");
    let parts = genimage_partitions(&text);
    let expected = [
        ("boot", "0xc", "boot.vfat", ""),
        ("root", "0x83", "rootfs.erofs", "384M"),
        ("state", "0x83", "state.ext4", ""),
    ];
    assert_eq!(parts.len(), expected.len(), "{parts:?}");
    for (part, (name, kind, image, size)) in parts.iter().zip(expected) {
        assert_eq!(
            (
                part.0.as_str(),
                part.1.as_str(),
                part.2.as_str(),
                part.3.as_str()
            ),
            (name, kind, image, size)
        );
    }
    assert!(text.contains("partition-table-type = \"mbr\""));
    assert!(text.contains("disk-signature = @SIGNATURE@"));
    assert!(text.contains("offset = 4M"));
    assert!(text.contains("label = \"NEPTRONBOOT\""));
    assert!(text.contains("extraargs = \"-F 32\""), "FAT32");
    assert!(text.contains("size = 128M"), "the boot partition");
    assert!(
        !text.contains("partition share"),
        "the first boot makes the share"
    );
    let post_image = read("board/rpi/post-image.sh");
    assert!(post_image.contains("truncate -s 256M \"$images/state.ext4\""));
    assert!(post_image.contains("mkfs.ext4\" -q -L neptron-state"));
    // 4 MiB offset, 128 MiB boot, 384 MiB root, 256 MiB state: the share
    // starts at 772 MiB, a 4 MiB boundary.
    let share_start_mib = 4 + 128 + 384 + 256;
    assert_eq!(share_start_mib % 4, 0);
    for file in [
        "bootcode.bin",
        "start.elf",
        "fixup.dat",
        "start4.elf",
        "fixup4.dat",
        "config.txt",
        "neptron-output.txt",
        "cmdline.txt",
        "Image",
        "bcm2710-rpi-3-b.dtb",
        "bcm2710-rpi-3-b-plus.dtb",
        "bcm2710-rpi-zero-2-w.dtb",
        "bcm2711-rpi-4-b.dtb",
        "bcm2712-rpi-5-b.dtb",
        "bcm2712d0-rpi-5-b.dtb",
        "bcm2712-d-rpi-5-b.dtb",
        "overlays",
        "LICENCES.txt",
        "legal",
    ] {
        assert!(
            text.contains(&format!(
                "file {file} {{\n\t\t\timage = \"boot-part/{file}\""
            )),
            "the boot partition misses {file}"
        );
    }
}

/// Runs one function of the storage script, defined in the script text,
/// with `body` after it.
fn storage_function(name: &str, body: &str) -> String {
    let script = read("board/common/rootfs-overlay/etc/init.d/S06neptron-storage");
    let start = script
        .find(&format!("\n{name}() {{\n"))
        .unwrap_or_else(|| panic!("no function {name}"));
    let end = script[start..].find("\n}\n").unwrap() + start + 3;
    let out = Command::new("sh")
        .arg("-c")
        .arg(format!("{}\n{body}", &script[start..end]))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The storage script finds the partitions of an SD card by their number in
/// sysfs and reads partition 4 of `sfdisk --dump` under the name
/// `mmcblk0p4`, so the share partition of a Pi needs no change in it.
#[test]
fn the_storage_script_finds_mmcblk0p3_and_reads_mmcblk0p4() {
    let dir = TempDir::create("mmc");
    let disk = dir.0.join("mmcblk0");
    for n in 1..=3 {
        let part = disk.join(format!("mmcblk0p{n}"));
        std::fs::create_dir_all(&part).unwrap();
        std::fs::write(part.join("partition"), format!("{n}\n")).unwrap();
    }
    std::fs::create_dir_all(disk.join("queue")).unwrap();
    let state = storage_function(
        "partition",
        &format!("DEV=/dev; partition '{}' 3", disk.display()),
    );
    assert_eq!(state, "/dev/mmcblk0p3\n");
    let table = "label: dos\n\
                 /dev/mmcblk0p1 : start=        8192, size=      262144, type=c, bootable\n\
                 /dev/mmcblk0p2 : start=      270336, size=      786432, type=83\n\
                 /dev/mmcblk0p3 : start=     1056768, size=      524288, type=83\n\
                 /dev/mmcblk0p4 : start=     1581056, size=    60000000, type=7\n";
    let entry = storage_function(
        "entry_of_table",
        &format!("table='{table}'; entry_of_table"),
    );
    assert_eq!(entry, "1581056 60000000 7\n");
    let none = storage_function(
        "entry_of_table",
        &format!(
            "table='{}'; entry_of_table",
            table.lines().take(4).collect::<Vec<_>>().join("\n")
        ),
    );
    assert_eq!(none, "", "mmcblk0p3 is not partition 4");
}

#[test]
fn the_dev_variant_adds_ssh_the_hot_folder_and_the_serial_console() {
    let dev = dev_fragment();
    assert_eq!(dev["BR2_PACKAGE_DROPBEAR"], "y");
    assert_eq!(dev["BR2_PACKAGE_NEPTRON_CONTROL"], "y");
    let release_overlay = &defconfig()["BR2_ROOTFS_OVERLAY"];
    assert_eq!(
        dev["BR2_ROOTFS_OVERLAY"],
        format!(
            "{release_overlay} $(BR2_EXTERNAL_NEPTRON_PATH)/board/pc/dev-overlay \
             $(BR2_EXTERNAL_NEPTRON_PATH)/board/rpi/dev-overlay"
        )
    );
    assert!(
        !dev.keys()
            .any(|k| k.starts_with("BR2_PACKAGE_LINUX_FIRMWARE")),
        "the Ethernet chips of the Pi 3 need no firmware"
    );
    let post_build = read("board/rpi/post-build.sh");
    for line in [
        "grep -qx 'BR2_PACKAGE_DROPBEAR=y' \"$BR2_CONFIG\"",
        "key=/work/dev-key/authorized_keys",
        "\"$ext/pc/dev-overlay\" \"$ext/rpi/dev-overlay\"",
        "build it in a clean output",
    ] {
        assert!(post_build.contains(line), "post-build.sh misses {line:?}");
    }
    assert!(read("board/rpi/dev-overlay/etc/neptron/development").contains("Raspberry Pi"));
}

/// The Machine panel turns a Pi off through the launcher (`--power`) and
/// BusyBox `poweroff`, as on the PC. A Pi has no ACPI: the watchdog driver
/// halts the firmware.
#[test]
fn the_power_off_of_a_pi_goes_through_the_shared_init_table_and_the_watchdog() {
    let overlay = &defconfig()["BR2_ROOTFS_OVERLAY"];
    assert_eq!(
        overlay,
        "$(BR2_EXTERNAL_NEPTRON_PATH)/board/common/rootfs-overlay \
         $(BR2_EXTERNAL_NEPTRON_PATH)/board/pc/rootfs-overlay"
    );
    let inittab = read("board/pc/rootfs-overlay/etc/inittab");
    assert!(inittab.contains("::respawn:/usr/libexec/neptron/launch"));
    assert!(inittab.contains("::shutdown:/usr/libexec/neptron/stop"));
    let launch = read("board/common/rootfs-overlay/usr/libexec/neptron/launch");
    assert!(launch.contains("neptron-launch --power"));
    assert_eq!(
        parse(&read("board/rpi/system.config"))["CONFIG_BCM2835_WDT"],
        "y"
    );
}

#[test]
fn the_licence_notes_correct_the_firmware_label_and_say_what_may_be_shared() {
    let notes = read("board/rpi/LICENCES.txt");
    for line in [
        "063bcab6c8a90efb0d19f69d88cbbc7ec79cab68",
        "`bootcode.bin`",
        "`start.elf`",
        "`fixup.dat`",
        "`start4.elf`",
        "`fixup4.dat`",
        "(`bcm271*.dtb`)",
        "They are not open source. Their licence is `legal/LICENCE.broadcom`.",
        "Buildroot labels the package `BSD-3-Clause` in `legal/manifest.csv`.",
        "That label is wrong for these terms",
        "Redistribution and use in binary form, without modification.",
        "running or using a Raspberry",
        "Copyright (c) 2006, Broadcom Corporation.",
        "Copyright (c) 2015, Raspberry Pi (Trading) Ltd",
        "DISCLAIMER.  THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND",
        "What may be distributed",
        "ADR 0019",
        "no Wi-Fi or Bluetooth firmware",
    ] {
        assert!(notes.contains(line), "LICENCES.txt misses {line:?}");
    }
    assert!(
        !notes.contains("linux_kernel_15khz"),
        "the Pi image holds no 15 kHz patch"
    );
    let post_image = read("board/rpi/post-image.sh");
    assert!(
        post_image
            .contains("cp \"$TARGET_DIR/usr/share/licenses/LICENCES.txt\" \"$part/LICENCES.txt\"")
    );
    assert!(post_image.contains("\"$part/legal/LICENCE.broadcom\""));
    let post_build = read("board/rpi/post-build.sh");
    assert!(
        post_build
            .contains("board/common/install-licences.sh\" \"$target\" \"$board/LICENCES.txt\"")
    );
}

/// The Pi image carries the same written offer of GPL-2.0 section 3(b) as
/// the PC image, so one rule holds for every image that is given out.
#[test]
fn the_licence_notes_offer_the_source_for_three_years() {
    let flat = read("board/rpi/LICENCES.txt")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for fact in [
        "For at least three years from the last date on which the NEPTRON project gives out this image",
        "a medium customarily used for software interchange; the usual case is a download",
        "the GNU General Public License for a GPL package, and the GNU Lesser General Public License for an LGPL package",
        "also for an image that reached you without its source",
        "gives any third party, on request, a complete machine-readable copy",
        "GNU General Public License or the GNU Lesser General Public License",
        "This includes the Linux kernel of this image.",
        "no more than the cost of the physical act of the source distribution",
        "https://github.com/paologaleotti/neptron/issues",
        "Name the image file and its SHA-256, and the NEPTRON commit at the top of this file.",
        "https://github.com/paologaleotti/neptron/releases/tag/RELEASE, where RELEASE is the release named at the top of this file.",
        "Next to each image file, `NAME.img.xz`, is its source, `NAME-sources.tar`.",
        "the Buildroot release that built the image, the NEPTRON source at the commit named at the top of this file",
        "An issue needs a GitHub account; the project has no other contact today.",
        "The kernel of this image applies one patch, which is in the patches of `legal-info/sources` and in the NEPTRON source.",
        "`0001-drm-vc4-dpi-accept-interlaced-modes.patch` in `board/rpi/patches/linux` of the NEPTRON source.",
        "it is under the GNU General Public License 2.0 only, the licence of the file it changes.",
        "the written offer does not cover them",
        "`overlays/neptron-dpi-pins.dtbo` on this partition is a device tree overlay that NEPTRON wrote.",
        "It is under the GNU General Public License 2.0 only, the licence of the device trees whose labels it uses.",
        "Its source is `board/rpi/overlays/neptron-dpi-pins-overlay.dts` in the NEPTRON source.",
    ] {
        assert!(flat.contains(fact), "LICENCES.txt misses {fact:?}");
    }
    let pc = read("board/pc/LICENCES.txt")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let contact = "To ask for the source, open an issue in the public repository of the \
                   project: https://github.com/paologaleotti/neptron/issues.";
    assert!(
        flat.contains(contact) && pc.contains(contact),
        "one contact for both images"
    );
}

#[test]
fn every_external_path_of_the_pi_image_exists() {
    for options in [defconfig(), dev_fragment()] {
        for (name, value) in options {
            for part in value.split_whitespace() {
                if let Some(rel) = part.strip_prefix("$(BR2_EXTERNAL_NEPTRON_PATH)/") {
                    let path = os_dir().join(rel);
                    assert!(path.exists(), "{name}: {} is missing", path.display());
                }
            }
        }
    }
    use std::os::unix::fs::PermissionsExt;
    for script in [
        "post-build.sh",
        "post-image.sh",
        "check-kernel-config.sh",
        "check-kernel-patches.sh",
        "check-device-trees.sh",
        "check-board-forms.sh",
        "cmdline.sh",
        "config-txt.sh",
        "check-config-txt.sh",
    ] {
        let mode = std::fs::metadata(os_dir().join("board/rpi").join(script))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "{script} is not executable");
    }
}

/// One file of each board is the shipped `neptron.toml`: the build copies
/// it to the boot partition of a new image and to the template that a
/// pick copies when the partition has none. No script of a running
/// machine writes the file, so a user's file is never replaced.
#[test]
fn the_shipped_neptron_toml_has_one_source_and_no_script_writes_it() {
    for (board, source) in [
        ("rpi", "\"$board/neptron.toml\""),
        ("pc", "\"$BR2_EXTERNAL_NEPTRON_PATH/board/pc/neptron.toml\""),
    ] {
        let post_build = read(&format!("board/{board}/post-build.sh"));
        assert!(
            post_build.contains(&format!(
                "install -D -m 0644 {source} \"$target/usr/share/neptron/neptron.toml\""
            )),
            "{board}: the template"
        );
        let post_image = read(&format!("board/{board}/post-image.sh"));
        assert!(
            post_image.contains("cp \"$board/neptron.toml\" \"$part/neptron.toml\""),
            "{board}: the boot partition of a new image"
        );
        let genimage = read(&format!("board/{board}/genimage.cfg"));
        assert!(
            genimage.contains("file neptron.toml {\n\t\t\timage = \"boot-part/neptron.toml\""),
            "{board}: the partition holds the file"
        );
    }
    let mut files = Vec::new();
    for dir in [
        "board/common/rootfs-overlay",
        "board/pc/rootfs-overlay",
        "board/pc/dev-overlay",
        "board/rpi/dev-overlay",
        "board/qemu/rootfs-overlay",
    ] {
        collect_files(&os_dir().join(dir), &mut files);
    }
    assert!(!files.is_empty());
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || !line.contains("neptron.toml") {
                continue;
            }
            assert!(
                line.starts_with("LEFTOVERS="),
                "{}: {line} names neptron.toml",
                file.display()
            );
        }
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(path);
        }
    }
}
