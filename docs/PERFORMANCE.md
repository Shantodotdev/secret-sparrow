# Measurements

Taken on 23 December 2026 with release builds, on a virtual machine with 4 cores of a 2.8 GHz Xeon and 16 GB of memory, without a graphics card. A laptop is likely faster. The vault held 5,000 invented logins and one project with 20 keys, except where noted.

## Agent and CLI

| What                                         | Median  | Range           |
| -------------------------------------------- | ------- | --------------- |
| Unlock with the master password, empty vault | 741 ms  | 723 to 766 ms   |
| Unlock with the master password, 5,000 items | 846 ms  | 824 to 864 ms   |
| Unlock with the PIN                          | 120 ms  | 115 to 136 ms   |
| List all 5,000 items                         | 47 ms   | 37 to 60 ms     |
| Reveal one value                             | 0.5 ms  | 0.3 to 2.7 ms   |
| Change an item and write the vault (2.5 MB)  | 51 ms   | 39 to 56 ms     |
| Import 5,000 logins from CSV                 | 150 ms  | one run         |
| Security report, first time after an unlock  | 1.6 s   | one run         |
| Security report, after that                  | 51 ms   | 44 to 56 ms     |
| `ssp run -- env true`, 20 keys, masked       | 12.0 ms | 10.5 to 19.8 ms |
| The same command without `ssp`               | 3.2 ms  | 2.4 to 4.5 ms   |

Most of an unlock is Argon2id with 256 MiB, which is slow on purpose. The PIN is guarded by a limit of three tries, so it uses a lighter setting.

`ssp run` adds about 9 ms to a command. That covers the check of the caller, the saved rule, decrypting the values and setting up the masking.

Masking works at 495 MB/s, so the program or the terminal is the slower part.

## App

| What                                               | Value                                              |
| -------------------------------------------------- | -------------------------------------------------- |
| Start until the window shows                       | 0.4 s                                              |
| Search in 5,000 items                              | on screen within one frame (17 ms) of a key press  |
| Memory of the app and its web view, unlocked       | 272 MB (PSS)                                       |
| Memory of `sspd` with a small vault                | 16 MB (PSS)                                        |
| Memory of `sspd` with 5,000 items, after an unlock | 46 MB (RSS), 313 MB for a moment during the unlock |
| Processor use of the app when idle                 | about 1% of one core, drawn in software            |

## Measure again

- `cargo test --release -p sspd -- --ignored --nocapture speed` for the lists and the report.
- `cargo test --release -p ssp speed -- --ignored --nocapture` for masking.
- Search was timed in Chromium with the front end's `?scenario=long`.
- The other numbers came from a script that talks to the agent's socket, and from `/proc`.
