# Task F report

- Host suite `bash tests/run.sh` (all names): exit 0 after one fix, 845 tests pass (71 result lines). `tests/wl/run.sh`: all passed. `tests/base/run.sh`: 9 checks pass.
- Fix: tests/commands_test.rs asserted the old `Some(r) if pty => req_ask(chan, r),`; main.rt now guards `pty && chan >= 0` (no PID 1 on installed base). Test updated.
- OMEN: rsync, then `boot/prove.sh mouse session install drift snapboot` exit=0, "Build completed successfully". `boot/build-rattle.sh` exit=0, wrote out/rsh-rattle.
- README: hand count from the proof table: 50 module rows, minus json, records, query (partial) = 47; plus session.rt (2 of 2 functions never_panics, proven by the run above) = 48. "Other" modules 33 -> 34 (base_io is the new one; session left it). Status lines now say 48. New row for session.rt; new section "The installed base (not shipped, tested in QEMU only)".
- Spec: `niri --config` -> `NIRI_CONFIG` environment variable (Task D M3).
- Not run: boot/proof-status.sh (as told).

## Fix round 1
README: other modules 34 -> 35 (87 files = 48 proven + 3 partial + sys + 35, counted); mouse 12 -> 14 and install 25 -> 26 functions (grep never_panics); crash fallback wording; double blank line removed.
