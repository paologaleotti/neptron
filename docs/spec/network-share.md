# Network share: SMB for the games folder

The network share of the MVP (OP-079). Owner decision: an SMB share of the games folder in every image, development and release, on by default, as Batocera does. A user on the same network copies ROMs to `\\<name>\share` (or to the address of the PC) with no login. Each machine has its own name, for example `neptron-7f3a` (`docs/spec/machine-name.md`). The share also has one fixed account with a published password, only for Windows 11 24H2 (section 1).

Every image (PC release and development, Raspberry Pi release and development, and the aarch64 QEMU test image) has DHCP through `S40neptron-network` and the SMB server.

## Facts that drive the design

From the pinned Buildroot (2026.08.1, in the container image `neptron-dev`):

| Package | Version | Licence | Needs |
| --- | --- | --- | --- |
| `samba4` | 4.24.6 | GPL-3.0-or-later | host Python 3 with SSL, GnuTLS, cmocka, popt, e2fsprogs, libxcrypt, zlib; a `waf` cross build |
| `ksmbd-tools` | 3.5.2 | GPL-2.0-or-later | libglib2 (2.88.3, LGPL-2.1-or-later), libnl (3.12.0, LGPL-2.1-or-later); and the kernel server `ksmbd` (`CONFIG_SMB_SERVER`, GPL-2.0) |
| `mdnsd` (troglobit) | 1.1 | BSD-3-Clause | nothing (about 90 kB) |
| `avahi` | | LGPL-2.1-or-later | D-Bus or its own daemon, expat, libdaemon |

Buildroot has no package for a WS-Discovery responder (`wsdd`, `wsdd2`) and no NetBIOS name server outside Samba (`nmbd`). The tree adds `package/wsdd2` (`docs/spec/machine-name.md`, section 8).

From `ksmbd-tools` 3.5.2 (`ksmbd.conf.5.in`, `tools/config_parser.c`, `include/tools.h`):

- `server min protocol` defaults to `SMB2_10` and `server max protocol` to `SMB3_11`.
- `map to guest` works only with `bad user`; the source disables the other values.
- `guest account` defaults to `nobody`.
- The tools read `/etc/ksmbd/ksmbd.conf`, `/etc/ksmbd/ksmbdpwd.db` and `/etc/ksmbd/ksmbd.subauth`, and write the lock file `/run/ksmbd.lock` (`RUNSTATEDIR`). A missing user database is accepted ("No user database"). A missing `ksmbd.subauth` is made at the first start, which a read-only root does not allow, so the image holds that file.
- There is no `follow symlinks` or `wide links` option. The kernel server does the path walk.
- There is no limit by address range. `hosts allow` and `hosts deny` are commented out in `ksmbd.conf.5.in`. `tools/management/share.c` keeps their values in a hash table and compares the client address as an exact string (`shm_lookup_hosts_map`, with a `FIXME` that says masks are not done). So the image limits the clients with a packet filter (section 4).
- `interfaces` with `bind interfaces only = yes` selects the interfaces that the server listens on. It does not limit the address of a client.

From Linux 6.18 (`fs/smb/server/transport_tcp.c`): with no `interfaces` list, the server listens on port 445 on every interface that is up and on every interface that comes up later, except bridge ports. It first makes an IPv6 socket on the IPv6 wildcard with dual stack. When the kernel has no IPv6, that socket fails with `EAFNOSUPPORT`, and the server binds the IPv4 wildcard with no log line. The kernels of the images have no IPv6 (section 3), so the server listens on IPv4 only.

On the bench PC (i3-6100T, 8 GB, development image, 2026-11-13): one Ethernet port, `eth0`, an RTL8168h on `r8169`. The kernel logged `Unable to load firmware rtl_nic/rtl8168h-2.fw (-2)`, and the port still got its address by DHCP. The release image holds no firmware file and needs none for this chip.

## 1. The server

