# AIS command roadmap (Tim, 2026-12-20)

Source: Tim's "native commands for an AI that inhabits an OS" list (7 groups, ~55 commands).
Decision from Tim's note: namespace under `ais` (`ais orient`, `ais mission`, `ais discretion`), optional aliases.

## Already in rsh (rename/extend, don't rebuild)
| AIS command | rsh today |
|---|---|
| remember / recall / forget | remember, recall, forget (in RAM; move to /vault, add --scope --ttl --importance) |
| watch | watch COND -> CMD |
| papertrail / provenance (partly) | why [PATH] (change journal) |
| simulate | plan CMD (dry run) |
| checkpoint --restore | undo / undo --list |
| heartbeat | health [--json] |
| fieldmanual / capabilities (shell side) | schema [CMD] |
| quartermaster (partly) | /vault/armoury.conf from the wizard |
| standing-orders (file) | /vault/orders.md from the wizard |
| sitrep (partly) | ais status (readiness report) |

## Buildable now, no model needed (deterministic, reads /vault)
orient, whoami, controller, sphere, standing-orders, quartermaster, skills, inspect, mission (--new --resume --status --abort), objective, checkpoint, sitrep, standdown, papertrail, debrief (record), exfil, budget (counters), clearance, discretion (rule engine over orders + armoury + reversibility from plan/undo), escalate (prompt Controller).

## Need the Intelligence Link (piece 2)
briefing (synthesis), intel, dossier, context, assumptions, uncertainty, consequences, sanitycheck, strategize, reflect, verify (judging evidence), recall --semantic, secondopinion, capabilities --model, handoff.

## Later / multi-agent
dispatch, deaddrop, needtoknow, burnnotice, sleeper, signal, comms, loadout, requisition approvals flow.

## First twelve (Tim's pick)
orient, controller, standing-orders, sphere, clearance, mission, recall, quartermaster, skills, assumptions, verify, debrief.
Of these, 10 need no model; assumptions and verify need piece 2 (verify can start as a checklist against objective criteria).

## Core idea to protect
`discretion` backed by real enforcement: dispositions PROCEED, INVESTIGATE, RECONSIDER, REQUISITION, ESCALATE, STAND DOWN.
Enforcement point is rsh's own command dispatcher (every builtin and external run passes through `run()`), so the Agent cannot bypass it from inside the shell.
