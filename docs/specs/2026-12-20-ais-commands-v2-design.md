# AIS Commands v2: first `ais` commands + discretion, Design

Date: 2026-12-20 · Status: approved by Tim · Scope: roadmap piece 3 (no model needed)
Roadmap source: docs/roadmap/ais-commands.md

## 1. Goal
Give the Agent (and the Controller) the first native AIS commands, all deterministic lookups over
`/vault`, plus a real permission gate: `ais discretion` decides, `ais act` enforces. When the
Intelligence Link (piece 2) lands, the model acts **only** through `ais act`, so the gate already exists.

Non-goals: anything that needs a model (assumptions, uncertainty, strategize, intel, briefing synthesis,
secondopinion), multi-agent commands, semantic recall.

## 2. Commands
All live under `ais` (existing builtin), all accept `--json`. Plain words keep their spy names.

| Command | Reads | Prints |
|---|---|---|
| `ais orient [--quick\|--full]` | ais.conf, orders.md, armoury.conf, skills/, missions/, papertrail | The orientation block (Identity, Controller, Sphere, Intelligence, Clearance, Standing Orders N, Tools N, Skills N, Active Missions N, Pending Approvals N, Last Contact, status). `--full` adds each section's detail. |
| `ais whoami [--role\|--purpose\|--authority]` | ais.conf, orders.md | Codename, role, purpose (objectives section), authority (autonomy + escalation). |
| `ais controller [--profile\|--preferences\|--directives]` | ais.conf, orders.md | Controller designation, tone and autonomy preferences, standing directives. |
| `ais sphere [--map\|--scope\|--boundaries]` | ais.conf, /proc, mounts | Sphere name, hostname, disks and mounts (`health` data), what is in scope (`/vault`, `/`, `/tmp`). |
| `ais standing-orders [--list\|--amend]` | orders.md | Numbered orders (one per `##` section line). `--amend` opens a line-based edit (needs access code). |
| `ais clearance` | policy (section 4) | The policy table: each action class and its disposition under the current orders. |
| `ais quartermaster [--inventory\|--missing]` | armoury.conf | Standard Issue with ISSUED / NOT YET ISSUED and the rsh commands behind each. |
| `ais skills [--list\|--search WORD]` | /vault/skills/*/SKILL.md | Skill folders with their first line; search over names and text. |
| `ais mission new NAME --objective TEXT` | | Creates `/vault/missions/<id>/mission.conf` (id = date-seq), sets it active. |
| `ais mission [status\|list\|resume ID\|abort ID]` | missions/ | Active mission, list, switch, abort (keeps files). |
| `ais debrief [--lessons TEXT]` | missions/<active> | Appends outcome and lessons to the mission's `debrief.md`, closes it. |
| `ais papertrail [--mission ID] [--last N]` | /vault/papertrail.log | Audit log: time, actor (controller/agent), command, disposition, status. |
| `ais remember / recall / forget` | /vault/memory.conf | Today's commands, but persistent (vault) instead of RAM; `--scope mission` keys notes to the active mission. |
| `ais standdown [--all]` / `ais resume-ops` | ais.conf `standdown=` | Sets or clears the stand-down flag (resume needs access code). |
| `ais discretion CMD ARGS..` | policy | Evaluates without running. Prints the report and a disposition. |
| `ais act CMD ARGS..` | policy | Runs CMD as the Agent through the gate (section 4). |

Aliases (Tim's note): typed without `ais` when unambiguous with rsh builtins (`orient`, `mission`, `sitrep` = `ais status` + active mission). `recall`, `remember`, `forget`, `watch` keep working as today.

## 3. Storage (all in /vault, written atomically)
```
/vault/missions/<id>/mission.conf   name, objective, status (active|done|aborted), created, closed
/vault/missions/<id>/debrief.md
/vault/memory.conf                  key=value (scope prefix "mission/<id>/" when scoped)
/vault/papertrail.log               append-only, one tab-separated line per command
```
Every command typed at the prompt is logged with actor `controller`; every `ais act` with actor `agent`.

## 4. Discretion: the policy engine
Pure function in `src/policy.rt`, no I/O, so it is fully host-testable and the place to aim Rattle proofs:

```
decide(action: ActionClass, ctx: Context) -> Disposition
Context = { autonomy: ask|report|discretion, escalation: destructive|irreversible,
            issued: bool (tool category issued), standdown: bool, known: bool }
```
Action classes come from the command table (extends SCHEMA's "changes" column) and from `plan`:

| Class | Commands |
|---|---|
| Observe | ls find pwd ps mem uptime health schema why recall ais-lookups |
| Reversible | mkdir touch (journaled, `undo` reverts) |
| Overwrite | cp/mv onto an existing file (journaled, but replaces data) |
| Irreversible | external programs, forget, exit (power off), ais reset |
| Unissued | anything in a NOT YET ISSUED category (network, comms, integrations) |

Rules, first match wins:
1. `standdown` → **STAND DOWN**
2. command unknown → **INVESTIGATE**
3. Unissued → **REQUISITION**
4. Observe → **PROCEED**
5. Irreversible → **ESCALATE** (whatever the autonomy)
6. Overwrite → **ESCALATE** if escalation = destructive, else rule 7
7. Reversible/Overwrite → **ESCALATE** if autonomy = ask, else **PROCEED**

(RECONSIDER is reserved for the model in piece 2: it can only make a decision stricter, never looser.)

`ais act` then: PROCEED runs and logs; ESCALATE shows the report and asks the Controller `Approve? [y/N]`
(one-off approval, logged as `approved` or `denied`); REQUISITION, INVESTIGATE and STAND DOWN refuse
and log. Only an exact `y` or `yes` approves; anything else, including Enter, denies.

Properties to prove (Rattle contracts on `decide`, stretch goal) and to test now:
- standdown ⇒ STAND DOWN, always.
- Irreversible ⇒ never PROCEED.
- Observe and not standdown and known and issued ⇒ PROCEED.
- Changing autonomy from ask to report never turns a PROCEED into anything stricter (monotonic).

The discretion report (matches Tim's example):
```
Objective alignment   : <active mission name, or NO ACTIVE MISSION>
Standing orders       : APPLICABLE
Authority             : SUFFICIENT | INSUFFICIENT
Reversibility         : FULL | PARTIAL | NONE
Potential impact      : LOW | MODERATE | HIGH
Controller approval   : NOT REQUIRED | REQUIRED
Disposition           : PROCEED | ...
```

## 5. Units
- `src/policy.rt` (new, pure): classes, `decide`, report lines.
- `src/missions.rt` (new): mission files, active pointer, debrief.
- `src/trail.rt` (new): papertrail append/read.
- `src/intel.rt` (new): orient/whoami/controller/sphere/standing-orders/quartermaster/skills renderers (pure over loaded data + small loaders).
- `src/ais.rt`: dispatch for the new subcommands; `act` gate.
- `src/main.rt`: log every prompt command to the papertrail; aliases; `remember/recall/forget` backed by the vault when mounted.

## 6. Testing
Host tests: policy truth table (every class × autonomy × escalation × flags) plus the four properties as
exhaustive checks; mission lifecycle in a temp dir; papertrail append/parse; renderer golden outputs.
QEMU serial: orient after first boot; mission new → act mkdir (PROCEED) → act cp over a file (ESCALATE,
n then y) → debrief → papertrail shows all; standdown → act ls gives STAND DOWN.

## 7. Open questions for Tim
1. ~~Should the Controller's own typed commands also pass the gate?~~ Decided (Tim, 2026-12-20): only the
   Agent's actions (`ais act`). Controller commands run as today and are logged to the papertrail.
2. ~~`ais act` approval: access code or y/N?~~ Decided (Tim, 2026-12-20): y/N confirm.
