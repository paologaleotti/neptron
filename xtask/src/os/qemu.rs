//! `cargo xtask qemu`: the arguments, and the QEMU command line they give.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::host::Accel;
use super::{Arch, OsError};

/// Guest memory, in MiB. The machine runs one guest at a time with 2 GB.
pub const GUEST_MEMORY_MIB: u32 = 2048;
/// Guest CPUs.
pub const GUEST_CPUS: u32 = 2;
/// The 9p mount tag of the shared host directory. The guest init script
/// mounts it at `/mnt/host`.
pub const SHARE_TAG: &str = "neptron";
/// The firmware config entry that carries the script to run.
pub const RUN_ENTRY: &str = "opt/neptron/run";
/// The firmware config entry that carries the boot check script. The guest
/// runs it while the launcher runs, not instead of it.
pub const CHECK_ENTRY: &str = "opt/neptron/check";
/// The firmware config entry that carries the nonce of the run markers.
pub const NONCE_ENTRY: &str = "opt/neptron/nonce";
/// The firmware config entry that carries the guest deadline, in seconds.
pub const TIMEOUT_ENTRY: &str = "opt/neptron/timeout";
/// Time the host adds to the guest deadline for the boot and the shutdown.
pub const HOST_MARGIN: Duration = Duration::from_secs(30);

/// What `cargo xtask qemu` does in the guest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// Boot to the console shell for a person at the terminal.
    Interactive,
    /// Run a command line, given as separate words.
    Command(Vec<String>),
    /// Run a shell script file from the host.
    Script(PathBuf),
}

/// The arguments of `cargo xtask qemu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QemuArgs {
    /// The target to boot.
    pub arch: Arch,
    /// An images directory that replaces the build output.
    pub images: Option<PathBuf>,
    /// The longest time the command may run in the guest.
    pub timeout: Duration,
    /// A host directory to share read-only at `/mnt/host`.
    pub share: Option<PathBuf>,
    /// A disk image that the BIOS boots as a USB stick, with the writes
    /// kept in the file. x86-64 only.
    pub disk: Option<PathBuf>,
    /// A host port on 127.0.0.1 that QEMU forwards to port 22 of the
    /// guest, on an emulated Ethernet card with user networking.
    pub ssh_port: Option<u16>,
    /// An emulated Ethernet card with user networking, no forwarded port
    /// and no route out of the guest (`restrict=on`); the DHCP server of
    /// QEMU still answers. `ssh_port` gives a card too.
    pub nic: bool,
    /// Run the command beside the launcher (the boot check entry), not
    /// instead of it.
    pub beside_launcher: bool,
    /// What to do in the guest.
    pub job: Job,
}

impl QemuArgs {
    /// Parses `[--arch A] [--images DIR] [--timeout SECS] [--share DIR]
    /// [--disk FILE] [--ssh-port PORT] [--beside-launcher]
    /// [--script FILE | -- command...]`.
    pub fn parse(args: &[&str], default_arch: Arch) -> Result<Self, OsError> {
        let mut out = Self {
            arch: default_arch,
            images: None,
            timeout: DEFAULT_TIMEOUT,
            share: None,
            disk: None,
            ssh_port: None,
            nic: false,
            beside_launcher: false,
            job: Job::Interactive,
        };
        let mut it = args.iter();
        while let Some(&arg) = it.next() {
            let mut value = || {
                it.next()
                    .copied()
                    .ok_or_else(|| OsError::Usage(format!("{arg} needs a value")))
            };
            match arg {
                "--arch" => out.arch = Arch::parse(value()?)?,
                "--images" => out.images = Some(PathBuf::from(value()?)),
                "--share" => out.share = Some(PathBuf::from(value()?)),
                "--disk" => out.disk = Some(PathBuf::from(value()?)),
                "--ssh-port" => {
                    let text = value()?;
                    out.ssh_port = Some(match text.parse::<u16>() {
                        Ok(port) if port > 0 => port,
                        _ => {
                            return Err(OsError::BadNumber {
                                flag: "--ssh-port",
                                value: text.to_owned(),
                            });
                        }
                    });
                }
                "--beside-launcher" => {
                    out.beside_launcher = true;
                    continue;
                }
                "--timeout" => {
                    let text = value()?;
                    match text.parse::<u64>() {
                        Ok(secs) if secs > 0 => out.timeout = Duration::from_secs(secs),
                        _ => {
                            return Err(OsError::BadNumber {
                                flag: "--timeout",
                                value: text.to_owned(),
                            });
                        }
                    }
                }
                "--script" => out.set_job(Job::Script(PathBuf::from(value()?)))?,
                "--" => {
                    let words: Vec<String> = it.map(|s| (*s).to_owned()).collect();
                    if words.is_empty() {
                        return Err(OsError::Usage("no command after --".to_owned()));
                    }
                    out.set_job(Job::Command(words))?;
                    break;
                }
                other => return Err(OsError::Usage(format!("unknown argument {other:?}"))),
            }
        }
        Ok(out)
    }