**Choice: the in-kernel server `ksmbd` with `ksmbd-tools`** (also named in `docs/definition/12-technology-choices.md`).

| | ksmbd and ksmbd-tools | Samba 4 |
| --- | --- | --- |
| Size in the root filesystem | about 3 to 5 MiB before EROFS compression: `ksmbd.mountd` and its links, libglib2 (glib, gobject, gio, gmodule), pcre2, libffi, libnl. About 0.3 MiB more kernel | 30 MiB or more: `smbd`, `nmbd` and their many libraries, GnuTLS, popt |
| Cold build | about 10 to 20 min on 4 jobs (mostly libglib2 and its host tools; host Python and Meson are already built for Mesa), and a kernel rebuild | about 40 to 60 min more, a `waf` cross build |
| Licence | GPL-2.0 (kernel), GPL-2.0-or-later (tools), LGPL-2.1-or-later (glib, libnl) | GPL-3.0-or-later |
| Protocols | SMB 2.1, 3.0, 3.0.2, 3.1.1 only. The 6.18 kernel has no SMB1 code | SMB1 to 3.1.1; SMB1 must be turned off by hand |
| Where the code runs | in the kernel | user space, as root |

Both serve a guest share to Windows, macOS and Linux file managers in the same way: the client protocol decides what works, not the server. So the smaller one wins. The cost: a flaw in `ksmbd` is a flaw in the kernel (see "Attack surface").

**Guest access from current Windows.**

- Since Windows 10 version 1709 and Windows Server 2019, the Enterprise and Education editions refuse an "insecure guest logon" over SMB2 and SMB3 by default (the policy "Enable insecure guest logons", registry value `AllowInsecureGuestAuth`).
- Since Windows 11 version 24H2, the Pro edition refuses insecure guest logons by default too, and the SMB client of every edition requires SMB signing by default.
- A guest session has no session key, so it cannot sign. A client that requires signing cannot use any guest share, whatever the server is.

So no server lets Windows 11 24H2 connect as guest with no change on the Windows side. For guest access the user changes two settings on the PC: the policies "Enable insecure guest logons" on and "Digitally sign communications (always)" off, or the PowerShell command `Set-SmbClientConfiguration -EnableInsecureGuestLogons $true -RequireSecuritySignature $false`. Batocera has the same limit. Windows 10 Home and Pro and Windows 11 before 24H2 are expected to connect as guest with no change. Windows 11 24H2 Home is a hardware check.

**The fixed account for Windows 11 24H2.** **Its password is public and gives no protection.** It exists only because Windows 11 24H2 refuses guest sessions: a login with a password gives an NTLMv2 session key, so the session can sign, and Windows accepts it with no change on Windows. The account has exactly the rights of a guest, and every other client is still a guest.

