//! Reads Buildroot defconfig files: `core-trace` reads the core packages
//! of an image, and tests check the aarch64 QEMU test image and the x86-64
//! PC image against each other and against the pinned hashes.

use std::collections::BTreeMap;

/// The options of a defconfig: name to value, with quotes removed. An option
/// written as `# NAME is not set` maps to `n`.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    let mut options = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix("# ")
            .and_then(|rest| rest.strip_suffix(" is not set"))
        {
            options.insert(name.to_owned(), "n".to_owned());
        } else if let Some((name, value)) = line.split_once('=')
            && !line.starts_with('#')
        {
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            options.insert(name.to_owned(), value.to_owned());
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::Arch;
    use crate::os::qemu::{is_mitigation_switch, kernel_cmdline};
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn os_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../os")
    }

    fn defconfig(arch: Arch) -> BTreeMap<String, String> {
        let path = os_dir().join("configs").join(arch.defconfig());
        parse(&std::fs::read_to_string(&path).unwrap())
    }

    #[test]
    fn parse_reads_values_quotes_and_unset_options() {
        let o = parse("BR2_A=y\nBR2_B=\"x y\"\n# BR2_C is not set\n# a comment\n\n");
        assert_eq!(o["BR2_A"], "y");
        assert_eq!(o["BR2_B"], "x y");
        assert_eq!(o["BR2_C"], "n");
        assert_eq!(o.len(), 3);
    }

    /// Options that must be equal in both targets, because they are
    /// decisions of the OS layer and not of the architecture or the board.
    const SHARED: [&str; 10] = [
        "BR2_TOOLCHAIN_BUILDROOT_GLIBC",
        "BR2_TOOLCHAIN_BUILDROOT_CXX",
        "BR2_INIT_BUSYBOX",
        "BR2_ROOTFS_DEVICE_CREATION_DYNAMIC_MDEV",
        "BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE",
        "BR2_PACKAGE_HOST_LINUX_HEADERS_CUSTOM_6_18",
        "BR2_GLOBAL_PATCH_DIR",
        "BR2_DOWNLOAD_FORCE_CHECK_HASHES",
        "BR2_TARGET_GENERIC_GETTY",
        "BR2_TARGET_ROOTFS_EXT2_4",
    ];

    #[test]
    fn both_targets_make_the_same_os_decisions() {
        let a = defconfig(Arch::Aarch64);
        let x = defconfig(Arch::X86_64);
        for name in SHARED {
            assert!(a.contains_key(name), "{name} missing in aarch64");
            assert_eq!(a.get(name), x.get(name), "{name} differs");
        }
        assert_eq!(a["BR2_aarch64"], "y");
        assert_eq!(x["BR2_x86_64"], "y");
    }

    #[test]
    fn the_kernel_is_6_18_lts_with_a_pinned_hash() {
        let version = &defconfig(Arch::Aarch64)["BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE"];
        assert!(version.starts_with("6.18."), "{version}");
        let tarball = format!("linux-{version}.tar.xz");
        for pkg in ["linux", "linux-headers"] {
            let path = os_dir()
                .join("patches")
                .join(pkg)
                .join(format!("{pkg}.hash"));
            let hashes = std::fs::read_to_string(&path).unwrap();
            let pinned = hashes.lines().any(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == tarball
            });
            assert!(pinned, "{} has no sha256 for {tarball}", path.display());
        }
    }

    fn fragment(rel: &str) -> BTreeMap<String, String> {
        parse(&std::fs::read_to_string(os_dir().join(rel)).unwrap())
    }

    #[test]
    fn each_kernel_fragment_of_the_qemu_image_holds_its_concern() {
        let fragments = &defconfig(Arch::Aarch64)["BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES"];
        for (file, option) in [
            ("video.config", "CONFIG_DRM_VKMS"),
            ("input.config", "CONFIG_INPUT_UINPUT"),
            ("sound.config", "CONFIG_SND_DUMMY"),
            ("host.config", "CONFIG_FW_CFG_SYSFS"),
        ] {
            let rel = format!("board/qemu/{file}");
            assert!(fragments.contains(&rel), "{rel} is not in the defconfig");
            assert_eq!(
                fragment(&rel).get(option).map(String::as_str),
                Some("y"),
                "{rel}"
            );
        }
        let video = fragment("board/qemu/video.config");
        assert_eq!(video["CONFIG_DRM_FBDEV_EMULATION"], "n");
        assert_eq!(video["CONFIG_FRAMEBUFFER_CONSOLE"], "n");
    }

    #[test]
    fn each_kernel_fragment_of_the_pc_image_holds_its_concern() {
        let fragments = &defconfig(Arch::X86_64)["BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES"];
        for (file, option, value) in [
            (
                "pc/system.config",
                "CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE",
                "y",
            ),
            (
                "pc/system.config",
                "CONFIG_CPU_FREQ_DEFAULT_GOV_USERSPACE",
                "n",
            ),
            ("pc/video.config", "CONFIG_DRM_I915", "y"),
            ("pc/video.config", "CONFIG_DRM_AMDGPU", "m"),
            ("pc/video.config", "CONFIG_DRM_VKMS", "m"),
            ("pc/console.config", "CONFIG_VT", "n"),
            ("pc/input.config", "CONFIG_INPUT_EVDEV", "y"),
            ("pc/sound.config", "CONFIG_SND_HDA_INTEL", "y"),
            ("pc/sound.config", "CONFIG_SND_DUMMY", "m"),
            ("pc/storage.config", "CONFIG_EROFS_FS", "y"),
            ("pc/storage.config", "CONFIG_EXFAT_FS", "y"),
            ("pc/storage.config", "CONFIG_USB_STORAGE", "y"),
            ("pc/network.config", "CONFIG_E1000E", "y"),
            ("qemu/host.config", "CONFIG_FW_CFG_SYSFS", "y"),
        ] {
            let rel = format!("board/{file}");
            assert!(fragments.contains(&rel), "{rel} is not in the defconfig");
            assert_eq!(
                fragment(&rel).get(option).map(String::as_str),
                Some(value),
                "{rel} {option}"
            );
        }
        // The kernel sets no mode of its own (the safety model, layer 8).
        let video = fragment("board/pc/video.config");
        for option in [
            "CONFIG_DRM_FBDEV_EMULATION",
            "CONFIG_FRAMEBUFFER_CONSOLE",
            "CONFIG_FB",
            "CONFIG_DRM_SIMPLEDRM",
            "CONFIG_SYSFB_SIMPLEFB",
            "CONFIG_DRM_PANIC",
            "CONFIG_DRM_EFIDRM",
            "CONFIG_DRM_VESADRM",
            "CONFIG_DRM_CLIENT_LOG",
        ] {
            assert_eq!(video[option], "n", "{option}");
        }
        assert_eq!(fragment("board/pc/console.config")["CONFIG_EXPERT"], "y");
        let check =
            std::fs::read_to_string(os_dir().join("board/pc/check-kernel-config.sh")).unwrap();
        for name in [
            "VT",
            "FB",
            "DRM_FBDEV_EMULATION",
            "FRAMEBUFFER_CONSOLE",
            "DRM_SIMPLEDRM",
            "SYSFB_SIMPLEFB",
            "DRM_PANIC",
            "DRM_EFIDRM",
            "DRM_VESADRM",
            "DRM_CLIENT_LOG",
        ] {
            let listed = check
                .split(|c: char| c.is_whitespace() || c == '"' || c == '=' || c == '\\')
                .any(|w| w == name);
            assert!(listed, "the check misses {name}");
        }
        let post_build = std::fs::read_to_string(os_dir().join("board/pc/post-build.sh")).unwrap();
        assert!(post_build.contains("check-kernel-config.sh"));
    }

    /// A folder that is removed when the test ends, also when it fails.
    struct TempDir(PathBuf);

    impl TempDir {
        fn create(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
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

    /// Sources the Mesa cache script with `/state` at a folder of a temp
    /// directory and the mount table `mounts` (no file for `None`), and
    /// returns the cache folder and the disable flag that it exports, and
    /// whether the cache folder exists after.
    fn mesa_cache(name: &str, mounts: Option<&str>, state_is_file: bool) -> (String, String, bool) {
        let script = os_dir().join("board/common/rootfs-overlay/usr/libexec/neptron/mesa-cache");
        let dir = TempDir::create(&format!("mesa-{name}"));
        let state = dir.0.join("state");
        if state_is_file {
            std::fs::write(&state, "not a folder").unwrap();
        } else {
            std::fs::create_dir_all(&state).unwrap();
        }
        let table = dir.0.join("mounts");
        if let Some(mounts) = mounts {
            let text = mounts.replace("STATE", state.to_str().unwrap());
            std::fs::write(&table, text).unwrap();
        }
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(r#". "$0"; echo "$MESA_SHADER_CACHE_DIR|$MESA_SHADER_CACHE_DISABLE|$MESA_SHADER_CACHE_MAX_SIZE""#)
            .arg(&script)
            .env("NEPTRON_STATE", &state)
            .env("NEPTRON_MOUNTS", &table)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let made = state.join("cache/mesa").is_dir();
        let line = String::from_utf8(out.stdout).unwrap();
        let line = line.trim().replace(state.to_str().unwrap(), "STATE");
        let mut parts = line.split('|');
        let cache = parts.next().unwrap_or_default().to_owned();
        let disable = parts.next().unwrap_or_default().to_owned();
        assert_eq!(
            parts.next(),
            Some(if cache.is_empty() { "" } else { "64M" })
        );
        (cache, disable, made)
    }

    #[test]
    fn the_mesa_cache_is_on_the_state_partition_or_off() {
        let disk = "/dev/sda2 / erofs ro 0 0\n/dev/sda3 STATE ext4 rw,noatime 0 0\n";
        assert_eq!(
            mesa_cache("disk", Some(disk), false),
            ("STATE/cache/mesa".to_owned(), String::new(), true)
        );
        let read_only = "/dev/sda3 STATE ext4 ro,noatime 0 0\n";
        assert_eq!(
            mesa_cache("read-only", Some(read_only), false),
            (String::new(), "true".to_owned(), false),
            "a state partition mounted read-only gets no cache"
        );
        let remounted =
            "/dev/sda3 STATE ext4 rw 0 0\n/dev/sda3 STATE ext4 ro,errors=remount-ro 0 0\n";
        assert_eq!(
            mesa_cache("remounted", Some(remounted), false),
            (String::new(), "true".to_owned(), false),
            "the last line of the folder is the mount in use"
        );
        let ram = "/dev/sda2 / erofs ro 0 0\nstate STATE tmpfs rw 0 0\n";
        assert_eq!(
            mesa_cache("ram", Some(ram), false),
            (String::new(), "true".to_owned(), false),
            "a RAM folder gets no cache"
        );
        assert_eq!(
            mesa_cache("none", None, false),
            (String::new(), "true".to_owned(), false),
            "no mount table"
        );
        assert_eq!(
            mesa_cache("blocked", Some(disk), true),
            (String::new(), "true".to_owned(), false),
            "a folder that cannot be made turns the cache off and stops nothing"
        );
        let launch = |rel: &str| std::fs::read_to_string(os_dir().join(rel)).unwrap();
        // The development script puts its paths below its first argument
        // for a test; init gives none.
        for (rel, line) in [
            (
                "board/common/rootfs-overlay/usr/libexec/neptron/launch",
                ". /usr/libexec/neptron/mesa-cache\n",
            ),
            (
                "board/pc/dev-overlay/usr/libexec/neptron/launch",
                ". \"$root/usr/libexec/neptron/mesa-cache\"\n",
            ),
        ] {
            assert!(
                launch(rel).contains(line),
                "{rel} does not source the Mesa cache script"
            );
        }
        // The launcher binds its heartbeat socket in the temp folder, which
        // must be the sized tmpfs /run/neptron.
        for (rel, line) in [
            (
                "board/common/rootfs-overlay/usr/libexec/neptron/launch",
                "export TMPDIR=/run/neptron\n",
            ),
            (
                "board/pc/dev-overlay/usr/libexec/neptron/launch",
                "export TMPDIR=$run_dir\n",
            ),
        ] {
            assert!(launch(rel).contains(line), "{rel} sets no TMPDIR");
        }
        let dev = launch("board/pc/dev-overlay/usr/libexec/neptron/launch");
        assert!(dev.contains("run_dir=$root/run/neptron\n"), "{dev}");
        assert!(dev.contains("root=${1:-}\n"), "{dev}");
        assert!(
            !dev.contains("NEPTRON_ROOT"),
            "no environment hook selects a program"
        );
    }

    #[test]
    fn the_dev_variant_has_the_realtek_ethernet_firmware_and_no_other() {
        let dev = fragment("configs/neptron_pc_x86_64_dev.fragment");
        assert_eq!(dev["BR2_PACKAGE_LINUX_FIRMWARE"], "y");
        let firmware: Vec<_> = dev
            .iter()
            .filter(|(k, v)| k.starts_with("BR2_PACKAGE_LINUX_FIRMWARE_") && *v == "y")
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(firmware, ["BR2_PACKAGE_LINUX_FIRMWARE_RTL_8169"]);
        // r8169 asks for its firmware when the port opens, after the root
        // filesystem mounts, so the file in /lib/firmware is enough.
        assert_eq!(fragment("board/pc/network.config")["CONFIG_R8169"], "y");
        // The release image starts DHCP too, but holds no firmware file: the
        // RTL8168h of the bench PC got its address with no firmware patch.
        let release = defconfig(Arch::X86_64);
        assert!(
            !release
                .keys()
                .any(|k| k.starts_with("BR2_PACKAGE_LINUX_FIRMWARE")),
            "the release image holds no firmware"
        );
    }

    #[test]
    fn the_pc_image_boots_with_grub_on_bios_and_uefi_and_has_no_login() {
        let x = defconfig(Arch::X86_64);
        for option in [
            "BR2_TARGET_GRUB2_I386_PC",
            "BR2_TARGET_GRUB2_X86_64_EFI",
            "BR2_TARGET_ROOTFS_EROFS",
            "BR2_PACKAGE_MESA3D_GALLIUM_DRIVER_IRIS",
            "BR2_PACKAGE_UTIL_LINUX_BINARIES",
            "BR2_PACKAGE_EXFATPROGS",
            "BR2_PACKAGE_NEPTRON",
            "BR2_PACKAGE_NEPTRON_LAUNCH",
            "BR2_PACKAGE_NEPTRONCTL",
        ] {
            assert_eq!(x.get(option).map(String::as_str), Some("y"), "{option}");
        }
        assert_eq!(x["BR2_TARGET_GENERIC_GETTY"], "n");
        assert_eq!(x["BR2_TARGET_GENERIC_REMOUNT_ROOTFS_RW"], "n");
        for absent in [
            "BR2_PACKAGE_DROPBEAR",
            "BR2_PACKAGE_NEPTRON_CONTROL",
            "BR2_SYSTEM_DHCP",
        ] {
            assert!(
                !x.contains_key(absent),
                "{absent} is in the release defconfig"
            );
        }
        let inittab =
            std::fs::read_to_string(os_dir().join("board/pc/rootfs-overlay/etc/inittab")).unwrap();
        let entries: Vec<&str> = inittab.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(
            !entries
                .iter()
                .any(|l| l.contains("getty") || l.contains("/bin/sh")),
            "{inittab}"
        );
        assert!(
            inittab.contains("::respawn:/usr/libexec/neptron/launch"),
            "{inittab}"
        );
        let grub = std::fs::read_to_string(os_dir().join("board/pc/grub.cfg")).unwrap();
        assert!(grub.contains("set timeout=0"), "{grub}");
        assert!(grub.contains("root=PARTUUID=@SIGNATURE@-02"), "{grub}");
        let genimage = std::fs::read_to_string(os_dir().join("board/pc/genimage.cfg")).unwrap();
        assert!(
            genimage.contains("disk-signature = @SIGNATURE@"),
            "{genimage}"
        );
        assert!(
            !genimage.contains("partition share {"),
            "the first boot makes the share partition"
        );
        let post_image = std::fs::read_to_string(os_dir().join("board/pc/post-image.sh")).unwrap();
        for signature in ["4e505452", "4e505444", "4e50544e", "4e505445"] {
            assert!(
                post_image.contains(&format!("signature={signature}")),
                "{signature}"
            );
        }
    }

    /// Some controllers, such as the Mad Catz PS3 FightStick TE
    /// (0738:8838), give no input after the default USB enumeration. The
    /// USB drivers are built in and enumerate before user space, so only
    /// the kernel command line selects the old scheme for a controller that
    /// is plugged in at power-on.
    #[test]
    fn every_image_kernel_enumerates_usb_with_the_old_scheme_first() {
        let grub = std::fs::read_to_string(os_dir().join("board/pc/grub.cfg")).unwrap();
        let linux: Vec<&str> = grub
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("linux "))
            .collect();
        assert!(!linux.is_empty(), "{grub}");
        let rpi = std::fs::read_to_string(os_dir().join("board/rpi/cmdline.txt")).unwrap();
        for line in linux.into_iter().chain(rpi.lines()) {
            let words: Vec<&str> = line.split_whitespace().collect();
            assert!(
                words.contains(&"usbcore.old_scheme_first=1"),
                "no usbcore.old_scheme_first=1: {line}"
            );
            assert!(
                !words
                    .iter()
                    .any(|w| w.starts_with("usbcore.use_both_schemes")),
                "a device that refuses the old scheme needs the other one: {line}"
            );
        }
    }

    /// The PC line is an exact word set, so a switch that comes or goes
    /// fails here: `mitigations=off` gives a 3D core its speed on every x86
    /// family (ADR 0033). The Pi line and the aarch64 QEMU line keep the
    /// protections that their kernel chooses.
    #[test]
    fn the_pc_kernel_line_has_mitigations_off_and_no_other_image_has_a_switch() {
        let grub = std::fs::read_to_string(os_dir().join("board/pc/grub.cfg")).unwrap();
        let linux: Vec<&str> = grub
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("linux "))
            .collect();
        assert_eq!(linux.len(), 1, "{grub}");
        let words: BTreeSet<&str> = linux[0].split_whitespace().collect();
        let expected: BTreeSet<&str> = [
            "linux",
            "/bzImage",
            "root=PARTUUID=@SIGNATURE@-02",
            "rootfstype=erofs",
            "ro",
            "rootwait",
            "quiet",
            "console=ttyS0,115200",
            "panic=10",
            "usbcore.old_scheme_first=1",
            "mitigations=off",
        ]
        .into_iter()
        .collect();
        assert_eq!(words, expected, "{}", linux[0]);
        let rpi = std::fs::read_to_string(os_dir().join("board/rpi/cmdline.txt")).unwrap();
        let arm = kernel_cmdline(Arch::Aarch64);
        for line in rpi.lines().chain([arm.as_str()]) {
            for word in line.split_whitespace() {
                assert!(
                    !is_mitigation_switch(word),
                    "{word} is a mitigation switch: {line}"
                );
            }
        }
    }

    /// The entries of an inittab that are not comments or blank lines.
    fn inittab_entries(rel: &str) -> Vec<String> {
        std::fs::read_to_string(os_dir().join(rel))
            .unwrap()
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(str::to_owned)
            .collect()
    }

    /// The Machine panel asks the launcher, and the launcher asks init with
    /// BusyBox `reboot` or `poweroff`. Init then runs the `::shutdown:`
    /// entries in order before it turns the machine off: the stop script
    /// first (the launcher and the frontend end while the file systems
    /// can still be written), then `rcK` (the share server stops), then
    /// the unmount. Both images must keep this order.
    #[test]
    fn both_images_stop_the_frontend_then_run_rck_then_unmount_at_shutdown() {
        let expected = [
            "::shutdown:/usr/libexec/neptron/stop",
            "::shutdown:/etc/init.d/rcK",
            "::shutdown:/bin/umount -a -r",
        ];
        for rel in [
            "board/pc/rootfs-overlay/etc/inittab",
            "board/qemu/rootfs-overlay/etc/inittab",
        ] {
            let shutdown: Vec<String> = inittab_entries(rel)
                .into_iter()
                .filter(|l| l.contains(":shutdown:"))
                .collect();
            assert_eq!(shutdown, expected, "{rel}");
        }
        let stop = std::fs::read_to_string(
            os_dir().join("board/common/rootfs-overlay/usr/libexec/neptron/stop"),
        )
        .unwrap();
        for line in ["touch /run/neptron/hold", "kill $(pidof neptron-launch)"] {
            assert!(stop.contains(line), "the stop script misses {line:?}");
        }
        let share = std::fs::read_to_string(
            os_dir().join("board/common/rootfs-overlay/etc/init.d/S45neptron-share"),
        )
        .unwrap();
        assert!(
            share.contains("stop) stop ;;"),
            "rcK stops the share server"
        );
    }

    /// Every launch script of the images starts the launcher with power
    /// control, so the Machine panel can reboot and turn off the machine.
    /// The launcher holds `/dev/dri/card0` there, which `--power` needs.
    #[test]
    fn every_launch_script_gives_the_launcher_power_control() {
        for (rel, line) in [
            (
                "board/common/rootfs-overlay/usr/libexec/neptron/launch",
                "exec /usr/bin/neptron-launch --power -- /usr/bin/neptron --backend kms",
            ),
            (
                "board/pc/dev-overlay/usr/libexec/neptron/launch",
                "exec \"$launcher\" --power -- \"$frontend\" --backend kms",
            ),
        ] {
            let script = std::fs::read_to_string(os_dir().join(rel)).unwrap();
            assert!(
                script.lines().any(|l| l.trim_start().starts_with(line)),
                "{rel} misses {line:?}"
            );
            assert!(!script.contains("--no-device"), "{rel}");
        }
        let check = std::fs::read_to_string(
            os_dir().join("board/qemu/rootfs-overlay/usr/libexec/neptron/launch-for-check"),
        )
        .unwrap();
        assert!(check.contains("exec /usr/libexec/neptron/launch"));
        let pc_check =
            std::fs::read_to_string(os_dir().join("board/pc/check-kernel-config.sh")).unwrap();
        assert!(
            pc_check.contains("POWER_ON=\"ACPI\""),
            "the PC kernel check requires ACPI for the power-off"
        );
        assert!(
            pc_check.contains("GOVERNOR_ON=\"CPU_FREQ_DEFAULT_GOV_PERFORMANCE\""),
            "the PC kernel check requires the performance governor"
        );
    }

    /// Writes an executable shell script.
    fn script(path: &Path, body: &str) {
        crate::os::fake_command::install(path, &format!("#!/bin/sh\n{body}\n"));
    }

    /// Runs the development launch script on a fake root where the hot
    /// launcher exits with `hot_code`, or with no hot launcher. Returns the
    /// lines the image's launcher and the hot launcher noted, and the log
    /// that svlogd got.
    fn dev_launch(name: &str, hot_code: Option<i32>) -> (Vec<String>, String) {
        let launch = os_dir().join("board/pc/dev-overlay/usr/libexec/neptron/launch");
        let dir = TempDir::create(&format!("devlaunch-{name}"));
        let root = &dir.0;
        let calls = root.join("calls");
        let note = format!("echo \"$0 $*\" >> {}", calls.display());
        script(&root.join("usr/bin/neptron-launch"), &note);
        std::fs::create_dir_all(root.join("usr/libexec/neptron")).unwrap();
        std::fs::write(root.join("usr/libexec/neptron/mesa-cache"), "").unwrap();
        if let Some(code) = hot_code {
            script(
                &root.join("state/hot/bin/neptron-launch"),
                &format!("{note}\necho \"usage: neptron-launch\" >&2\nexit {code}"),
            );
            script(&root.join("state/hot/bin/neptron"), "exit 0");
        }
        let bin = root.join("bin");
        script(&bin.join("svlogd"), "cat > \"$1/current\"");
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let out = std::process::Command::new("sh")
            .arg(&launch)
            .arg(root)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let r = root.display().to_string();
        let calls = std::fs::read_to_string(&calls)
            .unwrap_or_default()
            .lines()
            .map(|l| l.replace(&r, "ROOT"))
            .collect();
        let log = std::fs::read_to_string(root.join("state/log/neptron/current"))
            .unwrap()
            .replace(&r, "ROOT");
        (calls, log)
    }

    /// A launcher pushed to the hot folder before `--power` existed exits
    /// with the usage error code. The development launch script then
    /// starts the image's launcher, frontend and data once, with one line,
    /// so init does not start the old launcher again and again.
    #[test]
    fn the_dev_launch_falls_back_to_the_image_launcher_on_a_usage_error() {
        let image = "ROOT/usr/bin/neptron-launch --power -- ROOT/usr/bin/neptron --backend kms --data ROOT/usr/share/neptron";
        let hot = "ROOT/state/hot/bin/neptron-launch --power -- ROOT/state/hot/bin/neptron --backend kms --data ROOT/usr/share/neptron";
        let (calls, log) = dev_launch("usage", Some(2));
        assert_eq!(calls, [hot, image]);
        assert_eq!(
            log.matches("exited with the usage error code 2").count(),
            1,
            "{log}"
        );
        assert!(log.contains("usage: neptron-launch"), "{log}");
        for code in [0, 1] {
            let (calls, log) = dev_launch(&format!("code{code}"), Some(code));
            assert_eq!(calls, [hot], "exit {code} is no usage error");
            assert!(!log.contains("usage error"), "{log}");
        }
        let (calls, log) = dev_launch("image", None);
        assert_eq!(calls, [image]);
        assert!(!log.contains("usage error"), "{log}");
    }

    /// Runs check-kernel-config.sh on a fake output: `version` in the
    /// Buildroot config (none for no line), and a `.config` for each folder
    /// of `kernels` (version, text; no text for no file).
    fn check_kernel_config(
        name: &str,
        version: Option<&str>,
        kernels: &[(&str, Option<&str>)],
    ) -> std::process::Output {
        check_kernel_config_with(name, version, kernels, None)
    }

    /// Runs check-kernel-config.sh as [`check_kernel_config`] does, with
    /// `cmdline` as the file of the kernel command line (none for the
    /// grub.cfg of the board).
    fn check_kernel_config_with(
        name: &str,
        version: Option<&str>,
        kernels: &[(&str, Option<&str>)],
        cmdline: Option<&str>,
    ) -> std::process::Output {
        let script = os_dir().join("board/pc/check-kernel-config.sh");
        let dir = std::env::temp_dir().join(format!("xtask-kconfig-{name}-{}", std::process::id()));
        let build = dir.join("build");
        std::fs::create_dir_all(&build).unwrap();
        let br2 = dir.join("br2.config");
        let line = version.map_or(String::new(), |v| {
            format!("BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE=\"{v}\"\n")
        });
        std::fs::write(&br2, format!("BR2_x86_64=y\n{line}")).unwrap();
        for (kernel, text) in kernels {
            let folder = build.join(format!("linux-{kernel}"));
            std::fs::create_dir_all(&folder).unwrap();
            if let Some(text) = text {
                std::fs::write(folder.join(".config"), text).unwrap();
            }
        }
        let mut command = std::process::Command::new("sh");
        command.arg(&script).arg(&br2).arg(&build);
        if let Some(text) = cmdline {
            let file = dir.join("cmdline");
            std::fs::write(&file, text).unwrap();
            command.arg(&file);
        }
        let out = command.output().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        out
    }

    /// The kernel options of the packet filter of the network share.
    const FILTER_CONFIG: &str = "CONFIG_NETFILTER=y\nCONFIG_NETFILTER_XTABLES=y\n\
        CONFIG_NETFILTER_XTABLES_LEGACY=y\nCONFIG_IP_NF_IPTABLES=y\n\
        CONFIG_IP_NF_IPTABLES_LEGACY=y\nCONFIG_IP_NF_FILTER=y\n";

    /// The guest share must not be reachable over IPv6: the check fails
    /// on IPv6 built in, and on a module unless the command line turns
    /// IPv6 off.
    #[test]
    fn the_kernel_check_refuses_ipv6_unless_it_is_off() {
        let base = "CONFIG_SMB_SERVER=y\nCONFIG_ACPI=y\nCONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE=y\n\
            CONFIG_INPUT_PCSPKR=y\n";
        let run = |name: &str, ipv6: &str, cmdline: Option<&str>| {
            let text = format!("{base}{FILTER_CONFIG}{ipv6}");
            check_kernel_config_with(name, Some("6.18.63"), &[("6.18.63", Some(&text))], cmdline)
        };
        let off = run("ipv6off", "# CONFIG_IPV6 is not set\n", None);
        assert!(off.status.success(), "{off:?}");
        let absent = run("ipv6absent", "", None);
        assert!(absent.status.success(), "{absent:?}");
        let builtin = run(
            "ipv6y",
            "CONFIG_IPV6=y\n",
            Some("linux /bzImage ipv6.disable=1\n"),
        );
        assert!(
            !builtin.status.success(),
            "the command line cannot turn off a built-in IPv6 here"
        );
        assert!(
            String::from_utf8_lossy(&builtin.stderr).contains("CONFIG_IPV6 is built in"),
            "{builtin:?}"
        );
        let grub = run("ipv6grub", "CONFIG_IPV6=m\n", None);
        assert!(
            !grub.status.success(),
            "grub.cfg does not set ipv6.disable=1"
        );
        assert!(
            String::from_utf8_lossy(&grub.stderr).contains("CONFIG_IPV6 is a module"),
            "{grub:?}"
        );
        for (name, cmdline, ok) in [
            (
                "ipv6m",
                "\tlinux /bzImage root=x ipv6.disable=1 quiet\n",
                true,
            ),
            ("ipv6mend", "\tlinux /bzImage root=x ipv6.disable=1\n", true),
            ("ipv6mnone", "\tlinux /bzImage root=x quiet\n", false),
            ("ipv6mzero", "\tlinux /bzImage ipv6.disable=0\n", false),
            (
                "ipv6mcomment",
                "# ipv6.disable=1\n\tlinux /bzImage quiet\n",
                false,
            ),
            ("ipv6mpart", "\tlinux /bzImage xipv6.disable=1\n", false),
        ] {
            let out = run(name, "CONFIG_IPV6=m\n", Some(cmdline));
            assert_eq!(out.status.success(), ok, "{name}: {out:?}");
        }
    }

    #[test]
    fn the_kernel_check_reads_the_configured_kernel_and_every_mode_option() {
        let off = &format!(
            "# CONFIG_VT is not set\n# CONFIG_FB is not set\nCONFIG_DRM_I915=y\nCONFIG_SMB_SERVER=y\nCONFIG_ACPI=y\nCONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE=y\nCONFIG_INPUT_PCSPKR=y\n# CONFIG_SND_PCSP is not set\n{FILTER_CONFIG}"
        );
        let ok = check_kernel_config("off", Some("6.18.63"), &[("6.18.63", Some(off))]);
        assert!(ok.status.success(), "{ok:?}");
        let missing = check_kernel_config("missing", Some("6.18.63"), &[("6.18.63", None)]);
        assert!(!missing.status.success());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("is missing"));
        let no_version = check_kernel_config("noversion", None, &[("6.18.63", Some(off))]);
        assert!(!no_version.status.success());
        assert!(String::from_utf8_lossy(&no_version.stderr).contains("no kernel version"));
        let module = check_kernel_config(
            "module",
            Some("6.18.63"),
            &[("6.18.63", Some("CONFIG_DRM_SIMPLEDRM=m\n"))],
        );
        assert!(!module.status.success());
        assert!(String::from_utf8_lossy(&module.stderr).contains("CONFIG_DRM_SIMPLEDRM is on"));
        let builtin = check_kernel_config(
            "builtin",
            Some("6.18.63"),
            &[("6.18.63", Some("CONFIG_VT=y\nCONFIG_DRM_PANIC=y\n"))],
        );
        let text = String::from_utf8_lossy(&builtin.stderr).into_owned();
        assert!(!builtin.status.success());
        assert!(
            text.contains("CONFIG_VT is on") && text.contains("CONFIG_DRM_PANIC is on"),
            "{text}"
        );
        // An older kernel folder stays in a reused output: a clean old
        // configuration must not hide an option of the configured kernel.
        let stale = check_kernel_config(
            "stale",
            Some("6.18.63"),
            &[("6.18.62", Some(off)), ("6.18.63", Some("CONFIG_FB=y\n"))],
        );
        assert!(!stale.status.success());
        assert!(String::from_utf8_lossy(&stale.stderr).contains("CONFIG_FB is on"));
        let only_old = check_kernel_config("onlyold", Some("6.18.63"), &[("6.18.62", Some(off))]);
        assert!(
            !only_old.status.success(),
            "the configured kernel has no configuration"
        );
        for (name, text, fault) in [
            (
                "nosmb",
                "CONFIG_DRM_I915=y\n",
                "CONFIG_SMB_SERVER is not built in",
            ),
            (
                "smbmodule",
                "CONFIG_SMB_SERVER=m\n",
                "CONFIG_SMB_SERVER is not built in",
            ),
            (
                "noacpi",
                "CONFIG_SMB_SERVER=y\n# CONFIG_ACPI is not set\n",
                "CONFIG_ACPI is not built in",
            ),
            (
                "governor",
                "CONFIG_SMB_SERVER=y\nCONFIG_ACPI=y\n# CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE is not set\nCONFIG_CPU_FREQ_DEFAULT_GOV_USERSPACE=y\n",
                "CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE is not set",
            ),
            (
                "kerberos",
                "CONFIG_SMB_SERVER=y\nCONFIG_SMB_SERVER_KERBEROS5=y\n",
                "CONFIG_SMB_SERVER_KERBEROS5 is on",
            ),
            (
                "smb1",
                "CONFIG_SMB_SERVER=y\nCONFIG_SMB_INSECURE_SERVER=y\n",
                "CONFIG_SMB_INSECURE_SERVER is on",
            ),
            (
                "rdma",
                "CONFIG_SMB_SERVER=y\nCONFIG_SMB_SERVER_SMBDIRECT=y\n",
                "CONFIG_SMB_SERVER_SMBDIRECT is on",
            ),
            (
                "nofilter",
                "CONFIG_SMB_SERVER=y\n# CONFIG_NETFILTER is not set\n",
                "CONFIG_NETFILTER is not built in",
            ),
            (
                "nolegacy",
                "CONFIG_NETFILTER=y\nCONFIG_NETFILTER_XTABLES=y\nCONFIG_IP_NF_IPTABLES=y\n",
                "CONFIG_NETFILTER_XTABLES_LEGACY is not built in",
            ),
            (
                "filtermodule",
                "CONFIG_IP_NF_FILTER=m\n",
                "CONFIG_IP_NF_FILTER is not built in",
            ),
        ] {
            let out = check_kernel_config(name, Some("6.18.63"), &[("6.18.63", Some(text))]);
            assert!(!out.status.success(), "{name}");
            let text = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(text.contains(fault), "{name}: {text}");
        }
        // The PC speaker plays the beep of the recovery hold: it must be
        // built in, and the ALSA driver that takes its device must be off.
        // Each case is the good configuration with one change, so the
        // fault is the only line.
        let speaker = |option: &str| off.replace("CONFIG_INPUT_PCSPKR=y\n", option);
        for (name, text, fault) in [
            (
                "nospeaker",
                speaker(""),
                "CONFIG_INPUT_PCSPKR is not built in",
            ),
            (
                "speakeroff",
                speaker("# CONFIG_INPUT_PCSPKR is not set\n"),
                "CONFIG_INPUT_PCSPKR is not built in",
            ),
            (
                "speakermodule",
                speaker("CONFIG_INPUT_PCSPKR=m\n"),
                "CONFIG_INPUT_PCSPKR is not built in",
            ),
            (
                "pcspbuiltin",
                off.replace("# CONFIG_SND_PCSP is not set\n", "CONFIG_SND_PCSP=y\n"),
                "CONFIG_SND_PCSP is on",
            ),
            (
                "pcspmodule",
                off.replace("# CONFIG_SND_PCSP is not set\n", "CONFIG_SND_PCSP=m\n"),
                "CONFIG_SND_PCSP is on",
            ),
        ] {
            let out =
                check_kernel_config(name, Some("6.18.63"), &[("6.18.63", Some(text.as_str()))]);
            assert!(!out.status.success(), "{name}");
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(stderr.lines().count(), 1, "{name}: {stderr}");
            assert!(stderr.contains(fault), "{name}: {stderr}");
            assert!(
                stderr.contains("the beep of the recovery hold"),
                "{name}: {stderr}"
            );
        }
    }

    /// The core packages, their make prefix, and the core name of their
    /// library `<core>_libretro.so`.
    const CORE_PACKAGES: [(&str, &str, &str); 7] = [
        ("libretro-fceumm", "LIBRETRO_FCEUMM", "fceumm"),
        ("libretro-snes9x", "LIBRETRO_SNES9X", "snes9x"),
        (
            "libretro-genesis-plus-gx",
            "LIBRETRO_GENESIS_PLUS_GX",
            "genesis_plus_gx",
        ),
        ("libretro-fbneo", "LIBRETRO_FBNEO", "fbneo"),
        (
            "libretro-pcsx-rearmed",
            "LIBRETRO_PCSX_REARMED",
            "pcsx_rearmed",
        ),
        (
            "libretro-beetle-psx-hw",
            "LIBRETRO_BEETLE_PSX_HW",
            "mednafen_psx_hw",
        ),
        ("libretro-flycast", "LIBRETRO_FLYCAST", "flycast"),
    ];

    /// The cores of one machine only (OP-118), by make prefix, with the
    /// targets that build them. The aarch64 test image holds Beetle PSX HW
    /// too, for its trace. Every other core is on every target.
    const MACHINE_CORES: [(&str, &[Arch]); 2] = [
        ("LIBRETRO_PCSX_REARMED", &[Arch::Aarch64]),
        ("LIBRETRO_BEETLE_PSX_HW", &[Arch::Aarch64, Arch::X86_64]),
    ];

    /// The cores that have a file in `data/cores`, by the id of the file
    /// and the core name of its library.
    const CORES_WITH_DATA: [(&str, &str); 7] = [
        ("fceumm", "fceumm"),
        ("snes9x", "snes9x"),
        ("genesis_plus_gx", "genesis_plus_gx"),
        ("fbneo", "fbneo"),
        ("pcsx_rearmed", "pcsx_rearmed"),
        ("beetle_psx_hw", "mednafen_psx_hw"),
        ("flycast", "flycast"),
    ];

    #[test]
    fn both_targets_build_every_core() {
        for arch in [Arch::Aarch64, Arch::X86_64] {
            let options = defconfig(arch);
            for (_, prefix, _) in CORE_PACKAGES {
                let name = format!("BR2_PACKAGE_{prefix}");
                let wanted = MACHINE_CORES
                    .iter()
                    .find(|(p, _)| *p == prefix)
                    .is_none_or(|(_, arches)| arches.contains(&arch));
                let value = options.get(&name).map(String::as_str);
                if wanted {
                    assert_eq!(value, Some("y"), "{name} on {arch:?}");
                } else {
                    assert_eq!(value, None, "{name} on {arch:?}");
                }
            }
        }
        let menu = std::fs::read_to_string(os_dir().join("Config.in")).unwrap();
        for (package, _, _) in CORE_PACKAGES {
            assert!(
                menu.contains(&format!("package/{package}/Config.in")),
                "{package}"
            );
        }
    }

    #[test]
    fn each_core_is_pinned_hashed_and_installed_under_its_library_name() {
        for (package, prefix, core) in CORE_PACKAGES {
            let dir = os_dir().join("package").join(package);
            let mk = std::fs::read_to_string(dir.join(format!("{package}.mk"))).unwrap();
            let version = mk
                .lines()
                .find_map(|l| l.strip_prefix(&format!("{prefix}_VERSION = ")))
                .unwrap();
            assert!(
                version.len() == 40 && version.bytes().all(|b| b.is_ascii_hexdigit()),
                "{package}: {version} is not a commit"
            );
            let hashes = std::fs::read_to_string(dir.join(format!("{package}.hash"))).unwrap();
            let tarball = format!("{package}-{version}.tar.gz");
            let pinned = hashes.lines().any(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == tarball
            });
            assert!(pinned, "{package}: no sha256 for {tarball}");
            let files = licence_files(&mk, prefix);
            assert!(!files.is_empty(), "{package}: no licence file");
            for file in files {
                assert!(
                    hashes.lines().any(|l| l.ends_with(&format!("  {file}"))),
                    "{package}: no hash for the licence file {file}"
                );
            }
            let library = format!("{core}_libretro.so");
            assert!(
                mk.contains(&format!("$(TARGET_DIR)/usr/lib/libretro/{library}")),
                "{package}"
            );
        }
    }

    /// `text` with each `$(NAME_VERSION)` that `mk` sets on a line
    /// `NAME_VERSION = value` put in its place.
    fn expand_versions(mk: &str, text: &str) -> String {
        mk.lines()
            .filter_map(|l| l.split_once(" = "))
            .filter(|(name, _)| name.ends_with("_VERSION"))
            .fold(text.to_owned(), |out, (name, value)| {
                out.replace(&format!("$({name})"), value)
            })
    }

    #[test]
    fn each_extra_download_of_a_core_is_pinned_and_hashed() {
        let mut seen = 0;
        for (package, prefix, _) in CORE_PACKAGES {
            let dir = os_dir().join("package").join(package);
            let mk = std::fs::read_to_string(dir.join(format!("{package}.mk"))).unwrap();
            let hashes = std::fs::read_to_string(dir.join(format!("{package}.hash"))).unwrap();
            for url in mk_words(&mk, &format!("{prefix}_EXTRA_DOWNLOADS = ")) {
                seen += 1;
                let url = expand_versions(&mk, &url);
                let file = url.rsplit('/').next().unwrap();
                let commit = file
                    .strip_suffix(".tar.gz")
                    .and_then(|stem| stem.rsplit('-').next())
                    .unwrap_or_else(|| panic!("{package}: {url} is not a tar.gz"));
                assert!(
                    commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
                    "{package}: {url} is not at a commit"
                );
                assert!(url.starts_with("https://github.com/"), "{package}: {url}");
                assert!(
                    url.contains(&format!("/archive/{commit}/")),
                    "{package}: {url}"
                );
                let hashed = hashes.lines().any(|l| {
                    let f: Vec<&str> = l.split_whitespace().collect();
                    f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == file
                });
                assert!(hashed, "{package}: no sha256 for {file}");
                assert!(
                    mk.lines().any(|l| l.contains("_EXTRACT_SUBMODULE,")
                        && expand_versions(&mk, l).contains(file)),
                    "{package}: no hook extracts {file}"
                );
            }
        }
        assert!(seen >= 5, "the Flycast submodules are extra downloads");
    }

    /// Where the community gamepad database is in the image, as the
    /// frontend reads it (`COMMUNITY_MAPPING_FILE` of `neptron-input`).
    const GAMECONTROLLERDB_FILE: &str = "/usr/share/sdl-gamecontrollerdb/gamecontrollerdb.txt";

    #[test]
    fn every_image_ships_the_pinned_community_gamepad_database() {
        for name in [
            "neptron_pc_x86_64_defconfig",
            "neptron_qemu_aarch64_defconfig",
            "neptron_rpi_arm64_defconfig",
        ] {
            let text = std::fs::read_to_string(os_dir().join("configs").join(name)).unwrap();
            let options = parse(&text);
            assert_eq!(
                options
                    .get("BR2_PACKAGE_SDL_GAMECONTROLLERDB")
                    .map(String::as_str),
                Some("y"),
                "{name}"
            );
        }
        let menu = std::fs::read_to_string(os_dir().join("Config.in")).unwrap();
        assert!(menu.contains("package/sdl-gamecontrollerdb/Config.in"));

        let dir = os_dir().join("package/sdl-gamecontrollerdb");
        let mk = std::fs::read_to_string(dir.join("sdl-gamecontrollerdb.mk")).unwrap();
        let version = mk
            .lines()
            .find_map(|l| l.strip_prefix("SDL_GAMECONTROLLERDB_VERSION = "))
            .unwrap();
        assert!(
            version.len() == 40 && version.bytes().all(|b| b.is_ascii_hexdigit()),
            "{version} is not a commit"
        );
        let hashes = std::fs::read_to_string(dir.join("sdl-gamecontrollerdb.hash")).unwrap();
        let tarball = format!("sdl-gamecontrollerdb-{version}.tar.gz");
        assert!(
            hashes.lines().any(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                f.len() == 3 && f[0] == "sha256" && f[1].len() == 64 && f[2] == tarball
            }),
            "no sha256 for {tarball}"
        );
        assert!(mk.contains("SDL_GAMECONTROLLERDB_LICENSE = Zlib\n"));
        let files = licence_files(&mk, "SDL_GAMECONTROLLERDB");
        assert_eq!(files, ["LICENSE"]);
        assert!(hashes.lines().any(|l| l.ends_with("  LICENSE")));

        assert!(mk.contains(&format!("$(TARGET_DIR){GAMECONTROLLERDB_FILE}")));
        let input = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../crates/neptron-input/src/mapping_file.rs"),
        )
        .unwrap();
        assert!(input.contains(&format!("\"{GAMECONTROLLERDB_FILE}\"")));
        for board in ["pc", "rpi"] {
            let notes =
                std::fs::read_to_string(os_dir().join("board").join(board).join("LICENCES.txt"))
                    .unwrap();
            assert!(
                notes.contains(version),
                "{board}: LICENCES.txt names another pin"
            );
        }
    }

    /// Runs check-gamecontrollerdb.sh on a fake output: the package on or
    /// off in the Buildroot config, and the database file (none for no
    /// file).
    fn check_gamecontrollerdb(name: &str, enabled: bool, db: Option<&str>) -> std::process::Output {
        let script = os_dir().join("board/common/check-gamecontrollerdb.sh");
        let dir = TempDir::create(&format!("gcdb-{name}"));
        let target = dir.0.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let br2 = dir.0.join("br2.config");
        let line = if enabled {
            "BR2_PACKAGE_SDL_GAMECONTROLLERDB=y\n"
        } else {
            "# BR2_PACKAGE_SDL_GAMECONTROLLERDB is not set\n"
        };
        std::fs::write(&br2, format!("BR2_x86_64=y\n{line}")).unwrap();
        if let Some(text) = db {
            let file = target.join(GAMECONTROLLERDB_FILE.trim_start_matches('/'));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        std::process::Command::new("sh")
            .arg(&script)
            .arg(&br2)
            .arg(&target)
            .output()
            .unwrap()
    }

    #[test]
    fn the_image_check_fails_for_the_gamepad_database_package_with_no_file() {
        let line = "03000000aaaa0000bbbb000000000000,Pad,a:b0,platform:Linux,\n";
        let missing = check_gamecontrollerdb("missing", true, None);
        assert!(!missing.status.success());
        assert!(
            String::from_utf8_lossy(&missing.stderr).contains("sdl-gamecontrollerdb"),
            "{missing:?}"
        );
        assert!(
            !check_gamecontrollerdb("empty", true, Some(""))
                .status
                .success()
        );
        assert!(
            check_gamecontrollerdb("both", true, Some(line))
                .status
                .success()
        );
        assert!(check_gamecontrollerdb("off", false, None).status.success());
        let post_build =
            std::fs::read_to_string(os_dir().join("board/common/post-build.sh")).unwrap();
        assert!(post_build.contains(
            "\"$(dirname \"$0\")/check-gamecontrollerdb.sh\" \"$BR2_CONFIG\" \"$target\""
        ));
    }

    #[test]
    fn each_core_with_data_names_the_library_of_its_package() {
        for (core, stem) in CORES_WITH_DATA {
            assert!(
                CORE_PACKAGES.iter().any(|(_, _, c)| *c == stem),
                "{core} has no package"
            );
            let data = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../data/cores")
                .join(format!("{core}.toml"));
            let data = std::fs::read_to_string(data).unwrap();
            let library = format!("{stem}_libretro.so");
            assert!(data.contains(&format!("library = \"{library}\"")), "{core}");
        }
    }

    /// The files of `<PREFIX>_LICENSE_FILES`, which may continue over
    /// lines that end with a backslash.
    fn licence_files(mk: &str, prefix: &str) -> Vec<String> {
        mk_words(mk, &format!("{prefix}_LICENSE_FILES = "))
    }

    /// The words of the value that follows `key` at the start of a line,
    /// which may continue over lines that end with a backslash.
    fn mk_words(mk: &str, key: &str) -> Vec<String> {
        let mut lines = mk.lines().skip_while(|l| !l.starts_with(key));
        let mut files = Vec::new();
        let mut line = lines.next().map(|l| &l[key.len()..]);
        while let Some(text) = line {
            let (text, more) = match text.trim_end().strip_suffix('\\') {
                Some(head) => (head, true),
                None => (text, false),
            };
            files.extend(text.split_whitespace().map(str::to_owned));
            line = if more { lines.next() } else { None };
        }
        files
    }

    #[test]
    fn every_external_path_exists() {
        for arch in [Arch::Aarch64, Arch::X86_64] {
            for (name, value) in defconfig(arch) {
                for part in value.split_whitespace() {
                    if let Some(rel) = part.strip_prefix("$(BR2_EXTERNAL_NEPTRON_PATH)/") {
                        let path = os_dir().join(rel);
                        assert!(path.exists(), "{name}: {} is missing", path.display());
                    }
                }
            }
        }
    }
}
