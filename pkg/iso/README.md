# AIS installer image (archiso profile overlay)

`boot/build-iso.sh` builds the AIS installer ISO from archiso's `releng` profile plus this overlay:

- `airootfs/`: files added to the live system (root autologin on the serial console too, for QEMU tests).
- The build adds `rsh` (as `/usr/bin/rsh` and `/usr/bin/ais`), the declared lists from `pkg/`
  (`/usr/share/ais/`) and the `ais` package file (`/usr/share/ais-install/`) for `ais install`.
- Packages come from the Arch Linux Archive date in `pkg/archive.date`.

Writing the ISO to a USB stick is a manual step (spec section 10); no script here writes a drive.