- **Name `neptron`, password `neptron`.** A Windows 11 client first sends its own account name. ksmbd does not know that name and maps it to a guest, and Windows 11 24H2 then refuses the guest session, most likely with an error and no prompt for a name and password. So a plain open of `\\<NAME>\share` in Explorer is not expected to work (a hardware check). The ways that give Windows the account first: `net use \\<NAME>\share /user:neptron neptron`; "Map network drive" in Explorer with "Connect using different credentials"; or a credential in Credential Manager for the address `<NAME>` (and `<name>.local`, or the IP address, for the names used), each with the name `neptron` and the password `neptron`.
- **The user database** `/etc/ksmbd/ksmbdpwd.db` is in the image, on the read-only root: one line, `neptron:GVMrF6dHlJsKwpNZhfO/3Q==`. Buildroot builds no host `ksmbd.adduser`, so the file is committed. Its format is the one of `ksmbd-tools` 3.5.2 (`adduser/user_admin.c`): the name, a colon, and base64 of the MD4 hash of the UTF-16LE password (the NT hash). The `ksmbd.mountd` parser (`tools/config_parser.c`) accepts base64 characters with `=` padding only at the end. An xtask test computes the line again from the password, with an MD4 that the test checks against the RFC 1320 vectors.
- **A system user.** `ksmbd.mountd` takes the uid and gid of a login from the system user of the same name (`getpwnam`). `board/common/users.table` makes the user `neptron` (uid and gid 1000) with the password field `*` (no login), no home folder and the shell `/bin/false`. The release image has no SSH server and no getty; on the development image Dropbear refuses the user (no shell, no password, no key). The post-fakeroot step (`board/common/post-fakeroot.sh`) fails the build when the user is missing, has a shell, or has a password hash in `/etc/shadow`.
- **The rights of a guest.** The share sets `force user = nobody` and `force group = nobody`, so the account and a guest both work as `nobody`, and the files stay owned by `nobody`.
- **Guests stay.** `map to guest = bad user` and `guest ok = yes`: a client with an unknown name or with no name is a guest. The name `neptron` with a wrong password gets a logon failure, not a guest session.
- **The off switch** turns everything off: with `/state/network-share-off`, `ksmbd.mountd` does not start, so neither the account nor the guest access exists.
- **Later:** a change of the password needs the database on the state partition (`ksmbd.mountd -P`) and a settings row. Until then the password is the same on every NEPTRON.

**macOS and Linux.** Finder ("Connect As: Guest") and the file managers of GNOME (gvfs) and KDE (KIO, smbclient) connect to an SMB2 or SMB3 guest share. Whether a current macOS client requires signing by default is a hardware check.

**Licence notes.** `board/pc/LICENCES.txt` and `board/rpi/LICENCES.txt` have a section for the network share. `make legal-info` lists each package and keeps the GPL and LGPL sources.

## 2. What is shared

- One share, named `share`: `\\<NAME>\share`, `smb://<name>.local/share`, with the name of the machine (`docs/spec/machine-name.md`).
- Its path is `/share`, the exFAT partition with `roms/<system>` and `bios`. Never `/state` and never the root.
- Read-write for guests and for the account `neptron`, with the rules of section 1: both work as `nobody`, so a client that logs in gets the same access as one that does not.
- The share partition is mounted with `uid=65534,gid=65534` (the user `nobody`), `dmask=0022,fmask=0133`, and `nosuid,nodev,noexec`. exFAT stores no owner, so every file shows as owned by `nobody`. The guest owns what it writes and can change and delete it; no other user but root can write there. The frontend runs as root and reads and writes all of it. Nothing on the share can run as a program.
- `store dos attributes = no`: exFAT has no extended attributes.
- A client writes files with the names it chooses. macOS writes `._<name>` files (its resource forks) and `.DS_Store` files on a share with no extended attributes. The share does not refuse them, because a refusal can stop a Finder copy. The library scan skips every entry whose name starts with `.`.

**`/share` as a RAM folder** (no share partition, or one that the storage script left untouched): the share still serves it, read-write. The frontend shows its notice, and what a client copies there is lost at the next boot. The RAM folder is owned by `nobody`, with the same `nosuid,nodev,noexec`. Its size is 64 MiB (`SHARE_RAM_SIZE_MIB` in `S06neptron-storage`). With no size, tmpfs takes up to half of the memory (about 450 MB of the 1 GB of a Raspberry Pi 3), memory that the kernel cannot reclaim and that the frontend, a core and the GPU buffers need. When the RAM folder is full, a write gets `ENOSPC`, and ksmbd answers `STATUS_DISK_FULL` (`smb2_write` in `fs/smb/server/smb2pdu.c`): the client reports a full disk, the copy stops, and nothing is killed. The notice says that the share partition is not in use. `/run` is limited to 8 MiB too (`RUN_SIZE_MIB` in `board/common/post-build.sh`, which edits the `/run` line of `/etc/fstab`): it holds only small status, socket, lock and pid files.