    fn set_job(&mut self, job: Job) -> Result<(), OsError> {
        if self.job != Job::Interactive {
            return Err(OsError::Usage(
                "give either --script or a command after --, not both".to_owned(),
            ));
        }
        self.job = job;
        Ok(())
    }
}

/// A command run: what the guest gets through the firmware config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestJob {
    /// The firmware config entry of the script: [`RUN_ENTRY`] or
    /// [`CHECK_ENTRY`].
    pub entry: &'static str,
    /// The script file that the guest runs.
    pub script: PathBuf,
    /// The nonce that the guest puts in its markers.
    pub nonce: String,
    /// The guest stops the command after this many seconds and powers off.
    pub timeout_secs: u64,
}

/// How the guest boots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boot {
    /// QEMU loads the kernel of the images directory, and the root
    /// filesystem `rootfs.ext4` is a virtio disk.
    Kernel,
    /// The firmware boots a disk image from a USB stick on an xHCI
    /// controller, as a PC boots the image. x86-64 only.
    UsbDisk {
        /// The disk image.
        image: PathBuf,
        /// The firmware.
        firmware: Firmware,
        /// Keep the writes of the guest in the image. Only for a copy:
        /// every other boot runs in snapshot mode.
        keep_writes: bool,
    },
}

/// The firmware of a disk boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Firmware {
    /// The default BIOS of QEMU (SeaBIOS).
    Bios,
    /// UEFI (EDK II): the code and the variable store flash images.
    Uefi {
        /// The code flash image, read-only.
        code: PathBuf,
        /// The variable store flash image. `-snapshot` keeps it unchanged.
        vars: PathBuf,
    },
}

/// Everything QEMU needs for one boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QemuPlan {
    /// The target.
    pub arch: Arch,
    /// How the guest CPU runs.
    pub accel: Accel,
    /// The directory with the kernel and `rootfs.ext4`.
    pub images: PathBuf,
    /// How the guest boots.
    pub boot: Boot,
    /// The command run, or `None` for an interactive boot.
    pub job: Option<GuestJob>,
    /// The host directory shared over 9p.
    pub share: Option<PathBuf>,
    /// The host port forwarded to SSH in the guest.
    pub ssh_port: Option<u16>,
    /// An Ethernet card with user networking and no route out when
    /// `ssh_port` is `None`.
    pub nic: bool,
}

