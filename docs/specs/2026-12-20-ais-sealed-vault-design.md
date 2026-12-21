# AIS sealed vault (screen 04b) — design

Status: built on `feat/sealed-vault`, host tests pass, QEMU test pending.
Decision (Tim, 2026-12-20): standard LUKS2 via cryptsetup, keyed by the access code.

## Why
The vault holds the Controller's config, missions, papertrail, history and receipts. On a USB stick it is
readable by anyone who plugs it in. Sealing makes the stick useless without the access code. The vault was also
only 33 MB of a 114 GB stick; the same screen can claim the rest.

## Screen 04b — Secure the Vault (draft copy, for Tim's review)
> Your access code will also seal the vault.
> Sealed, its contents are encrypted on the device itself. Without the code, the device reveals nothing.
> Not to a thief, not to a curious colleague, and not to you, should you forget it.

Choices (Enter = 1):
1. `seal-all` — seal and claim the whole device (recommended)
2. `seal` — seal, keep the vault its current size
3. `open` — leave it unsealed

Aside: "There is no recovery. That is rather the point."
Skipped when the vault is already sealed (re-run via `ais reset`) or the image lacks the tools.

## Layout on disk
| Layer | Name |
|---|---|
| GPT partition | partlabel `AIS-VAULT`, type 8309 (Linux LUKS) |
| LUKS2 header | label `AIS-VAULT`, aes-xts-plain64, argon2id |
| mapped device | `/dev/mapper/aisvault` |
| filesystem | ext4, label `AIS-DATA`, mounted at `/vault` |

`vault::find()` reads the partition's first bytes: LUKS magic `LUKS\xba\xbe` v2 with label AIS-VAULT → Sealed,
an ext4 AIS-VAULT → Plain. Retries 5 s for slow USB.

## Flows
- **Seal (first boot):** umount /vault → (seal-all) `sgdisk -e`, delete and recreate the vault partition from
  the same start to the end, type 8309, BLKRRPART → `cryptsetup luksFormat` → open → `mke2fs -t ext4 -L AIS-DATA`
  → mount → write config. Any failure remounts the plain vault and records `vault=open`; nothing is lost because
  the plain vault is empty on first boot.
- **Boot:** sealed → one prompt: code opens LUKS and is then checked against the config seal. 3 failures → power off.
  Sealed but empty config → first-boot wizard again.
- **`ais reset`:** old code from login; if the new code differs, `cryptsetup luksChangeKey`.

## Key handling
The code goes to `/tmp/.ais-key` (initramfs RAM, mode 0600) for one command and is removed after. Never on disk.
`DM_DISABLE_UDEV=1` and `--disable-locks` because there is no udev and no /run/lock.

## Image and kernel
- `build-initramfs.sh --vault-tools` copies cryptsetup, mke2fs, sgdisk + ldd libraries + loader (~7 MB gz).
  Verified in a chroot of the image: all three run, `luksFormat` makes a LUKS2/argon2id/aes-xts volume.
- `boot/kernel/ais.config` adds MD, DM, DM_CRYPT, CRYPTO_USER_API_SKCIPHER/HASH, AES_NI, EFI_PARTITION.

## Testing
- Host: `tests/run.sh` (wizard 04b default + skip, LUKS2 header label parse, cryptsetup label if present).
- QEMU (laptop, scratch copy, disk grown to ~2 GB): seal-all grows and seals; reboot asks once and unlocks;
  wrong code ×3 powers off; `ais reset` re-keys; `open` choice still works.
- Never on Tim's own `out/ais.img` or stick without his go-ahead.

## Not in scope
Recovery keys, TPM, keyfile-on-another-device, re-encrypting an existing plain vault with data in it.
