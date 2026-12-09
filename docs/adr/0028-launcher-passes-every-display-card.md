# 0028: The launcher passes every display card to the frontend

- Status: accepted (orchestrator, 2026-12-03, S09 part two). The build fixes the open form of decisions 1, 2 and 6:
  - Decision 1: the connector query is the list of the card in sysfs. A card `cardN` has a connector when `/sys/class/drm` holds an entry `cardN-<connector>`. A card whose entries cannot be read counts as a card with no connector. So the launcher needs no DRM call and keeps `#![forbid(unsafe_code)]`.
  - Decision 2: `NEPTRON_DRM_FD` holds the list as `card1:7,card2:8`: the card name, a colon and the descriptor, one entry for each card, in card order. A bare number, such as `3`, is a list of one card with no name. The launcher passes it for a device named on its command line, and the tools that open the device themselves (`kms_check`) keep that form.
  - Decision 6: `run/output` names the card (`card1`) beside the connector, not the driver: two cards can have the same driver, and the number of a card does not change during a boot.
  - Decision 1, a card that does not open: the launcher skips it with a log line and passes the other cards. It stops only when no card opens.
  - Decision 2, a late card: the launcher scans the cards again before each run of the frontend and passes a card that came after its start, such as the RP1 card of a Pi 5. A card name that the list does not hold is an error of the frontend, not the first card.
  - Amended by ADR 0032 (proposed), decisions 1 and 7 and the line "It stops only when no card opens": with no card that has a connector, the launcher starts the frontend with `NEPTRON_DRM_FD` set and empty (a list of no cards), and after each exit 69 starts it again every `NO_DISPLAY_WAIT_NS` (1 s), for the whole boot. The error for a missing device stays for a device named on the command line.
- Date: 2026-12-03
- Task: S09

## Context

The launcher opens one DRM device, `/dev/dri/card0` unless its command line names another, keeps it open for its whole life, and gives the frontend the descriptor in `NEPTRON_DRM_FD` (`apps/neptron-launch/src/device.rs`). The launch script of the images names no device. On a Raspberry Pi 3 and on most PCs one card holds every connector and the GPU, so `card0` is right. A PC with two GPUs has two cards with connectors, and each card can have a connector of the same name, such as `HDMI-A-1`.

On a Raspberry Pi 4 and 5 it is not:

- The GPU `v3d` is a DRM device of its own, with no connector. The display device is `vc4`. The order of the two cards is not fixed: the Raspberry Pi documentation shows HDMI on `card1`. With `card0` the frontend can get a card with no output.
- On a Pi 5, composite is on a third device, `drm-rp1-vec`, and HDMI stays on `vc4`. The owner's rule for the Pi 5 (OP-134, Q4) is the Pi 3 rule: HDMI when a display answers, else composite, with no reboot. That rule must see the connectors of two cards.
- Task T117 adds the RGB output of the Pi 5 on the `drm-rp1-dpi` device, a fourth card.

Mesa renders through `kmsro` on a display card with no 3D engine: it finds the `v3d` render node by itself (`docs/spec/raspberry-pi.md`, section 10.6). So the frontend needs the display card of the chosen connector, not the GPU card.

## Decision

1. At start the launcher opens every DRM primary node (`/dev/dri/cardN`) that reports at least one connector, and keeps each one open for its life, as it keeps the one card today. A node with no connector is closed again. A node on which the connector query fails counts as a node with no connector: `v3d` has no KMS, so the query fails there.
2. The launcher passes all of them to each run of the frontend: a list of descriptors with the card name of each, in card order. The single variable `NEPTRON_DRM_FD` becomes that list; the exact form is fixed in the build, with the launcher and the frontend changed in one commit.
3. A device named on the command line of the launcher keeps today's meaning: that card only.
4. The frontend runs the output rule over the connectors of all cards. The card of the chosen connector is the card for KMS and for GBM.
5. NEPTRON drives one connector on one card at a time. Before its first commit on the chosen card, the frontend turns off the CRTC of every other card (an atomic commit with each active CRTC off and its connectors detached). Example: on a Pi 5 the firmware or an earlier run can leave the VEC card active while the frontend picks HDMI. The other cards then stay open in the launcher, with no output. A tier 1 test with fake cards, `other_cards_are_off_before_the_commit_on_the_chosen_card`, checks the order: every other card is off before the first commit on the chosen card.
6. `run/output` names the card driver beside the connector, so each relaunch of a boot opens the same card and the same connector.
7. With no card that has a connector, the launcher reports it as today's error for a missing device.

## Consequences

- A Pi 3 and a PC with one GPU have one card with connectors: the list has one entry, and their behaviour does not change.
- A PC with two GPUs follows the rule of every machine: one connector on one card is driven, and the connectors of the other cards are turned off. Two cards can have a connector of the same name, so the frontend finds a connector by its card and its name, never by its name alone: the capabilities, the EDID and the display watch are those of the driven card.
- The Pi 4 works whatever the order of `vc4` and `v3d`.
- The Pi 5 can drive HDMI or composite in the same boot with no reboot, and T117 adds its RGB card with no new contract.
- The launcher holds more than one descriptor. The driven card keeps its mode on the wire across a relaunch, as one card does today. The other cards stay off.
- The display guard and the validator do not change: one connector on one card is driven at a time. The KMS backend gets one new step, the commit that turns the other cards off. That commit sets no mode, so it needs no `ValidatedMode`.

## Alternatives

- Open the first card with a connector instead of `card0`: fixes the Pi 4, not the Pi 5 rule across two cards, and not T117.
- Let the launcher run the output rule and pass one card: puts the output rule, which needs the settings and the hardware matrix, into the launcher. Rejected: the launcher stays small and decides nothing about displays.
- A fixed card per board in the launch script: breaks when the kernel changes the order, and cannot follow the Pi 5 rule.