impl QemuPlan {
    /// The QEMU arguments, without the program name.
    pub fn args(&self) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        let mut push = |items: &[&str]| a.extend(items.iter().map(|s| (*s).to_owned()));
        let cpu = match self.accel {
            Accel::Hvf | Accel::Kvm => "host",
            Accel::Tcg => "max",
        };
        let (machine, blk_device) = match self.arch {
            Arch::Aarch64 => ("virt", "virtio-blk-device"),
            Arch::X86_64 => ("q35", "virtio-blk-pci"),
        };
        push(&[
            "-machine",
            machine,
            "-accel",
            self.accel.name(),
            "-cpu",
            cpu,
        ]);
        push(&["-smp", &GUEST_CPUS.to_string()]);
        push(&["-m", &GUEST_MEMORY_MIB.to_string()]);
        match &self.boot {
            Boot::Kernel => {
                push(&[
                    "-kernel",
                    &path_str(&self.images.join(self.arch.kernel_image())),
                ]);
                push(&["-append", &self.kernel_cmdline()]);
                let drive = format!(
                    "file={},if=none,format=raw,id=root",
                    path_str(&self.images.join(ROOTFS))
                );
                push(&[
                    "-drive",
                    &drive,
                    "-device",
                    &format!("{blk_device},drive=root"),
                ]);
            }
            Boot::UsbDisk {
                image, firmware, ..
            } => {
                if let Firmware::Uefi { code, vars } = firmware {
                    let code = format!(
                        "if=pflash,format=raw,unit=0,readonly=on,file={}",
                        path_str(code)
                    );
                    let vars = format!("if=pflash,format=raw,unit=1,file={}", path_str(vars));
                    push(&["-drive", &code, "-drive", &vars]);
                }
                let drive = format!("file={},if=none,format=raw,id=usb", path_str(image));
                push(&[
                    "-drive",
                    &drive,
                    "-device",
                    "qemu-xhci,id=xhci",
                    "-device",
                    "usb-storage,bus=xhci.0,drive=usb,bootindex=0",
                ]);
            }
        }
        // The base image stays unchanged: guest writes go to a temporary
        // overlay, unless the run asks to keep them in its copy.
        let keep_writes = matches!(
            self.boot,
            Boot::UsbDisk {
                keep_writes: true,
                ..
            }
        );
        if !keep_writes {
            push(&["-snapshot"]);
        }
        match (self.ssh_port, self.nic) {
            (Some(port), _) => push(&[
                "-nic",
                &format!("user,model=e1000e,hostfwd=tcp:127.0.0.1:{port}-:22"),
            ]),
            (None, true) => push(&["-nic", "user,model=e1000e,restrict=on"]),
            (None, false) => push(&["-nic", "none"]),
        }
        push(&["-no-reboot"]);
        // Without a display card vkms is the only DRM device, card0. The q35
        // machine adds a VGA card unless it is told not to.
        push(&["-vga", "none"]);
        match &self.job {
            None => push(&["-nographic"]),
            Some(job) => {
                push(&["-display", "none"]);
                push(&["-serial", "stdio", "-monitor", "none"]);
                let entries = [
                    format!("name={},file={}", job.entry, path_str(&job.script)),
                    format!("name={NONCE_ENTRY},string={}", job.nonce),
                    format!("name={TIMEOUT_ENTRY},string={}", job.timeout_secs),
                ];
                for entry in &entries {
                    push(&["-fw_cfg", entry]);
                }
            }
        }
        if let Some(share) = &self.share {
            let fs = format!(
                "local,path={},mount_tag={SHARE_TAG},security_model=none,readonly=on",
                path_str(share)
            );
            push(&["-virtfs", &fs]);
        }
        a
    }

    /// The kernel command line of a direct-kernel boot.
    pub fn kernel_cmdline(&self) -> String {
        kernel_cmdline(self.arch)
    }
}

/// The kernel command line of a direct-kernel boot of `arch`. `panic=-1`
/// turns a panic into a reboot, and `-no-reboot` turns that into a QEMU
/// exit, so a failed boot ends at once. The x86-64 line has
/// `mitigations=off`, as the GRUB line of the PC image has, so a run has
/// the speed of the product.
pub fn kernel_cmdline(arch: Arch) -> String {
    let base = format!(
        "root=/dev/vda rootwait console={} quiet panic=-1",
        arch.console()
    );
    match arch {
        Arch::Aarch64 => base,
        Arch::X86_64 => format!("{base} mitigations=off"),
    }
}

