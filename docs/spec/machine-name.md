# Machine name: one name for each NEPTRON on a network

Two or more NEPTRON machines on one network each show with their own name. The owner's decisions are OP-130. Before this, every image used the one fixed name `neptron` (`NEPTRON` for Windows), so a second machine collided with the first.

## Facts that drive the design

- The root filesystem is read-only EROFS. `/etc/hostname` holds `neptron` (`BR2_TARGET_GENERIC_HOSTNAME`), and init sets it at `sysinit`. A per-machine name must be set at boot, and each generated file goes to `/run`.
- A new write of the image makes a new, empty state partition (`os/README.md`). So a name that is only stored on `/state` is lost by a new write. A hash of a hardware value gives the same name again.
- `udhcpc` sends `$(hostname)` as DHCP option 12 (`S40neptron-network`). `mdnsd` (troglobit, 1.1) announces the system host name and uses it as the instance name of `_smb._tcp` when the service file has no `name` line.
- `mdnsd` probes its name (RFC 6762). On a conflict it logs `conflicting name detected <name>` and renames itself to `<name>-2` in memory only. The rename is not saved, so which machine gets `-2` can change at the next boot. With `-n` it logs to standard error and flushes each line.
- `ksmbd.mountd -C <file>` reads another configuration file. `ksmbd.conf` has no include.
- No service of the image answered the discovery of Windows 10 and 11 (WS-Discovery). Section 8 has the licence check of the service that this spec adds.
- A NetBIOS name has at most 15 characters. A DNS label has letters, digits and `-`, not `-` first or last, and no `_`, space or dot. The value column of the 6x12 panel fits `smb://<name>.local/share` for a name of at most 14 characters (`docs/spec/network-panel.md`).
- `neptron-settings` depends on no other NEPTRON crate, and `neptronctl` and the frontend depend on `neptron-platform` already. So the name rule is pure code in `neptron-platform`, and a new crate edge is not necessary.

## 1. The name rule

**The automatic name** is `neptron-` and 4 lower-case hex digits, for example `neptron-7f3a` (12 characters). Windows shows it in upper case, `NEPTRON-7F3A`.

**The inputs, in this order.** The first input that is usable gives the suffix:

| Order | Source key | Input | Usable when |
| --- | --- | --- | --- |
| 1 | `pi-serial` | the serial number of a Raspberry Pi, `/proc/device-tree/serial-number` | 8 to 16 hex digits after the final NUL and white space are removed, and not all zero |
| 2 | `wired-port` | the MAC address of the first wired port: `/sys/class/net/eth*` and `en*` with `type` 1 (Ethernet), in the order of the port names | six groups of two hex digits, not all zero, not the broadcast address, and the multicast bit off |
| 3 | `board-id` | the DMI product UUID of a PC, `/sys/class/dmi/id/product_uuid` | a UUID that is not a placeholder: not empty, not `Not Settable`, `Not Specified`, `To be filled by O.E.M.`, `Default string` or `None`, not one hex digit repeated (`00000000-...`, `FFFFFFFF-...`), and not `03000200-0400-0500-0006-000700080009` |
| 4 | `random` | 16 bits from `/dev/urandom` | always |

The DMI UUID comes after the port: OP-130 names the Pi serial, the wired port and a random value. A PC with no wired port at boot (a Wi-Fi only PC, a USB adapter that shows late) then still gets a name that a new write of the image gives again. Many boards have a placeholder UUID, so a placeholder is refused.

**The hash.** The suffix is the FNV-1a hash (64 bits) of the text `<source key>:<input>`, with the input in lower case, folded to 16 bits by XOR of its four 16-bit parts, as 4 hex digits. The source key in the text makes the same digits from two sources give two names. FNV-1a is a small function with published test values; the name needs no protection, only a spread. A random input gives its 16 bits directly. The input never goes on the network: a hash of 16 bits shows nothing of the serial or the MAC.

**Why 4 hex digits are enough.** They give 65 536 names. For `n` machines on one network the chance that two have the same suffix is about `n(n-1)/2` in 65 536: 0.0015 % for 2 machines, 0.015 % for 5, 0.07 % for 10. A home network has few machines. A collision that still occurs shows a notice (section 5), and the pick list fixes it.

**Where it is stored.** The boot writes the automatic name to `/state/machine-name.toml` (temp file, fsync, rename):

```toml
version = 1
automatic = "neptron-7f3a"
source = "pi-serial"
machine_id = "5d1c...32 hex digits"
```

