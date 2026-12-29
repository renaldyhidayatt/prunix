# prunix

A native Rust CLI for cleaning Linux development build artifacts, package-manager caches, system caches, and container build data.

Dry-run is the default. Nothing is deleted without `--execute` and explicit confirmation.

## Features

- Project artifact scanning: `target`, `node_modules`, `dist`, `build`, `out`, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.parcel-cache`, `coverage`, `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.tox`, `.gradle`, `cmake-build-*`.
- Language and package-manager cache scanning: Go, Rust, Zig, npm, Yarn, pnpm, Bun, pip, uv, Poetry, Gradle, Maven.
- User system cache scanning: thumbnail cache.
- Container inspection and cleanup for Docker and Podman builder caches and dangling images (volumes are never touched).
- Linux maintenance: APT package archive cache and systemd journal older than 7 days.
- Structured scan reports via `--json`.
- Interactive candidate selection and confirmation before execution.

## Installation

Requires a Rust toolchain (edition 2024) and Linux.

Install to `~/bin`:

```bash
cargo install --path . --root "$HOME"
```

Or build locally:

```bash
cargo build --release
./target/release/prunix --help
```

## Usage

```text
prunix [OPTIONS]
```

| Option | Description |
| --- | --- |
| `-r, --root <DIR>` | Project scan root. Defaults to `$TARGET_CLEAN_ROOT` or `$HOME/Projects`. |
| `-c, --category <NAME>` | `all`, `project`, `language`, `system`, or `container`. Default: `all`. |
| `-m, --min-size <MB>` | Minimum candidate size in MB. Default: `0`. |
| `-l, --limit <N>` | Limit eligible candidates (`0` = all). |
| `-n, --dry-run` | Scan only; never delete (default). |
| `-e, --execute` | Enable cleanup after confirmation. |
| `-y, --yes` | Execute without confirmation. Requires `--execute`. |
| `--json` | Print a structured JSON scan report instead of the table. |
| `-h, --help` | Show help. |
| `-V, --version` | Show version. |

### Examples

```bash
# Default dry-run (deletes nothing)
prunix

# Scan project artifacts only
prunix --category project

# Language caches at least 100 MB
prunix --category language --min-size 100

# Limit to the 20 largest candidates
prunix --category all --limit 20

# Cleanup with interactive confirmation
prunix --execute

# Cleanup without confirmation
prunix --category all --execute --yes

# Container cleanup only
prunix --category container --execute --yes

# Structured scan report
prunix --root ~/Projects --category project --json
```

When running with `--execute` without `--yes`, prunix lists the candidates and asks for a selection:

```text
Select directories [all / 1-5,8 / Enter=cancel]:
```

Then asks for final confirmation:

```text
Confirm execution? [y/N]:
```

## Categories

| Category | Contents |
| --- | --- |
| `project` | Build artifacts and generated directories under `--root` |
| `language` | Global Go, Rust, Zig, Node, Python, and Java caches |
| `system` | User thumbnail cache |
| `container` | Docker/Podman builder caches and dangling images |
| `all` | All categories |

## Safety

- **Dry-run by default** — cleanup only runs with `--execute`.
- **Explicit approval** — `--yes` is rejected without `--execute`.
- **Symlink protection** — symlink candidates are rejected and traversal never follows symlinks.
- **Canonical path checks** — paths are canonicalized and must remain unchanged before deletion.
- **Containment checks** — project candidates must stay under `--root`; language/system candidates must stay under `$HOME`.
- **Mount-point protection** — mount points are rejected using `/proc/self/mountinfo` and device checks.
- **Race-condition mitigation** — `(device, inode)` identity is re-checked immediately before deletion.
- **No filesystem boundary crossing** — recursive deletion uses `openat`/`fstatat`/`unlinkat` with `O_NOFOLLOW` and never crosses into another filesystem.
- **No shell execution** — filesystem operations use direct syscalls; system and container integration invokes programs directly without `sh -c`.
- **Scanner/executor separation** — the scanner is read-only; only the executor has a deletion path.

Never removed automatically:

- Docker/Podman volumes
- Running containers
- Source dependencies
- VM disks or databases
- Non-dangling images

## Structured Report (`--json`)

Main fields:

```json
{
  "version": "2.0.0",
  "root": "/home/user/Projects",
  "category": "project",
  "mode": "dry-run",
  "candidates_scanned": 12,
  "eligible_candidates": 5,
  "estimated_reclaimable_bytes": 123456789,
  "candidates": [
    {
      "path": "/home/user/Projects/app/target",
      "category": "project",
      "size_bytes": 123456789,
      "size_human": "117.7 MB"
    }
  ],
  "container": null
}
```

## Project Structure

```text
src/
├── main.rs
├── lib.rs
├── cli.rs
├── config.rs
├── scanner/
│   ├── mod.rs
│   ├── project.rs
│   ├── language.rs
│   ├── system.rs
│   └── container.rs
├── analyzer/
│   ├── mod.rs
│   └── size.rs
├── safety/
│   ├── mod.rs
│   ├── path.rs
│   └── validation.rs
├── executor/
│   ├── mod.rs
│   ├── filesystem.rs
│   ├── system.rs
│   └── container.rs
└── output/
    ├── mod.rs
    └── table.rs
```

## Development

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

Tests cover project and cache scanning, safety policy, symlink and mount protection, identity/race checks, deletion execution, dry-run default behavior, and JSON reporting.