## 3. The network on every image

**DHCP.** The init script `S40neptron-network` (every image, common overlay) starts one `udhcpc` for each wired interface (`eth*`, `en*`) as a background job, with `-f` (it stays in the foreground of its own job, so the script never waits), `-R` (release the lease at stop), `-S` (log to syslog), and the host name in the request (option 12). A router that keeps a local DNS (a Fritz!Box, for example) then resolves the name. With no cable, `udhcpc` tries again every 20 s. A port that appears after the boot (the USB Ethernet chip of a Raspberry Pi, a USB adapter), or that is unplugged and plugged in again, gets its client from mdev: `board/common/post-build.sh` adds the rule that runs `/usr/libexec/neptron/net-hotplug`, which runs `S40neptron-network start` on an add and `S40neptron-network port-gone <port>` on a remove. No image uses the Buildroot `ifup` DHCP (`BR2_SYSTEM_DHCP`): the post-build step writes `/etc/network/interfaces` with the loopback only.
- **Host name**: the name of the machine, which `S39neptron-name` sets before the network starts (`docs/spec/machine-name.md`). `BR2_TARGET_GENERIC_HOSTNAME` (`neptron`) is the name only until then.
- **Name discovery.** mDNS, with `mdnsd -H <name>`: it answers for `<name>.local` and announces the service `_smb._tcp` on port 445. macOS Finder and the GNOME and KDE file managers list the PC under "Network" from that service. Windows 10 and 11 resolve `<name>.local` over mDNS, so `\\<name>.local\share` works there.
  - WS-Discovery and LLMNR with `wsdd2` (`docs/spec/machine-name.md`, section 8): the Windows "Network" view lists the machine, and `\\<name>` resolves on Windows with no router DNS.
  - No NetBIOS name service: only Samba has one (`nmbd`), and Windows 10 and 11 do not list computers through NetBIOS browsing. `\\<NAME>` resolves through LLMNR, or through the router's DNS when the router registers DHCP host names; else the user types `\\<name>.local` or the address. A hardware check.
- **No Wi-Fi.** A later step (`iwd`, as the definition says).
- **The boot.** Nothing waits for the network. `S40neptron-network` sets the links up and starts `udhcpc` as background jobs. The share script starts `ksmbd.mountd` and `mdnsd` in a background job. The kernel server listens on each interface when it comes up, so a cable plugged in later works too. A PC with no cable boots as fast as one with a cable.

**The address file.** A lease can come at any time after the boot (a slow router, a late cable, a late USB port, a changed or lost lease), so the file is written at each event, not once at boot. The script `/usr/libexec/neptron/net-address` (common overlay) writes it. It runs:

- from the hook of `udhcpc`, `/usr/share/udhcpc/default.script.d/neptron-address`, at each event: `bound` and `renew` record the address of the port; `deconfig`, `leasefail` and `nak` remove it. Buildroot's `default.script` runs each executable file of that folder after it applied the event. `board/common/post-build.sh` fails the build when the script runs no hooks or the hook is not executable.
- from `S40neptron-network start` at boot, so the file is there also with no port or no lease.
- from `S40neptron-network port-gone PORT`: the address of the removed port goes.

Each event records or removes the address of one port in `/run/neptron/address.d/<port>`, then writes the file again from all records. So the result does not depend on the order of two events.

**The contract: `/run/neptron/network.toml`**, in every image. It is the only file of the addresses; the Network panel of the frontend reads it.

```toml
version = 1
host_name = "neptron"

[[address]]
port = "eth0"
ipv4 = "192.168.0.112"
```