- A valid stored name is used as it is at each boot. So the name never changes by itself: a new network adapter does not change it.
- A missing or damaged file (it does not parse, has another version, or holds a name that fails the check of section 3) is written again from the inputs.
- After a new write of the image the state partition is empty, and the boot makes the name again from the same hardware: a Pi gets the same name from its serial, a PC from its wired port or its board UUID. Only a random name is lost: the machine gets a new random name.
- When `/state` is a RAM folder (no state partition), the name is made at each boot and is not kept. A random name then changes at each boot.
- `machine_id` is 32 hex digits for the discovery service (section 2): the FNV-1a hashes of `machine-id-1:<source key>:<input>` and `machine-id-2:<source key>:<input>`, or 128 random bits. `/etc/machine-id` is a link to `/run/neptron/machine-id`.

**The name in use** is the custom name of the setting (section 3) when it passes the check, else the automatic name.

## 2. Which system gets which name

One name, `N`, goes everywhere. The program `neptronctl machine-name` decides it, and only there. The init scripts apply it.

| System | Name | Set by |
| --- | --- | --- |
| Host name of the system | `N` | `S39neptron-name`: `hostname N` |
| DHCP option 12 (the name for the router DNS) | `N` | `S40neptron-network`: `udhcpc -x hostname:$(hostname)` |
| mDNS host name | `N.local` | `S45neptron-share`: `mdnsd -H N` |
| `_smb._tcp` instance name (Finder, GNOME Files, Dolphin) | `N` | `mdnsd`: the service file has no `name` line |
| NetBIOS name of ksmbd | `N` in upper case | `S45neptron-share` writes `/run/neptron/ksmbd.conf` from `/etc/neptron/ksmbd.conf.in` |
| SMB server string | `N` in upper case | the same file |
| Windows Network view (WS-Discovery) | `N` in upper case, workgroup `WORKGROUP` | `S45neptron-share`: `wsdd2 -4 -H N -N <N in upper case> -G WORKGROUP` |
| LLMNR (`\\N` on Windows with no router DNS) | `N` | `wsdd2` |
| Network panel | `N`, `N.local` | the frontend reads `/run/neptron/network.toml` and `/run/neptron/name.toml` |

The share comment `NEPTRON games and BIOS` names the product, not the machine, and stays. `/etc/hostname` keeps `neptron`: it is the name from `sysinit` to `S39neptron-name` only, and no service of the network starts before `S39`. When `neptronctl machine-name` fails, the script logs the reason and leaves the host name `neptron`; the network still starts.

### The boot order

1. `S06neptron-storage` mounts `/state`.
2. `S39neptron-name` runs `neptronctl machine-name`. It reads the inputs, `/state/machine-name.toml` and the setting in `/state/config/global.toml`, writes `/state/machine-name.toml` when needed, writes `/run/neptron/name.toml` and `/run/neptron/machine-id`, and prints `N`. The script checks `N` again with the shell pattern of section 3 and sets the host name.
3. `S40neptron-network` starts DHCP with the host name.
4. `S45neptron-share` writes `/run/neptron/ksmbd.conf` and starts `ksmbd.mountd -C /run/neptron/ksmbd.conf`, `wsdd2` and `mdnsd -H N`, all with the share on only.

`/run/neptron/name.toml`, the contract between the boot and the frontend. Version 1, append-only:

```toml
version = 1
name = "neptron-7f3a"
automatic = "neptron-7f3a"
source = "pi-serial"
new_name = false
refused = "Living Room"
```

- `name` is `N`. `automatic` is the automatic name. `source` is the source key of section 1.
- `new_name` is true only at the boot that gave a machine with the old name its new name (section 6).
- `refused` is there only when the setting holds a custom name that fails the check. It holds the value as the file has it, at most 63 bytes.

## 3. The name set by the user

**The key** is `network.name` in the global settings file (`/state/config/global.toml`), and in `neptron.toml` on the boot partition, which the frontend imports into that file. Kind text, 1 to 63 bytes, default `auto`, global only, not live, safety none. `auto` gives the automatic name. Any other value is a custom name.

**The pick list** of the row `Machine name` under Settings > Network, in this order:

| Value | Shows as |
| --- | --- |
| `auto` | `Automatic (neptron-7f3a)` in the list, with the automatic name of this machine; `Automatic` in the row |
| `neptron` | `neptron` |
| `neptron-living` | `neptron-living` |
| `neptron-den` | `neptron-den` |
| `neptron-office` | `neptron-office` |
| `neptron-study` | `neptron-study` |
| `neptron-kids` | `neptron-kids` |
| `neptron-games` | `neptron-games` |
| `neptron-attic` | `neptron-attic` |
| `neptron-garage` | `neptron-garage` |

A custom name from the file that is not in the list is added at the end, so the row shows it. A free on-screen keyboard comes with the UI rework (OP-130).

**The check of a custom name**, exactly:

- 1 to 14 characters (`MACHINE_NAME_MAX_CHARS`);
- only `a` to `z`, `0` to `9` and `-`; an upper-case letter is refused, not changed;
- no `-` as the first or the last character.

