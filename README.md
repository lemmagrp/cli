# Lemma CLI (`lemma`)

# About

**`lemma`** is a command-line tool for building, serving, checking, and publishing lemma wiki projects. It is built for the [Omni Shell Framework](https://github.com/omnishell/omni) and wraps a project-local `omni` + `wiki` installation.

The tool detects the project root from the current directory by looking for `.lemma`, `content/` + `src/`, or `.omni/tools/wiki`. Set `LEMMA_PROJECT` to point at a project explicitly.

# Features

- Project-local omni and wiki installation (`lemma install`, `lemma update`, `lemma uninstall`).
- Incremental builds and full rebuild modes (`lemma build`, `lemma build --soft|--clean|--full`).
- Local preview server with optional watch/rebuild mode (`lemma serve`, `lemma serve --watch`).
- Publishing and remote synchronization (`lemma publish`, `lemma sync`).
- Content checks and automatic fixes (`lemma check`, `lemma fix`).
- Renaming numbered wiki files (`lemma move`).
- Wiki author management for pages and `{{ author id=<id> }}` links (`lemma member`).
- Bash completion for commands, flags, paths, and modes.

## Layout

```
init            Omni tool entrypoint, dispatch, help, and completion
mods/helper     Shared configuration, conf generation, core runner, and execution helpers
mods/repo       Install, update, build, serve, publish, and sync commands
mods/content    Move, check, and fix commands
mods/member     Wiki author (member) management
src/            Rust core for check/fix diagnostics and prompt generation
bin/core        Prebuilt Rust core binary
```

# Install

## Via omni, directly from GitHub

```bash
omni tools use -u https://github.com/lemmagrp/cli.git lemma
```

## From a local checkout

```bash
omni tools use -p /path/to/cli lemma
```

# Project Setup

From the project root:

```bash
lemma install
lemma build
```

`lemma install` creates the project-local `.omni` directory, installs the omni framework and the wiki tool there, installs this CLI in `.omni/tools/lemma`, and registers both `wiki` and `lemma` in `.omni/omnirc` under `ENV_TOOLS`.

The project can then also be used as a regular Omni environment:

```bash
OMNI=/path/to/project/.omni
OMNIRC=/path/to/project/.omni/omnirc
source "$OMNI/omni/init"
```

# Usage

```bash
lemma <command> [options]
```

| Command | Description |
| --- | --- |
| `lemma install` | Install omni, the wiki tool, and this CLI as an omni tool in `.omni` |
| `lemma update` | Update the lemma CLI to the latest version |
| `lemma update -a` / `--all` | Update the CLI and reinstall omni and the wiki tool |
| `lemma uninstall` | Remove `.omni` and the `.bashrc` loader |
| `lemma build` | Incremental build, unminified |
| `lemma build -s` / `--soft` | Soft full rebuild using caches |
| `lemma build -h` / `--hard` | Clear incremental caches, restore compiled pages |
| `lemma build -c` / `--cold` | Remove `dist/` and incremental caches, restore complete site |
| `lemma build -p` / `--publish` / `--polish` | Cold restore/build with minified publishable HTML |
| `lemma serve` | Serve the built site |
| `lemma serve -w` / `--watch` | Watch content and rebuild automatically |
| `lemma publish` | Upload `dist/` to object storage |
| `lemma sync` | Publish and remove deleted remote files |
| `lemma check <mode> [path]` | Check links, code, diagrams, indices, syntax, or skill compliance |
| `lemma fix <mode> [path]` | Fix links, code, diagrams, indices, or syntax |
| `lemma move <up\|down> <step>` | Rename numbered wiki files |
| `lemma member new\|ls\|get\|set\|rm` | Manage wiki authors (`name` and `url`) |
| `lemma help [command]` | Show help |

Check modes: `links`, `code`, `diagram`, `index`, `syntax`, `skill`, `terms`, `all`.
Fix modes: `links`, `code`, `diagram`, `index`, `syntax`, `all`.

`lemma check diagram` verifies diagram structure and also reports expressions in `idea:`/`details:` that look diagrammable but whose definition has no diagram.

## Serve Options

```bash
lemma serve [-w|--watch] [-p|--port <port>] [-o|--open] [--no-open] [-j|--jobs <n>]
```

- Without `--watch`, serves the already built `dist/` directory.
- With `--watch`, watches `content/` and rebuilds into `.watch/`.
- `SERVE_PORT` and `SERVE_OPEN` can be used as defaults.

## Member Management

`lemma member` manages the project's `wiki author` registry. The registered `name` and `url` are used by `author:` page frontmatter and by inline `{{ author id=<id> }}` links.

```bash
lemma member ls
lemma member get <id>
lemma member new <id> -n|--name "<Full Name>" [-u|--url "<https://...>"]
lemma member set <id> [-n|--name "<Full Name>"] [-u|--url "<https://...>"]
lemma member rm <id>
```

`get` shows a single member; `new` requires `--name` when creating a member; `set` keeps any field that is not supplied. Both update an existing ID, and `rm` removes it. Changes are stored in `.omni/omnirc` and preserved across `lemma update -a`.

## Publish Environment

`lemma publish` and `lemma sync` require:

```bash
export MGC_OS_ACCESS_ID="..."
export MGC_OS_ACCESS_SECRET="..."
```

Optional overrides: `MGC_BUCKET`, `MGC_DEST_DIR`, `MGC_REGION`.

# Requirements

- `bash` >= 4
- `git`
- `curl` (for `publish`/`sync`)
- `rustc` (used to compile the wiki builder/server and the lemma Rust core when needed)

# Migration from `.lemma`

Older lemma projects may still contain a local `.lemma` file. It is no longer required: install this tool through omni, run `lemma install` in the project, and load the tool from the project-local `.omni/tools/lemma` installation. A local `.lemma` shim can be deleted.

# See Also

- [Omni framework](https://github.com/omnishell/omni)
- [Wiki tool](https://github.com/omnishell/wiki)