- `version` is 1. The format is append-only: a later version adds fields and never renames or removes one.
- `host_name` is the system host name. The mDNS name is `<host_name>.local` (`mdnsd` announces the system host name).
- One `[[address]]` table for each port with a lease, in the order of the port names. No table when no port has an address.
- **IPv4 only.** `udhcpc` asks for IPv4, and no kernel of the images has IPv6: each `network.config` sets `# CONFIG_IPV6 is not set` (the PC kernel of the `x86_64` defconfig has it built in, and `bcm2711_defconfig` makes it a module). The reason: the guest share is for the local network only, and IPv6 autoconfiguration (SLAAC) can give the port a global address that the internet reaches. The PC and Pi kernel checks (`check-kernel-config.sh`) fail the build when `CONFIG_IPV6` is built in, or is a module and the kernel command line does not set `ipv6.disable=1`. The images use the kernel option, not the command line, because the fragments are ours.
- **Nothing in the image needs IPv6.** `udhcpc` is IPv4 DHCP. ksmbd falls back to an IPv4 socket (section "Facts"). `ksmbd.mountd` talks to the kernel over netlink. `mdnsd` 1.1 is built with IPv6 (its default), and when the IPv6 socket fails it logs `Failed creating UDP6 socket` and goes on with IPv4 only (`src/mdnsd.c`, "IPv6 is best-effort"). The image runs no NTP client.
- **Only a wired port name** (`eth*`, `en*`, letters, digits, `_` and `-`) and **only a dotted IPv4 address** (four groups, each 0 to 255, at most three digits) are kept. The values come from a DHCP server and from mdev.
- **No write when the content is the same.** A renew every half lease writes nothing.
- **Temp file and rename.** The new content goes to `/run/neptron/.network.toml.<pid>.new`, a name of its own for each run, and replaces the file with a rename, so a reader never sees a part of it. `/run` is a RAM folder: the file is new at each boot, and a write costs no disk.
- **A failed write** gives the syslog line `/run/neptron/network.toml cannot be written`, removes the temp file, and the script still exits 0, so `udhcpc` goes on. The record stays, and the next event writes the file.
- **udhcpc never waits.** `udhcpc` runs its script in the foreground. The script takes the lock with no wait: `flock -n` on descriptor 9, open on `/run/neptron/address.lock`. The kernel frees a flock when its holder ends in any way, so a lock file that a killed run left behind blocks nothing. A run that finds the lock taken leaves the flag `/run/neptron/address.dirty` and returns at once. The holder writes again while the flag is there, and looks at the flag once more after it frees the lock, so no event is lost. A run that is killed between the removal of the flag and its write leaves its change to the next event: the record is kept. A flag that cannot be removed ends the loop after one write, with a syslog line. `flock` is in every image: the common BusyBox fragment keeps the applet on (`CONFIG_FLOCK=y`), and `board/common/post-build.sh` fails when the image has no `/usr/bin/flock`. The PC and Pi images hold the `flock` of util-linux at that path; both take `-n` and `-u` on a descriptor.
- **umask 022.** mdev and `udhcpc` can run the script with umask 0; it sets its own first.
- **Logs.** Every changed file gives a syslog line with the tag `neptron-address`. On the development image (`/etc/neptron/development`) it also prints `neptron: address eth0 192.168.0.112` (or `neptron: address none`) on `/dev/console`, the serial console of the Pi.

**For the frontend**: read `/run/neptron/network.toml` off the frame thread, as the other files of `/run/neptron`. It is a RAM file and needs no network I/O.

**Nothing goes to the share.** NEPTRON writes no file of the address to `/share` on any image (owner, 2026-11-16): a user on the share already knows the address, and the Network panel shows it. An old `/share/neptron-ip.txt` from an older development image stays: NEPTRON never deletes a file that a user can see on the share. The post-build step removes the old writer, `S41neptron-address`, from an older output.

## 4. Attack surface

Every release image opens an **open, writable guest share on the local network, on by default**. The owner decided this. Anyone on the same network can read, add, change and delete every file of the share partition: the games, the BIOS files, and anything else there. This is the Batocera habit. It is for a home network only: do not forward port 445 to the internet, and do not plug the PC into a network you do not trust.

