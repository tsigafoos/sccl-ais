# AIS (Agent in Shell): First-Boot Onboarding, Design

Date: 2026-12-20 · Status: approved by Tim · Scope: piece #1 of 5

## 1. Context and roadmap

AIS turns rsh (the Rattle shell running as PID 1) into the home of a named Agent
that serves its Controller. The full concept is split into five pieces, built in this order:

| # | Piece | Screens | This spec |
|---|-------|---------|-----------|
| 1 | Onboarding wizard + vault + login | 01–13 | **yes** |
| 1b | AIS kernel: own kernel from a stable/LTS release, built on OMEN, needed drivers built in | none | no |
| 2 | Intelligence Link: live model, local first (serial bridge to llama.cpp/Ollama) | 08 | no |
| 3 | Standing Orders: orders read on every Agent request, `orders edit` | 09 | no |
| 4 | Quartermaster + Field Training: tool manifest with clearance levels, skills folder | 10–11 | no |
| 5 | Headquarters layouts beyond The Terminal (framebuffer UI) | 12 | no |

In piece #1, screens 08–12 **record the Controller's choices** to the vault. They wire nothing live.

## 2. Goals and non-goals

Goals:
- On first boot, run all 13 screens with Tim's copy verbatim (Appendix A), then drop into the shell.
- Persist config across reboots in QEMU and on the UEFI USB stick.
- On later boots, require the access code, then greet the Controller by designation.
- Keep the Readiness report truthful: each line reflects a real check.

Non-goals (v1): live model calls, API key entry, network/TLS, encrypted vault, multiple Controllers,
non-Terminal HQ layouts, password recovery inside the OS.

## 3. Boot flow

```
rsh_init (mount /proc /sys /dev /tmp, controlling tty)
  → vault::find_and_mount()   scan block devices for ext4 label AIS-VAULT, retry up to 5 s
      ├─ no vault      → print "AIS: no vault found, running unconfigured" → plain shell
      ├─ vault, no /vault/ais.conf → wizard::run() → write config → greeting → shell
      └─ vault + ais.conf → login (3 tries, echo off) → greeting → shell
                              └─ 3 failures → "Clearance denied." → power off after 5 s
```

Greeting picks "Good morning/afternoon/evening" from RTC time (UTC) plus the stored named `timezone` (with US/EU/AU/NZ daylight saving rules, src/zones.rt), or a typed `utc_offset` for "Other".
If the vault is mounted read-only or a write fails, the wizard says so and continues to a plain shell
(config is not half-written; see 4.1).

## 4. Units

### 4.1 `src/vault.rt` (new)
- `find_and_mount() -> Option<Vault>`: lists `/sys/class/block/*` entries that have a `partition` file,
  reads 16 bytes at offset 1144 of `/dev/<name>` (ext4 superblock `s_volume_name`), and mounts the first
  one labelled `AIS-VAULT` at `/vault` (ext4, rw, `noatime`) through `sys::mount`. Retries every 250 ms for 5 s.
- `read_conf() -> Result<BTreeMap<String,String>, String>`: parses `key=value` lines; `#` comments; values
  run to end of line.
- `write_conf(&map)`: writes `/vault/ais.conf.tmp`, then renames it to `/vault/ais.conf` (atomic on ext4).
- `write_file(rel, text)`: the same temp-then-rename for other vault files.

`/vault` layout after the wizard:
```
/vault/ais.conf        controller, seal, sphere, timezone [utc_offset], agent, provider, model, endpoint,
                       autonomy, tone, escalation, hq, created
/vault/orders.md       Standing Orders generated from screen 09 choices (Controller may edit)
/vault/armoury.conf    tool -> clearance (from screen 10)
/vault/skills/README.md
```

### 4.2 `src/seal.rt` (new)
- SHA-256 in Rattle (Rust dialect), so Rattle proves it memory safe.
- `seal(code) -> String`: 16-byte salt from `/dev/urandom`, 100,000 rounds of `h = sha256(h || salt || code)`,
  stored as `sha256i$100000$<salt hex>$<hash hex>`.
- `check(code, stored) -> bool`: recomputes and compares in constant time.

### 4.3 `src/wizard.rt` (new)
- Screens are data: `Screen { number, title, body: &[&str], fields: &[Field], button }`.
- `Field` kinds: `Text { label, key, required }`, `Secret { label, key }` (asked twice, must match, min 8 chars),
  `Choice { label, key, options }`, `Info`.
