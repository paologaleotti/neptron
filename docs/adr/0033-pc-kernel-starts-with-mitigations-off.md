# 0033: The PC kernel starts with mitigations=off

- Status: accepted
- Date: 2026-12-10
- Task: T140

## Context

Linux turns on a protection for each known CPU fault of speculative execution. On the bench PC one of these protections costs most of the speed of a 3D game.

The measurement: the bench PC, an Intel Core i3-6100T (Skylake), kernel 6.18, 2026-12-10, Ikaruga on the Flycast core, 20 s for each case. The two load columns give the part of one core that each thread uses.

| Kernel command line adds | Flycast emulation thread | Frame thread | `spectre_v2` state | `retbleed` state |
| --- | --- | --- | --- | --- |
| nothing (all protections on) | 88 % | 13 % | IBRS | Mitigation: IBRS |
| `pti=off` | 88 % | 12 % | IBRS | IBRS |
| `mds=off mmio_stale_data=off` | 88 % | 13 % | IBRS | IBRS |
| `spectre_v2_user=off` | 88 % | 13 % | IBRS | IBRS |
| `spec_store_bypass_disable=off` | 88 % | 12 % | IBRS | IBRS |
| `retbleed=off spectre_v2=off` | 32 % | 4 % | Vulnerable | Vulnerable |
| `retbleed=off spectre_v2=retpoline` | 31 % | 3 % | Retpolines | Vulnerable |
| `retbleed=off` | 32 % | 4 % | Retpolines; IBPB conditional; IBRS_FW; STIBP conditional | Vulnerable |
| `retbleed=stuff` | 31 % | 4 % | Mitigation: Retpolines | Mitigation: Stuffing |
| `mitigations=off` | 31 % | 3 % | Vulnerable | Vulnerable |

With all protections on, a busy scene ran at 43 of 60 frames, and the emulation thread was at 99 %. On this CPU the kernel protects against Retbleed with IBRS, and IBRS is the cost. With `retbleed=stuff` the kernel log shows "callthunks: Setting up call depth tracking": the kernel protects against Retbleed by call depth tracking. On the measured CPU it then reports Retbleed and Spectre v2 as mitigated, at full speed.

The costly protection is different for each CPU family. Only one CPU is measured. The list below is an expectation, from the faults that the tables `cpu_vuln_whitelist` and `cpu_vuln_blacklist` of `arch/x86/kernel/cpu/common.c` (Linux v6.18) give each family, and from the protection that `arch/x86/kernel/cpu/bugs.c` picks for each fault. It gives no cost number, because none is measured:

- Intel older than Skylake: Meltdown and MDS apply, so page table isolation and the MDS buffer clear on each return to user space, and retpolines against Spectre v2.
- Intel Ice Lake and Tiger Lake, among other faults: ITS (return and indirect thunks) and GDS (a microcode fix).
- Intel with enhanced IBRS and no `BHI_DIS_S` control: a loop that clears the branch history buffer on each system call.
- Intel Alder Lake and Raptor Lake with Atom cores: RFDS (a buffer clear).
- AMD Zen 1, Zen+ and Zen 2: return thunks against Retbleed and SRSO. The kernel does not take `stuff` on AMD.
- AMD Zen 3 and Zen 4: SRSO, and TSA (a `VERW` buffer clear).
- AMD Zen 5: SRSO, and VMSCAPE.

The project has no machine of these families to measure. The owner decided on 2026-12-10 that the change must help every PC, not only Skylake.

The app and every core run as root: init starts `/usr/libexec/neptron/launch` from `inittab`, and it execs the launcher and the frontend with no change of user. The cores are C and C++ code with no memory safety, and some have a recompiler (Flycast). Foreign input reaches them: ROM files, and, by OP-079, any host on the local network can write files to the SMB share. A host on the local network reaches these root programs (`docs/spec/network-share.md`, section 4): the SMB server `ksmbd` in the kernel, `ksmbd.mountd` (the parser of the `IPC$` RPC calls), `mdnsd`, `wsdd2`, `udhcpc`, and on the development image the SSH server Dropbear.

## Decision

1. The kernel command line of the PC image (`os/board/pc/grub.cfg`) has `mitigations=off`. A comment in the file gives the reason.
2. The direct-kernel line of `cargo xtask qemu --arch x86_64` without `--disk` (`kernel_cmdline()` in `xtask/src/os/qemu.rs`) has `mitigations=off` too, so a development run has the speed of the product.
3. Only x86_64 changes. The Raspberry Pi images and the aarch64 QEMU image keep their command lines and carry no mitigation switch.
4. `xtask` tests hold this: the PC `linux` line and the x86_64 QEMU line are exact word sets, the Pi line and the aarch64 QEMU line carry no mitigation switch, and the x86_64 boot check reads `mitigations=off` back from `/proc/cmdline` in the guest.

## Consequences