What any host on the local network can reach, and what runs as root behind it:

- **Files that NEPTRON parses.** Any host can put a crafted ROM, archive (zip) or BIOS file on the share. The library scan reads it, and a core loads it, as root and with no sandbox. So every parser bug in a core, in the archive code or in the library scan is reachable from the network, with no login. A file that crashes a core is the small case; a file that takes over the process runs code as root.
- **The RPC of `ksmbd.mountd`.** The kernel server passes the requests on the automatic `IPC$` share (the share list, `srvsvc`, `wkssvc`, `samr`, `lsarpc`) to `ksmbd.mountd`, which parses them in user space as root. Any client reaches this as a guest, before any real login. A bug in that parser runs code as root.
- **The answers of a DHCP server.** `udhcpc` and its script (`/usr/share/udhcpc/default.script`) run as root and act on the answer of any DHCP server on the network: the address, the routes, the DNS servers in `/etc/resolv.conf`. A rogue DHCP server on the LAN controls these, and a bug in the parsing of the options runs code as root. `udhcpc` holds UDP port 68 while a lease runs.
- **The multicast DNS of `mdnsd`.** `mdnsd` runs as root and parses the multicast DNS packets of any host on the network, on UDP 5353. A bug in that parser runs code as root.
- **The login code of the kernel server.** The published account makes the NTLMv2 authentication and the signed-session code of the kernel server reachable from any host on the network, not only the guest path of a session setup. A bug there is a bug in the kernel.
- **A lockout delay that any host can trigger.** After 10 wrong passwords for `neptron`, the kernel server sleeps 5 s in a server worker for each failed session setup of that user. Any host can send wrong passwords for the published name and so keep workers asleep: logins of other clients as `neptron` are slower or wait. Guest sessions do not use the account.
- **The kernel server** itself (below).

What this design does to limit it:

- **Only the local network.** A packet filter lets only these sources reach TCP 445 (SMB) and UDP 5353 (mDNS): loopback `127.0.0.0/8`, the private ranges `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16` (RFC 1918), and the link-local range `169.254.0.0/16`. Every other source gets no answer. This protects a PC with a public address, for example one plugged straight into a modem. The images have no IPv6 (section 3), so no IPv6 rule is needed.
  - The rules are `/etc/neptron/share-filter.rules`, in the format of `iptables-restore`. The Buildroot package `iptables` (legacy tables, no nftables) loads them, and the kernels build in `NETFILTER`, `NETFILTER_XTABLES`, `NETFILTER_XTABLES_LEGACY`, `IP_NF_IPTABLES`, `IP_NF_IPTABLES_LEGACY` and `IP_NF_FILTER`. The match on the port, `xt_tcpudp`, is part of `NETFILTER_XTABLES`.
  - `S45neptron-share` loads the rules with `iptables-legacy-restore` in its background job, before it starts `ksmbd.mountd` and `mdnsd`. The kernel server listens only after `ksmbd.mountd` starts it. When the load fails, the script starts neither daemon and logs `the packet filter did not load, so the share stays off`. The rules replace the whole filter table, so a restart loads them again with no duplicate.
  - The package init script `S35iptables` (it loads `/etc/iptables.conf` and flushes every rule at stop) is removed by the post-build step.
  - A local network on another range (the shared range `100.64.0.0/10`, or public addresses behind a firewall) cannot use the share. This is a limit of the design.