- `run(vault) -> Result<Conf, String>`: clears the screen (`ESC[2J ESC[H`), types the body with a
  typewriter effect (about 12 ms/char; any key finishes the screen at once), reads the fields,
  shows the button text, waits for Enter. `back` at any prompt returns to the previous screen.
- Writes everything at the end (screen 13), so an aborted wizard leaves no config.

Screen-to-config mapping:

| Screen | Input | Stored |
|--------|-------|--------|
| 01–02 | none | |
| 03 | Controller designation (text) | `controller` |
| 04 | access code ×2 (secret) | `seal` |
| 05 | Sphere designation (numbered suggestions, type your own, or `?`); time zone by region then city list (Other = typed offset) | `sphere` (hostname: lowercased, spaces to `-`), `timezone`, `utc_offset` only for Other |
| 06 | Agent codename (numbered suggestions, type your own, or `?` = Let the Agent choose) | `agent` |
| 07 | none, shows INITIALIZATION block | |
| 08 | provider: Local (llama.cpp) / Ollama / Anthropic / OpenAI / None yet; model (suggested list per provider, or type a name; skipped for None yet); endpoint (default shown, Enter accepts) | `provider`, `model`, `endpoint` |
| 09 | autonomy: Ask first / Act and report / Full discretion; tone: Formal / Dry wit / Terse; escalation: Always confirm destructive actions / Confirm only irreversible | `autonomy`, `tone`, `escalation` + `/vault/orders.md` |
| 10 | info: lists Standard Issue mapped to rsh commands (below) | `/vault/armoury.conf` |
| 11 | info: training programme | `/vault/skills/README.md` |
| 12 | layout: The Terminal (others shown as "future deployment", not selectable); `Skip for Now` = Terminal | `hq` |
| 13 | none, shows Readiness report, then sign-off | |

Screen 10 mapping (v1):

| Standard Issue | rsh commands | Status |
|----------------|--------------|--------|
| Shell and command execution | builtins, external programs | ISSUED |
| File and document management | ls, find, mkdir, touch, cp, mv, plan, undo | ISSUED |
| Search and reconnaissance | find, ps, health, mem, uptime, watch | ISSUED |
| Browser and network services | none | NOT YET ISSUED |
| Communications | none | NOT YET ISSUED |
| Memory and intelligence storage | remember, recall, forget | ISSUED |
| External tools and integrations | none | NOT YET ISSUED |

### 4.4 Readiness report (screen 13 and `ais status`)
Each line is a real check:

| Line | READY value when | Otherwise |
|------|------------------|-----------|
| Controller Identity | `controller` set | MISSING |
| Security Clearance | `seal` parses | MISSING |
| Sphere of Influence | `sphere` set | MISSING |
| Agent Identity | `agent` set | MISSING |
| Intelligence Link | (piece #2) | PENDING / NOT CONFIGURED (`None yet`) |
| Standing Orders | `/vault/orders.md` exists | MISSING |
| Standard Operating Procedures | same file has an SOP section | MISSING |
| Equipment | `/vault/armoury.conf` exists | MISSING |
| Field Training | `/vault/skills/` exists | MISSING |
| Headquarters | `hq` set | MISSING |
| OPERATIONAL STATUS | all but Intelligence Link ready → `READY (LIMITED)`; all ready → `READY` | `NOT READY` |

The ready values use Tim's words: VERIFIED, ESTABLISHED, DESIGNATED, ASSIGNED, SECURE, RECEIVED,
ACKNOWLEDGED, ISSUED, COMPLETE, ESTABLISHED.

### 4.5 `src/main.rt` changes
- After `sys::init()`: call `vault::find_and_mount()`, then wizard or login as in section 3.
- New builtin `ais`: `ais status` (readiness report), `ais reset` (asks for the access code, then renames
  `ais.conf` to `ais.conf.bak` and reruns the wizard).
- `help` and `schema` list `ais`. The prompt shows `<agent>@<sphere>` once configured.

### 4.6 `c/rsh_sys.c` + `src/sys.rt` (trusted additions)
- `rsh_mount(source, target, fstype, flags) -> i32`: wraps `SYS_mount`.
- `rsh_echo(on) -> i32`: `TCGETS`/`TCSETS` ioctl on fd 0, toggling `ECHO`.
- `rsh_sethostname(name) -> i32`: wraps `SYS_sethostname`.
Exposed in `sys.rt` as `sys::mount`, `sys::echo`, `sys::set_hostname`, with axioms like the existing ones.

### 4.7 `boot/make-usb-image.sh`
- Adds partition 2: 32 MiB, GPT type 8300, name `AIS-VAULT`.
- Formats it with `mkfs.ext4 -F -L AIS-VAULT -E offset=<bytes> <img> 32M`: no root, no loop device.
- New flag `--fresh-vault` (default) vs `--keep-vault OLD.img` copies partition 2 from an older image
  so rebuilding the EFI file doesn't wipe the config.
- Kernel check: ext4 must be built in (`CONFIG_EXT4_FS=y`, true on Ubuntu 6.8). If it is a module, the
  initramfs `--modules` list gains `fs/ext4/ext4` and its dependencies (`jbd2`, `mbcache`, `crc16`).

## 5. Error handling
- No vault: plain shell with a warning, no wizard (avoids a wizard whose answers vanish at power off).
- Vault write fails: wizard reports `AIS: could not save (<error>)`, nothing is written, plain shell.
- Corrupt `ais.conf` (missing `seal`): treated as not configured; the old file is kept as `ais.conf.bad`.
- Forgotten access code: no in-OS recovery. Recovery is to mount the stick on another machine and delete
  `ais.conf`, documented in the README.
- Ctrl-C in the wizard: ignored (PID 1 must not exit); `back` and re-entry cover mistakes.

## 6. Testing
- Host tests (rustc stand-in): SHA-256 against NIST vectors (`""`, `"abc"`, the 448-bit message); `seal`/`check`
  round trip and a wrong-code rejection; `read_conf`/`write_conf` round trip, including values with `=` and spaces.
- QEMU (`run-qemu-uefi.sh`) on a fresh image: wizard runs; enter values; the report shows `READY (LIMITED)`.
- Reboot the same image: access code prompt; wrong ×3 powers off; right code greets with the codename.
- Image with no vault partition: plain shell with the warning.
- `--keep-vault` rebuild: config survives.
- `ais reset`: wrong code refuses; right code reruns the wizard.

## 7. Open items for later pieces
- Piece #2 decides how API keys are stored (the vault is unencrypted in v1).
- Piece #3 defines the orders.md format the Agent reads.
- Piece #4 turns armoury.conf into enforced clearance levels.

## Appendix A: Screen copy (verbatim from Tim)

### 01 / Welcome
Welcome to Agent in Shell.
An experiment in computing, artificial intelligence, and the delegation of authority.
Within the Shell resides an Agent, embedded into the very fabric of its operating environment. Capable of observation, interpretation, and action, the Agent exists to further the interests of its Controller.
Before operations can commence, certain arrangements must be made.
[ Proceed ]

### 02 / The Controller
The Controller is the administrator, principal, architect, and ultimate beneficiary of the Agent's activities. Operating overtly or covertly, the Controller directs, influences, or otherwise conspires to bring about desired outcomes within the Shell and throughout its sphere of influence.
The Controller may issue explicit directives, establish standing orders, manipulate environmental conditions, or simply allow the Agent to exercise its own discretion.
The extent of the Controller's involvement is known only to the Controller.
Or so the Controller believes.
[ Assume Control ]

### 03 / Establish Identity
Every operation requires a responsible party.
Choose the identity by which you will be known to the Agent and recognized throughout the Shell.
Controller designation
Aliases are perfectly acceptable. In some circles, encouraged.
[ Confirm Identity ]

### 04 / Establish Clearance
Access to the Shell and its privileged operations is restricted to authorized personnel.
Establish a confidential access code to authenticate your identity and exercise your authority as Controller.
Access code / Confirm access code
Trust is a fundamental component of intelligence work. Verification is another.
[ Secure Access ]

### 05 / Sphere of Influence
Every Agent requires a theatre of operations.
The Sphere of Influence encompasses the environment in which the Agent resides and the resources, systems, and services over which it may exercise its delegated authority.
Assign a designation to this Sphere. It will serve as the identity of this installation within the wider network.
Sphere designation
The extent of your influence may change. Ambition is encouraged.
[ Establish Sphere ]
(Added: suggested designations; local time zone picked from a list by region.)

### 06 / The Agent
An identity has been established. Authority has been secured. A theatre of operations has been designated.
One introduction remains.
Your Agent will reside within the Shell, observing its environment, carrying out assignments, and attending to matters of interest on your behalf.
You may now assign your Agent a codename.
Agent codename
Choose carefully. You may find yourself saying it quite often.
[ Activate Agent ]
(Added option: `?` = Let the Agent choose.)

### 07 / Operational Readiness
```
AIS // INITIALIZATION

Controller       : RECOGNIZED
Clearance        : ESTABLISHED
Sphere           : ESTABLISHED
Shell            : ONLINE
Agent            : ACTIVE

Awaiting instructions...
```
Agent: Good evening, Control.
I've taken the liberty of familiarizing myself with our surroundings.
I believe we're going to get along rather well.
[ Enter Shell ]  (in the full flow this continues to Phase II)
("evening" follows the local time of day; "Control" stays as written, it is the Agent's form of address.)

### Phase II · Operational Onboarding

### 08 / Intelligence Acquisition
An Agent is only as effective as the intelligence at its disposal.
Before your Agent can begin operations, a suitable source of intelligence must be established. You may enlist the services of an external provider or maintain your own intelligence apparatus.
- Select Intelligence Provider — Choose your AI provider.
- Establish Communications — Select the API and model.
- Authenticate — Supply the necessary credentials.
- Verify Connection — Confirm that intelligence services are operational.
The reliability of foreign intelligence is a matter of ongoing debate.
[ Establish Intelligence Link ]

### 09 / Standing Orders
Every Agent requires direction. Particularly those capable of thinking for themselves.
Establish the fundamental instructions, preferences, and Standard Operating Procedures (SOPs) that will govern your Agent's conduct across all operations.
Standing Orders
- Primary objectives and responsibilities
- Communication style and personality
- Operating principles and constraints
- Levels of autonomy and delegated authority
- Authorization and escalation requirements
- Reporting and documentation procedures
These instructions may be amended at any time by the Controller.
In the absence of specific orders, good judgment will be expected.
[ Issue Standing Orders ]

### 10 / Meet the Quartermaster
Intelligence alone will only get you so far.
The Quartermaster is responsible for the acquisition, maintenance, and distribution of the tools and equipment necessary to conduct operations within the Sphere.
Your Agent will be introduced to its standard-issue equipment, instructed in its use, and made aware of the conditions under which each instrument may be deployed.
Standard Issue
- Shell and command execution
- File and document management
- Search and reconnaissance
- Browser and network services
- Communications
- Memory and intelligence storage
- External tools and integrations
Additional equipment may be requisitioned as operational requirements dictate.
Do try to bring everything back in working order.
[ Visit the Armoury ]

### 11 / Field Training
Possession of the appropriate equipment does not necessarily imply competence in its use.
Your Agent will now undergo orientation, reviewing the knowledge, skills, procedures, and available resources necessary to conduct operations successfully.
Training Programme
- Read the operational orientation.
- Familiarize yourself with the Shell and its environment.
- Review standing orders and applicable SOPs.
- Inventory available skills and capabilities.
- Identify and acquire mission-specific skills.
- Verify operational proficiency.
Prior to undertaking any assignment, the Agent is expected to consult the relevant training materials and identify any deficiencies in its capabilities.
The best operatives know what they don't know.
[ Commence Training ]

### 12 / Establish Headquarters
Every operation needs a base.
Configure the environment from which you will oversee operations, review intelligence, communicate with your Agent, and exercise Control.
Select a base layout
- The Terminal — A traditional command-line environment.
- The Bureau — A structured desktop workspace.
- The Situation Room — An operational dashboard.
- The Safe House — A minimal, distraction-free environment.
Personalize your environment
Advanced interface configuration will be available in a future deployment.
[ Select Layout ] [ Skip for Now ]

### 13 / Mission Readiness
```
AIS // OPERATIONAL READINESS REPORT

  Controller Identity ............ VERIFIED
  Security Clearance ............. ESTABLISHED
  Sphere of Influence ............ DESIGNATED
  Agent Identity ................. ASSIGNED
  Intelligence Link .............. SECURE
  Standing Orders ................ RECEIVED
  Standard Operating Procedures .. ACKNOWLEDGED
  Equipment ...................... ISSUED
  Field Training ................. COMPLETE
  Headquarters ................... ESTABLISHED

  OPERATIONAL STATUS ............. READY
```
(v1 shows real values per section 4.4.)

Agent: Control, this is Agent [Codename].
I've reviewed your instructions, inspected the equipment, familiarized myself with the territory, and made the necessary arrangements.
The Quartermaster has expressed some reservations about my expense account.
Otherwise, everything appears to be in order.
What shall we get ourselves into?
[ Begin Operations ]

Login greeting (later boots): "Good <morning|afternoon|evening>, <Controller>." followed by
"Agent <Codename>, standing by."