The shell pattern of `S39neptron-name` is the same rule. Every entry of the pick list passes it, and a test proves it.

**A bad custom name** is ignored. The machine uses its automatic name, and the file keeps the value. `refused` in the run file tells the frontend, which shows the notice `Bad name` at each start while the value stays (section 7). The row `Name at next start` shows the name that the next start gives: for a bad name it is the automatic name, and with the automatic name in use there is no such row.

## 4. When a change takes effect

At the next start of the machine. The row is not live. A pick writes `network.name` to the global file; the boot reads it. While the setting gives another name than the one in use, the Network panel shows the information row `Name at next start` with the name that the setting gives.

The reason: the frontend runs no system command, and a change of the host name needs the DHCP client, `mdnsd`, `ksmbd` and `wsdd2` to start again. A restart of `ksmbd` closes every open copy of a client. At the next start all of them start with the new name, in the order of section 2. No service restarts at the pick.

A rename breaks what a client stored: a mapped drive, a Finder favourite, an iOS recent server. The address of the panel still works.

## 5. The collision notice

| System | What a collision does | What NEPTRON sees |
| --- | --- | --- |
| mDNS | The machine that probes second gets a conflict and takes `<name>-2` in memory | **Seen.** `S45neptron-share` reads the log lines of `mdnsd -n` through `/usr/libexec/neptron/mdns-watch`. On `conflicting name detected` it writes `/run/neptron/name-conflict`, and gives every line to syslog with the tag `mdnsd`. |
| NetBIOS | NEPTRON sends no NetBIOS name packets | not seen; nothing happens on the wire |
| WS-Discovery | Each machine has its own endpoint UUID (`machine_id`); the protocol has no name conflict, so Windows lists two entries with one name | not seen |
| LLMNR | Two machines answer for one name; Windows takes the first answer | not seen |
| DHCP and router DNS | The router decides; `\\N` then reaches one of the two | not seen |

So the machine that came second on the network sees the collision of the mDNS name. The first machine defends its name and sees nothing. The notice is the same on the screen and in the panel:

- on the screen, once in each run of the frontend, when the file appears: the notice `Collision` (section 7);
- in the Network panel, while the file is there: the information row `Warning` with `Another machine has this name`.

`S45neptron-share` removes the file at each start of the share, so a fixed collision goes at the next start. The frontend reads the file in the reader thread of the network status (`network-watch`): while the Network panel is open every `NETWORK_REFRESH_NS` (1 s), and with it closed every `NAME_CHECK_NS` (10 s). A read is two small files in RAM.

## 6. A machine with the old name

A machine that ran an older image has a state partition with the folder `config` or `cache`, which the frontend makes, and no `/state/machine-name.toml`. At its first boot of this image it gets its automatic name, and `new_name` is true in the run file. The frontend shows the notice `New name` once: it records the id `machine_name_new` in `state/config/notices.toml`. A new machine, or a new write of the image, gets no notice: its state partition has neither folder.

## 7. Texts

The reason column of a row holds 24 characters. The help box holds two lines.

| Where | Text |
| --- | --- |
| Row label | `Machine name` |
| Row help (help box) | `The name of this machine on the network. A new name comes at the next start.` |
| Option of `auto` | `Automatic (<automatic name>)` in the option list (24 characters); `Automatic` in the value column of the row, which holds 14 characters |
| Information row | `Name at next start` with the name, for example `neptron-office` |
| Information row | `Warning` with `Another machine has this name` |
| Notice `New name` | `This machine has a new name on the network: <N>. Settings > Network > Name gives back the old name neptron.` |
| Notice `Bad name` | `The name "<value>" in the settings file is not valid, so the network uses <N>. A name has 1 to 14 characters: a to z, 0 to 9 and -, not - first or last.` |
| Notice `Collision` | `Another machine on the network has the name <N>. Pick another name in Settings > Network > Name.` |

`<value>` shows at most 20 characters of the value; a longer one ends with `...`. A control character shows as `?`.

The Network panel, one port with a lease, share on, with a pending change:

```
Address eth0                       192.168.0.112
Machine name            neptron-office    global
Name at next start                neptron-office
Name in use                         neptron-7f3a
Local name                    neptron-7f3a.local
Share                                         On
Windows                    \\192.168.0.112\share
macOS, Linux           smb://192.168.0.112/share
Share user                               neptron
Share password                           neptron
```

The value column of a choice row holds 14 characters, so the longest name fits the `Machine name` row. The longest name fits every other row too: `Local name` and `neptron-office.local` are 31 characters, and `smb://neptron-office.local/share` with its label is 45.

## 8. The Windows discovery service