- **Only the share folder.** The one share is `/share`. `/state` (settings, saves, the guard record), the root and the boot partition are not shared.
- **No way out of the folder.** The kernel server resolves every path of a request below the share root with `LOOKUP_BENEATH`, so a path with `..` or an absolute link cannot leave it, and it opens, creates, links and renames with `LOOKUP_NO_SYMLINKS`, so it does not follow a symbolic link. exFAT cannot store a symbolic link at all. ksmbd has no `wide links` or `follow symlinks` option to turn this off; the configuration sets no `root directory`.
- **SMB2 or newer only**: `server min protocol = SMB2_10`. The kernel check fails the build when `CONFIG_SMB_INSECURE_SERVER` (SMB1, gone from current kernels) is on, and `CONFIG_SMB_SERVER_SMBDIRECT` (RDMA) and `CONFIG_SMB_SERVER_KERBEROS5` stay off.
- **Least rights.** A guest works as the user `nobody`: the kernel server switches to that user's file system identity for each request and drops the capabilities that pass file permissions. `nobody` can write the share and `/tmp`, and nothing else. `ksmbd.mountd` runs as root, because it talks to the kernel server over netlink, which needs `CAP_NET_ADMIN`; it handles the logins and the share list, not the files.
- **No other open port on the release image.** It listens on TCP 445 (the share) and UDP 5353 (mDNS) only, and both answer only the local network (above), and `udhcpc` holds UDP 68 while it has or asks for a lease (a port scan shows it as open or filtered). `udhcpc` opens no connection that a client can start. There is no SSH, no telnet and no web server; the release post-build of the PC and of the Raspberry Pi fails when it finds an SSH or telnet server. The one account, `neptron`, has a public password; it gives no protection and no system login.
- **The code in the kernel.** ksmbd had serious remote flaws in the past (for example CVE-2022-47939, a use-after-free before login, in Linux 5.15 to 5.19). The image must follow the 6.18 LTS releases. This is the main cost of the small server.
- **Connections**: at most 16 at a time (`max connections = 16`).
- **The switch.** The file `/state/network-share-off` (its content does not matter) turns the share off. When it is there at boot, the share script starts neither the server nor `mdnsd`, so port 445 and port 5353 stay closed. The network (DHCP) stays on. Another computer cannot easily write the state partition (ext4), so the file is made on the development image: `touch /state/network-share-off` over SSH, then `/etc/init.d/S45neptron-share restart` or a reboot. A state partition that does not mount (a RAM folder) cannot hold the file, so the share is on in that case.
- **The later settings row** ("Network share: On / Off" in the system settings) writes or removes that file (an empty file, then `fsync`; or an unlink), then runs `/etc/init.d/S45neptron-share restart`, which applies the change at once. No settings row exists (OP-092). The hook is the file and the `restart` action of the script.

## 5. Safe shutdown

BusyBox init runs the `shutdown` lines of `inittab` in order: `/usr/libexec/neptron/stop` (the launcher and the frontend), then `/etc/init.d/rcK` (the stop action of each init script, in reverse order), then `umount -a -r`.

The stop action of `S45neptron-share` runs in `rcK`, before the unmount:

1. Stop `mdnsd`, so the PC leaves the network list.
2. `ksmbd.control --shutdown`: the kernel server closes its listeners and every session, and so every open file of a client; `ksmbd.mountd` ends.
3. Wait until no socket on port 445 is left in `/proc/net/tcp` and `/proc/net/tcp6`, and `mdnsd` and `ksmbd.mountd` have ended, at most 5 s (`SHARE_STOP_WAIT_DS`). The kernel closes the sessions in a work queue, after the command returns, and a `restart` must not start a daemon while the old one holds its lock file or its port.
4. `sync`, so the data of a copy in progress reaches the stick.

Then `umount -a -r` unmounts `/share`: no file is open on it any more, so the unmount succeeds, and exFAT writes its clean state. A file that a client was copying stays on the share as far as it came; copy it again.

A power cut during a copy is not a safe shutdown: the file is cut, and the exFAT volume can be left marked dirty. The Linux exFAT driver mounts it as it is. A hardware check.

## 6. The library

A file that arrives over the share appears in the game list after a rescan: after `Settings > Library > Rescan games`, or when the game list opens again after a game (that start reads the folders whose time changed, when a full scan ran in this power cycle). The share writes into the same `roms/<system>` folders that the storage script makes.