/// Whether `word` of a kernel command line turns a CPU protection of Linux
/// off or changes it. The list holds every switch that `mitigations=off`
/// stands for in `Documentation/admin-guide/kernel-parameters.txt` of
/// Linux 6.18, on every architecture, plus `mitigations=` itself and the
/// other switches of a CPU protection: `pti=`, `spectre_v2=`, `tsa=`,
/// `tsx=`, `l1d_flush=`, `kvm-intel.vmentry_l1d_flush=`, `ibt=`, `nosmt`,
/// `arm64.nopauth` and `arm64.nobti`.
#[cfg(test)]
pub(crate) fn is_mitigation_switch(word: &str) -> bool {
    const WORDS: [&str; 10] = [
        "nosmt",
        "arm64.nopauth",
        "arm64.nobti",
        "nopti",
        "nospectre_v1",
        "nospectre_v2",
        "nospectre_bhb",
        "nospec_store_bypass_disable",
        "no_entry_flush",
        "no_uaccess_flush",
    ];
    const PREFIXES: [&str; 27] = [
        "mitigations=",
        "pti=",
        "kpti=",
        "spectre_v2=",
        "spectre_v2_user=",
        "spectre_bhi=",
        "spec_store_bypass_disable=",
        "spec_rstack_overflow=",
        "retbleed=",
        "l1tf=",
        "l1d_flush=",
        "mds=",
        "tsx_async_abort=",
        "mmio_stale_data=",
        "srbds=",
        "gather_data_sampling=",
        "reg_file_data_sampling=",
        "indirect_target_selection=",
        "tsa=",
        "vmscape=",
        "kvm.nx_huge_pages=",
        "ssbd=",
        "nobp=",
        "tsx=",
        "kvm-intel.vmentry_l1d_flush=",
        "ibt=",
        "nosmt=",
    ];
    WORDS.contains(&word) || PREFIXES.iter().any(|p| word.starts_with(p))
}

/// The script that runs `words` as one command in the guest shell.
pub fn command_script(words: &[String]) -> String {
    let quoted: Vec<String> = words.iter().map(|w| shell_quote(w)).collect();
    format!("{}\n", quoted.join(" "))
}

/// The guest script of a run with a host share: the share guard of
/// `nonce` when `share` is set, then `body`.
pub fn guest_script(share: bool, nonce: &str, body: &str) -> String {
    if share {
        format!("{}{body}", share_guard(nonce))
    } else {
        body.to_owned()
    }
}

/// The lines that stop a guest script before its body when the host share
/// is not mounted at `/mnt/host`. They print the [`NO_SHARE`] marker with
/// `nonce` and the fault. The test is on the mount table, not on a path in
/// the share: a program that is missing in a mounted share is a fault of
/// the check, not of the image.
///
/// [`NO_SHARE`]: super::transcript::NO_SHARE
pub fn share_guard(nonce: &str) -> String {
    share_guard_at(nonce, super::trace::GUEST_SHARE, "/proc/mounts")
}

/// Quotes `word` for a POSIX shell.
pub fn shell_quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The root filesystem image in the images directory.
pub const ROOTFS: &str = "rootfs.ext4";

/// Long enough for a test program; `--timeout` raises it.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

fn share_guard_at(nonce: &str, mount_point: &str, mounts: &str) -> String {
    use super::transcript::{NO_SHARE, ShareFault};
    let dir = shell_quote(mount_point);
    let mounts = shell_quote(mounts);
    let tag = shell_quote(SHARE_TAG);
    let missing = ShareFault::NoMountPoint.name();
    let unmounted = ShareFault::NotMounted.name();
    format!(
        r#"if [ ! -d {dir} ]; then
	echo "{NO_SHARE} {nonce} {missing}"
	exit 1
fi
if ! awk -v tag={tag} -v dir={dir} '$1 == tag && $2 == dir && $3 == "9p" {{ found = 1 }} END {{ exit !found }}' {mounts} 2>/dev/null; then
	echo "{NO_SHARE} {nonce} {unmounted}"
	exit 1
fi
"#
    )
}

