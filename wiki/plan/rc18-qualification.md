# 0.2.0 qualification report for RC18

**Waimanu Linux® distribution**

**Decision** — Technical baseline recorded. Product acceptance and release
authorization remain pending. These results belong to the two images below.
The subsequent maintenance changes in `468b896590fd` require another build.

## Identity

| Input | Value |
| --- | --- |
| Source commit | `0be8d35fa85ec0d3b7a2bfa0f52511b8db216c21` |
| Full ISO SHA-256 | `c550c11199ebabbd8d64d9af4c7a2710c0d0b8c75d8d891b8a15214330b9c989` |
| Degraded ISO SHA-256 | `144333de249dd6cfd3b20dddcc65f3851028cc4b889072f1229012415d4f2b51` |
| Build dependency audit SHA-256 | `6559f6a8ddb813bf6ecfba4b6ae0bdf2379f28c28df9150878086107ebbbce44` |
| Baseline review SHA-256 | `4e1d29f9c6ea9eeb5d6a0b0a92dc30cf7d13e907389a961bdd716de1a31cce90` |

The reviewer at `d0ca2c74b665` added per-round diagnostics. The installed
probes, media and thresholds remained unchanged. Use the review and its
original files together. A newer dependency audit is a separate record.

## Installed behavior

Both profiles passed UEFI installation, restart, concurrent sessions, SSH,
local maintenance and functional recovery. The recorded application snapshots
contain 188 checks on Full and 172 on Degraded, with 167 descriptions in
common. The Full run included kernel enforcement. The Degraded application
was also checked on the installed disk. Test counts overlap across suites.

The upgrade trial started from
`0073ca52aa5a71a27ca2bc80748290b077024651`. The command schema and catalog
moved from 103/7 to 116/8, reached `CONFIRMED` and returned to 103/7 after
rollback. The application data digest matched at each stage. The offline
review covered 37 checks on Full and 35 on Degraded.

## Recovery after disk loss

Each trial restored 10 GiB and verified 163,840 journal entries. RPO measures
how much committed work could be lost in time. RTO measures elapsed recovery
time. Smaller values are better.

| Profile | RPO, seconds | RTO, seconds |
| --- | ---: | ---: |
| Full | 425.567 | 1,032.786 |
| Degraded | 201.140 | 617.125 |
| Maximum | 900 | 3,600 |

## Capacity baseline

Each 600-second run recorded 39 transactions. The local columns below use
p95 milliseconds. Echo and navigation show the larger value across the two
screen sizes. SSH was measured separately. The reference workload and
resource checks are defined in [installed qualification](../architecture/installed-capacity.md).

| Profile | Echo | Navigation | Indexed read | Listing |
| --- | ---: | ---: | ---: | ---: |
| Full | 2.60 | 2.79 | 82.03 | 49.75 |
| Degraded | 2.53 | 2.28 | 72.28 | 24.53 |
| Maximum | 100 | 100 | 1,000 | 1,000 |

The [previous record](history.md) includes earlier trials and their
variability. Retain each attempt, including failures. A short run cannot
establish 24-hour stability.

## Open decisions

- **N05** requires 86,400 continuous seconds on each profile and independent
  replay of each result. Do not combine interrupted intervals.
- **N07** requires [operator exercises](gates/exercises.md). The initial
  worksheet has 32 empty observations. The private rehearsal supplied no
  participant decisions.
- **N08** has [29 constrained versions](../DEPENDENCIES.md#constrained-versions).
- **F13** requires the owner to resolve the 16 local license declarations
  shared by the two inventories. Both contain 248 Cargo packages and 42
  builder packages. Full lists 145 user-space and 33 kernel inputs. Degraded
  lists 136 and 31 respectively.

The offline rehearsal did not sign or authorize a public distribution.
See [qualification](gates/System-qualification.md) for the procedure and
[checkpoint](resume.md) for the next review.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