- A 3D game runs at full speed on the measured CPU. The emulation thread of Flycast uses 31 % of a core in place of 88 %.
- What is off. On x86, Linux 6.18 documents `mitigations=off` as equal to these switches (`Documentation/admin-guide/kernel-parameters.txt`, entry `mitigations=`): `gather_data_sampling=off`, `indirect_target_selection=off`, `kvm.nx_huge_pages=off`, `l1tf=off`, `mds=off`, `mmio_stale_data=off`, `nopti`, `nospectre_v1`, `nospectre_v2`, `reg_file_data_sampling=off`, `retbleed=off`, `spec_rstack_overflow=off`, `spec_store_bypass_disable=off`, `spectre_bhi=off`, `spectre_v2_user=off`, `srbds=off`, `tsx_async_abort=off`, `vmscape=off`. The list does not name TSA, but `bugs.c` turns the TSA protection off too, because every attack vector is off. So the runtime protections of the kernel against Spectre v1 and v2, Meltdown, MDS and its relatives, Retbleed, SRSO, TSA and the other faults of that list are off.
- What stays. The Spectre v1 code that is compiled into the kernel (`array_index_nospec`, `barrier_nospec` on user copies) stays. A GDS microcode fix that the BIOS locked stays. SMT stays on, as with the default. The image ships no CPU microcode package, so the fixes on the microcode side depend on the BIOS of the PC.
- These faults let a program on the machine read memory that it has no right to read: kernel memory, or the memory of another process. Today every local code path that can run foreign input already runs as root, so these faults give an attacker no new right. A fault in a core that a ROM can use, or a fault in `ksmbd`, already gives root.
- Secrets today. The one secret on a machine is the SSH host key of the development image, in `/state/dropbear`, which root reads anyway. The SMB password is published (OP-079). The product stores no Wi-Fi keys.
- A later kernel can add a fault to the list. `mitigations=off` turns its protection off too, with no change in NEPTRON.
- The speed gain is measured on one CPU only. On the other families it is an expectation, not a measurement. The bench task S12 measures another machine when one is at hand.
- Read this ADR again when one of these breaks the argument "every program is root, so a read of kernel memory gives no new right":
  - Secure Boot, kernel lockdown or signed kernel modules: root then has less right than the kernel.
  - A process that runs as a user other than root, or in a sandbox, a daemon too.
  - Code from outside that runs on the machine: a web browser or JavaScript, downloaded cores or scripts, a script engine, or a netplay peer once the cores have a sandbox.
  - A hypervisor or a guest VM. The kernel has no KVM today.
  - A second user, or a login.
  - NEPTRON stores a secret: Wi-Fi keys, an account, a key of a service.
  - A measurement on another CPU family.
- The x86_64 boot check boots the disk image through GRUB, so it runs with this line. QEMU does not read the parameter; the kernel takes it on every x86 CPU, so the check works on any CPU model of QEMU.
- To change the decision: edit the `linux` line of `os/board/pc/grub.cfg` and `kernel_cmdline()` in `xtask/src/os/qemu.rs`, the word sets of the tests `the_pc_kernel_line_has_mitigations_off_and_no_other_image_has_a_switch` in `xtask/src/os/defconfig.rs` and `only_the_x86_64_direct_line_turns_the_mitigations_off` in `xtask/src/os/qemu.rs`, and the `mitigations` step of the boot check. A user can edit `EFI/BOOT/grub.cfg` and `boot/grub/grub.cfg` on the boot partition of an image.

## Alternatives

- **`retbleed=stuff`.** On the measured CPU it gives the full speed, and the kernel reports Retbleed and Spectre v2 as mitigated. Not taken: call depth tracking exists only on Intel. It does nothing on AMD, and nothing against the costly protections of older Intel CPUs.
- **`retbleed=off`.** The full speed on the measured CPU, with Spectre v2 on retpolines. Not taken: it opens Retbleed, and it has the same limit as `stuff` on the other families.
- **A list of switches, one for each family** (for example `retbleed=stuff spec_rstack_overflow=off nopti`). Not taken: with no machine of each family to measure, each switch is a guess that no test confirms.
- **Keep all protections on.** Not taken: a 3D game loses speed. A busy scene of Ikaruga falls to 43 of 60 frames on the bench PC.
- **A setting in the menu.** A row that adds `mitigations=off` to the boot line, or removes it, and restarts. Batocera does it this way (public source of `batocera-linux/batocera.linux`, checked on 2026-12-10): its PC boot lines in `board/batocera/x86/boot/syslinux.cfg` and `grub.cfg` have no `mitigations=off`, its PC kernel has `CONFIG_CPU_MITIGATIONS=y`, and its menu setting, on by default, runs the script `batocera-mitigations`, which adds `mitigations=off` to the boot line. Not taken for now: with the switch in the image every PC is fast with no setup, and with a setting a user with a slow game would have to know that the setting exists.