/// QEMU splits option values on commas, so a comma in a path is doubled.
fn path_str(path: &Path) -> String {
    path.display().to_string().replace(',', ",,")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(arch: Arch, accel: Accel, run: bool) -> QemuPlan {
        QemuPlan {
            arch,
            accel,
            images: PathBuf::from("/img"),
            boot: Boot::Kernel,
            job: run.then(|| GuestJob {
                entry: RUN_ENTRY,
                script: PathBuf::from("/tmp/run.sh"),
                nonce: "0123456789abcdef".to_owned(),
                timeout_secs: 120,
            }),
            share: None,
            ssh_port: None,
            nic: false,
        }
    }

    fn joined(p: &QemuPlan) -> String {
        p.args().join(" ")
    }

    #[test]
    fn no_arguments_is_an_interactive_boot() {
        let a = QemuArgs::parse(&[], Arch::Aarch64).unwrap();
        assert_eq!(a.job, Job::Interactive);
        assert_eq!(a.timeout, Duration::from_secs(120));
    }

    #[test]
    fn command_after_double_dash_keeps_its_words() {
        let a = QemuArgs::parse(
            &[
                "--arch",
                "x86_64",
                "--timeout",
                "30",
                "--",
                "ls",
                "-l",
                "--",
                "x",
            ],
            Arch::Aarch64,
        )
        .unwrap();
        assert_eq!(a.arch, Arch::X86_64);
        assert_eq!(a.timeout, Duration::from_secs(30));
        assert_eq!(
            a.job,
            Job::Command(vec!["ls".into(), "-l".into(), "--".into(), "x".into()])
        );
    }

    #[test]
    fn bad_arguments_are_rejected() {
        for bad in [
            &["--timeout", "0"][..],
            &["--timeout"],
            &["--"],
            &["--script", "a.sh", "--", "ls"],
            &["--bogus"],
        ] {
            assert!(QemuArgs::parse(bad, Arch::Aarch64).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn aarch64_on_a_mac_uses_hvf_and_virtio_mmio() {
        let s = joined(&plan(Arch::Aarch64, Accel::Hvf, true));
        assert!(
            s.starts_with("-machine virt -accel hvf -cpu host -smp 2 -m 2048"),
            "{s}"
        );
        assert!(s.contains("-kernel /img/Image"), "{s}");
        assert!(s.contains("-device virtio-blk-device,drive=root"), "{s}");
        assert!(
            s.contains("console=ttyAMA0 quiet panic=-1 -drive file=/img/rootfs.ext4"),
            "{s}"
        );
    }

    #[test]
    fn x86_64_without_kvm_is_emulated_on_q35() {
        let s = joined(&plan(Arch::X86_64, Accel::Tcg, true));
        assert!(s.starts_with("-machine q35 -accel tcg -cpu max"), "{s}");
        assert!(s.contains("-kernel /img/bzImage"), "{s}");
        assert!(s.contains("virtio-blk-pci,drive=root"), "{s}");
        assert!(s.contains("console=ttyS0"), "{s}");
        assert!(s.contains("-vga none"), "{s}");
    }

    /// A direct-kernel run of x86-64 has the CPU protections of the PC
    /// image: off. The aarch64 line keeps the choice of its kernel.
    #[test]
    fn only_the_x86_64_direct_line_turns_the_mitigations_off() {
        let x86 = kernel_cmdline(Arch::X86_64);
        let words: std::collections::BTreeSet<&str> = x86.split_whitespace().collect();
        let expected: std::collections::BTreeSet<&str> = [
            "root=/dev/vda",
            "rootwait",
            "console=ttyS0",
            "quiet",
            "panic=-1",
            "mitigations=off",
        ]
        .into_iter()
        .collect();
        assert_eq!(words, expected, "{x86}");
        let arm = kernel_cmdline(Arch::Aarch64);
        assert!(!arm.split_whitespace().any(is_mitigation_switch), "{arm}");
        let s = joined(&plan(Arch::X86_64, Accel::Tcg, true));
        assert!(s.contains("panic=-1 mitigations=off"), "{s}");
    }

    #[test]
    fn the_mitigation_switches_are_known_and_other_words_are_not() {
        for word in [
            "mitigations=off",
            "nopti",
            "retbleed=stuff",
            "spectre_v2=retpoline",
            "mds=off",
            "tsa=off",
            "tsx=on",
            "tsx_async_abort=off",
            "kvm-intel.vmentry_l1d_flush=never",
            "ibt=off",
            "nosmt",
            "nosmt=force",
            "arm64.nopauth",
            "arm64.nobti",
        ] {
            assert!(is_mitigation_switch(word), "{word}");
        }
        for word in [
            "quiet",
            "panic=10",
            "usbcore.old_scheme_first=1",
            "root=/dev/vda",
        ] {
            assert!(!is_mitigation_switch(word), "{word}");
        }
    }

    #[test]
    fn a_run_passes_the_script_and_never_changes_the_image() {
        let s = joined(&plan(Arch::Aarch64, Accel::Hvf, true));
        assert!(s.contains("-snapshot"), "{s}");
        assert!(s.contains("-no-reboot"), "{s}");
        assert!(s.contains("-serial stdio -monitor none"), "{s}");
        assert!(
            s.contains("-fw_cfg name=opt/neptron/run,file=/tmp/run.sh"),
            "{s}"
        );
        assert!(
            s.contains("-fw_cfg name=opt/neptron/nonce,string=0123456789abcdef"),
            "{s}"
        );
        assert!(
            s.contains("-fw_cfg name=opt/neptron/timeout,string=120"),
            "{s}"
        );
        assert!(!s.contains("-nographic"), "{s}");
    }

    #[test]
    fn an_interactive_boot_has_the_console_on_the_terminal() {
        let s = joined(&plan(Arch::Aarch64, Accel::Hvf, false));
        assert!(s.contains("-nographic"), "{s}");
        assert!(s.contains("-vga none"), "{s}");
        assert!(!s.contains("-fw_cfg"), "{s}");
    }

    /// Runs the share guard of a fake mount point and mount table, then
    /// `body`, under the `sh` of this machine. Returns the exit status and
    /// the standard output.
    fn guarded(root: &Path, mounts: &str, body: &str) -> (bool, String) {
        let table = root.join("mounts");
        std::fs::write(&table, mounts).unwrap();
        let share = root.join("host");
        let mut script = share_guard_at(
            "0123456789abcdef",
            &share.display().to_string(),
            &table.display().to_string(),
        );
        script.push_str(&body.replace("SHARE", &share.display().to_string()));
        let out = std::process::Command::new("sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    }

    fn guard_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root); // A folder of an earlier run may not exist.
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn the_share_guard_tells_a_missing_mount_point() {
        let root = guard_root("guard-no-dir");
        let (ok, out) = guarded(&root, "", "echo body\n");
        assert!(!ok);
        assert_eq!(out, "NEPTRON-NO-SHARE 0123456789abcdef no-mount-point\n");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_share_guard_tells_a_folder_with_no_share_mounted() {
        let root = guard_root("guard-unmounted");
        std::fs::create_dir(root.join("host")).unwrap();
        let other = format!(
            "neptron {} ext4 ro 0 0\nother {} 9p ro 0 0\n",
            root.join("host").display(),
            root.join("host").display()
        );
        let (ok, out) = guarded(&root, &other, "echo body\n");
        assert!(!ok);
        assert_eq!(out, "NEPTRON-NO-SHARE 0123456789abcdef not-mounted\n");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A mounted share passes the guard, and a program missing in it fails
    /// the body with no share marker.
    #[test]
    fn the_share_guard_passes_a_mounted_share_with_a_missing_program() {
        let root = guard_root("guard-mounted");
        std::fs::create_dir(root.join("host")).unwrap();
        let table = format!(
            "/dev/root / erofs ro 0 0\nneptron {} 9p ro,trans=virtio 0 0\n",
            root.join("host").display()
        );
        let (ok, out) = guarded(&root, &table, "echo body\nSHARE/kms_check\n");
        assert!(!ok, "the missing program fails the body");
        assert_eq!(out, "body\n");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_a_run_with_a_share_gets_the_guard() {
        assert_eq!(guest_script(false, "n", "true\n"), "true\n");
        let guarded = guest_script(true, "n", "true\n");
        assert!(guarded.starts_with(&share_guard("n")), "{guarded}");
        assert!(guarded.ends_with("fi\ntrue\n"), "{guarded}");
        assert!(share_guard("n").contains(" /mnt/host"), "{guarded}");
        assert!(share_guard("n").contains(" /proc/mounts"), "{guarded}");
    }

    #[test]
    fn a_share_is_read_only_9p_and_commas_are_escaped() {
        let mut p = plan(Arch::Aarch64, Accel::Hvf, true);
        p.share = Some(PathBuf::from("/a,b"));
        let s = joined(&p);
        assert!(
            s.contains(
                "-virtfs local,path=/a,,b,mount_tag=neptron,security_model=none,readonly=on"
            ),
            "{s}"
        );
    }

    #[test]
    fn a_bios_disk_boot_is_a_usb_stick_and_no_kernel() {
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        p.boot = Boot::UsbDisk {
            image: PathBuf::from("/img/neptron-x86_64.img"),
            firmware: Firmware::Bios,
            keep_writes: false,
        };
        let s = joined(&p);
        assert!(
            s.contains(
                "-drive file=/img/neptron-x86_64.img,if=none,format=raw,id=usb \
                 -device qemu-xhci,id=xhci -device usb-storage,bus=xhci.0,drive=usb,bootindex=0"
            ),
            "{s}"
        );
        assert!(!s.contains("-kernel"), "{s}");
        assert!(!s.contains("-append"), "{s}");
        assert!(!s.contains("pflash"), "{s}");
        assert!(s.contains("-snapshot"), "{s}");
        assert!(s.contains("-vga none"), "{s}");
    }

    #[test]
    fn a_uefi_disk_boot_adds_the_two_flash_images() {
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        p.boot = Boot::UsbDisk {
            image: PathBuf::from("/img/disk.img"),
            firmware: Firmware::Uefi {
                code: PathBuf::from("/q/edk2-x86_64-code.fd"),
                vars: PathBuf::from("/t/vars.fd"),
            },
            keep_writes: false,
        };
        let s = joined(&p);
        assert!(
            s.contains(
                "-drive if=pflash,format=raw,unit=0,readonly=on,file=/q/edk2-x86_64-code.fd \
                 -drive if=pflash,format=raw,unit=1,file=/t/vars.fd"
            ),
            "{s}"
        );
    }

    #[test]
    fn a_disk_run_keeps_its_writes_and_every_other_run_does_not() {
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        p.boot = Boot::UsbDisk {
            image: PathBuf::from("/s/copy.img"),
            firmware: Firmware::Bios,
            keep_writes: true,
        };
        let s = joined(&p);
        assert!(!s.contains("-snapshot"), "{s}");
        assert!(s.contains("-nic none -no-reboot"), "{s}");
        assert!(
            s.contains("file=/s/copy.img,if=none,format=raw,id=usb"),
            "{s}"
        );
        let a = QemuArgs::parse(
            &["--arch", "x86_64", "--disk", "/s/copy.img", "--", "true"],
            Arch::Aarch64,
        )
        .unwrap();
        assert_eq!(a.disk, Some(PathBuf::from("/s/copy.img")));
        assert!(joined(&plan(Arch::X86_64, Accel::Tcg, true)).contains("-snapshot"));
    }

    #[test]
    fn a_network_run_forwards_a_local_port_to_ssh() {
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        p.ssh_port = Some(2222);
        let s = joined(&p);
        assert!(
            s.contains("-nic user,model=e1000e,hostfwd=tcp:127.0.0.1:2222-:22 -no-reboot"),
            "{s}"
        );
        assert!(!s.contains("-nic none"), "{s}");
        assert!(joined(&plan(Arch::X86_64, Accel::Tcg, true)).contains("-nic none -no-reboot"));
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        p.nic = true;
        let s = joined(&p);
        assert!(
            s.contains("-nic user,model=e1000e,restrict=on -no-reboot"),
            "{s}"
        );
        assert!(!s.contains("hostfwd"), "{s}");
        let a = QemuArgs::parse(
            &[
                "--ssh-port",
                "2222",
                "--beside-launcher",
                "--",
                "sleep",
                "60",
            ],
            Arch::X86_64,
        )
        .unwrap();
        assert_eq!(a.ssh_port, Some(2222));
        assert!(a.beside_launcher);
        for bad in [
            &["--ssh-port", "0"][..],
            &["--ssh-port", "x"],
            &["--ssh-port", "70000"],
        ] {
            assert!(QemuArgs::parse(bad, Arch::X86_64).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_check_job_uses_the_check_entry() {
        let mut p = plan(Arch::X86_64, Accel::Tcg, true);
        if let Some(job) = &mut p.job {
            job.entry = CHECK_ENTRY;
        }
        let s = joined(&p);
        assert!(
            s.contains("-fw_cfg name=opt/neptron/check,file=/tmp/run.sh"),
            "{s}"
        );
        assert!(!s.contains("opt/neptron/run"), "{s}");
    }

    #[test]
    fn words_are_quoted_for_the_shell() {
        assert_eq!(shell_quote("modetest"), "modetest");
        assert_eq!(shell_quote("-M"), "-M");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_quote("$HOME"), "'$HOME'");
        assert_eq!(
            command_script(&["echo".into(), "a b".into()]),
            "echo 'a b'\n"
        );
    }
}