| Candidate | Licence | Needs at run time | Size | Fit |
| --- | --- | --- | --- | --- |
| `wsdd2` (Netgear, Hiro Sugawara) | GPL-3.0-or-later: each source file says "either version 3 of the License, or (at your option) any later version", and the repository holds the GPL 3 text. `nl_debug.h` (BSD 3-Clause) is only in a debug tool that is not built. | libc only; IPv4 and IPv6 sockets, netlink | about 66 kB of C (`wsdd2.c`, `wsd.c`, `llmnr.c`); a binary of tens of kB | **chosen** |
| `wsdd` (Python, Steffen Christgau) | MIT | Python 3: not in any image; Buildroot's `python3` adds many MiB | one script | no |
| `wsdd-native` (Eugene Gershnik) | BSD-3-Clause | C++20, libxml2, and fmt, spdlog and toml++ fetched at build time | larger | no: a C++20 build with fetched libraries |
| `ksmbd-tools` | none | | | no service |

The image takes GPL-3.0-or-later: the frontend is GPL-3.0-or-later already (ADR 0002). The Netgear repository is no longer on GitHub. The source is the commit `b676d8ac8f1aef792cb0761fb68a0a589ded3207` of 2023-12-20 (the commit that OpenWrt packages; OpenWrt labels it GPL-3.0-only, the source files say "or later") from the fork `RMerl/wsdd2`, which holds that commit. Package `os/package/wsdd2`, licence recorded in the package and in `board/*/LICENCES.txt`.

`wsdd2` runs with the share only: `S45neptron-share` starts it after the packet filter loaded and stops it with `mdnsd`. It listens on UDP 3702 (WS-Discovery), TCP 3702 (the metadata over HTTP) and UDP and TCP 5355 (LLMNR). The packet filter takes these ports into the local-network chain, as TCP 445 and UDP 5353. `-4` keeps it on IPv4: the images have no IPv6. Without `-N` and `-G`, `wsdd2` asks Samba's `testparm`, which the image does not have; the script gives both.

**Attack surface.** `wsdd2` parses XML and LLMNR packets from the local network, in C, as root. The packet filter limits it to the local network, as the share. It is off with the share off.

## 9. Tests

Pure, in `neptron-platform` (`machine_name`):

- the FNV-1a values of the published test vectors (`""`, `a`, `foobar`);
- the hash is stable: fixed inputs give fixed names (three examples in the tests);
- each input order: a serial wins over a port and a UUID, a port over a UUID, a UUID over random, random last;
- two different serials give two different names; the same digits from two sources give two names;
- an empty, all-zero or placeholder DMI value, and each placeholder string, is refused; an all-zero, broadcast or multicast MAC is refused;
- the check: a good name, every pick-list entry, empty, 15 characters, an upper-case letter, `_`, a space, a dot, `-` first and last;
- the decision: `auto`, a valid custom name, a bad custom name (refused, automatic name used), a stored name that wins over new inputs, a damaged stored file;
- the run file and the stored file go through their text; another version is refused.

`neptronctl machine-name` with a fake root folder: a Pi serial, a PC port, a PC with only a UUID, nothing usable (random), a stored file kept, a damaged stored file written again, a bad custom name, the migration flag with `config` and none without it, and two fake machines with two serials that get two names (the two-machine check with fakes).

The guest boot check (`cargo xtask os boot-check`) checks that the host name is the name of `/run/neptron/name.toml`, that `/etc/machine-id` holds an id, and that `wsdd2` runs.

`xtask` (`os/network_share.rs`, `os/machine_name.rs`): no fixed `neptron` or `NEPTRON` in the generated ksmbd file, the template has the placeholders; `S39neptron-name` sets the host name from the program and refuses a name that fails the pattern; `S45neptron-share` writes the ksmbd file with the name in upper case, starts `wsdd2` with the names and `mdnsd -H`; `mdns-watch` writes the conflict file on the conflict line only and passes each line to `logger`; the packet filter covers the ports of `wsdd2`; every image has `wsdd2` and the link `/etc/machine-id`.

The app: the `Machine name` row is in the Network panel and the crawler finds it; a pick writes `network.name`; the row `Name at next start`; the notices `New name` (once), `Bad name` and `Collision`; the `Warning` row. UI goldens of the panel in both forms.

## 10. Bench lines

In `docs/hardware-checklist.md`: two NEPTRON machines on one network, a Windows 10 or 11 PC, a Mac, an iPhone and a Linux PC with GNOME Files or Dolphin. What each client shows with two automatic names, with the same name picked on both (the notice on the second machine), and after a rename at the next start. Two machines are not run as two QEMU guests: the rule of the machine is one guest at a time.

## Out of scope

- An on-screen keyboard for a free name.
- A change of the name with no restart.
- `_device-info._tcp` (the Finder icon).
- A NetBIOS name service (`nmbd`).
- Wi-Fi.