## What the images get

| | PC image, release and development | Raspberry Pi image, release and development | aarch64 QEMU test image |
| --- | --- | --- | --- |
| Kernel | `board/pc/network.config`: `CONFIG_SMB_SERVER=y` and its options, the legacy IPv4 filter table built in, no IPv6 | `board/rpi/network.config`: the same options, and the USB Ethernet drivers of the Pi 3 B and 3 B+ | `board/qemu/network.config`: the same options |
| Packages | `ksmbd-tools`, `mdnsd`, `iptables` | `ksmbd-tools`, `mdnsd`, `iptables` | `ksmbd-tools`, `mdnsd`, `iptables` |
| Init | `S40neptron-network`, `S45neptron-share` (common overlay) | the same | the same |
| Kernel check | `board/pc/check-kernel-config.sh` fails on SMB1, SMB Direct, Kerberos, IPv6, and a packet filter that is not built in | `board/rpi/check-kernel-config.sh`, the same rules | no post-build check; an xtask test pins `# CONFIG_IPV6 is not set` in the fragment |

The test image gets the same server so that the boot check can see port 445 listen. Its `/share` is a RAM folder. The QEMU runs have no network card (`-nic none`) except an SSH run, and the server listens on the loopback interface anyway.

## Checks

- xtask tests read the files of `os/` and pin: the share path, guests and the one published account (the user database line, computed again from the password, and a system user with no login), `bad user`, SMB2 minimum, no `wide links` and no `follow symlinks`, `store dos attributes = no`, the off switch in the share script, the mount options of the share partition, the kernel options and the check script, the packages in every image and variant (`network_share.rs` for the PC and QEMU images, `rpi.rs` for the Raspberry Pi), the network script that never waits, the hotplug of a late or replugged port, and the stop order.
- The address script runs against fakes: a lease, a changed and an unchanged renew (the inode of the file), a lost lease, a removed port, two ports, the boot with no lease and an old share file that stays, the release image, input that is not a port or an address, a failed write, an event that returns while the writer is blocked, an event just before the unlock, a lock file left by a dead run, a flag that cannot be removed, and the hook and `flock` in every image.
- The packet filter: the post-build step runs `board/common/check-share-filter.sh` on the target directory. It fails the build when the rule lines of `/etc/neptron/share-filter.rules` are not exactly the expected ones, when `/usr/sbin/iptables-legacy-restore` is missing, when `S45neptron-share` does not load the rules, or when `S35iptables` is in the image. xtask tests run it on fixtures (a missing `DROP`, an added `ACCEPT`, a wider range, a missing jump, no rules file, no tool, no load, `S35iptables`), and run the share script with a filter that does not load.
- The network script waits at most 1 s for a stopped client to end, so its late `deconfig` cannot remove the address of a new client on a port that came back with the same name.
- `cargo xtask os share-check --case address` checks the file in QEMU with a network card, a removed port and a port that comes back.
- The boot check (`cargo xtask os boot-check`, tier 3) waits, inside its deadline, until a socket listens on port 445 and `mdnsd` runs, before it waits for the picture. Then it fails when the kernel has IPv6 (`/proc/net/if_inet6`), when the filter chain `neptron-lan` is not loaded with its final `DROP`, or when `/run` or a RAM share is a tmpfs with no size.
- Hardware checks in `docs/hardware-checklist.md`: Windows 11, Windows 10, macOS, Linux; a large copy; the cable pulled during a copy; a power cut during a copy; the off switch; a boot with no cable; no access over IPv6 and from outside the private ranges.

## Later steps

- The settings row "Network share" (the hook in section 4).
- Wi-Fi with `iwd`.
- The shares of `docs/definition/10-os-layer.md` for `config`, `saves` and `states` on the state partition. Only `/share` is shared now, as the owner asked.
