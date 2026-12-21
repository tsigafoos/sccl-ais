# AIS skills catalog

Approved by Tim as a starting point (2026-12-20): "some of the skills will need to be elaborated on and also have the
ability to install outside skills but as a start it is good". Working draft with all 34 skills and status:
https://claude.ai/artifact/9W9YzNC69pR9z9bYTsKyoo

- Shipped (src/skills.rt): the 28 Ready skills.
- Waiting on a command: file-editing (`edit`), data-compare (`diff`), boot-diagnosis (`dmesg`).
- Waiting on equipment: web-research (network), messaging (comms), calendar (integrations).
- Outside skills: `ais skills install PATH | --stick [--replace]`; checks: SKILL.md with name + description,
  at most 32 files, 1 MB, one folder deep.
