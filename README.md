# Lemma CLI (`lemma`)

# About

`lemma` is a command-line tool for building, serving, checking, and deploying lemma wiki projects. It is built for the [Omni Shell Framework](https://github.com/omnishell/omni) and wraps a project-local `omni` + `wiki` installation.

The tool detects the project root from the current directory by looking for `.lemma`, `content/` + `src/`, or `.omni/tools/wiki`. Set `LEMMA_PROJECT` to point at a project explicitly.

# Features

- Project-local omni and wiki installation (`lemma install`, `lemma update`, `lemma uninstall`).
- Incremental builds and full rebuild modes (`lemma site build`, `lemma site build --soft|--clean|--full`).
- Local preview server with optional watch/rebuild mode (`lemma site serve`, `lemma site serve --watch`).
- Deployment to object storage, with incremental uploads and removal of deleted files (`lemma site deploy`).
- Content checks and automatic fixes (`lemma site check`, `lemma site fix`).
- Renaming numbered wiki files (`lemma site move`).
- Wiki author management for pages and `{{ author id=<id> }}` links (`lemma member`).
- Bash completion for commands, flags, paths, and modes.

## Layout

```
init            Omni tool entrypoint, dispatch, help, and completion
mods/helper     Shared configuration, conf generation, core runner, and execution helpers
mods/repo       Install, update, site build/deploy, and serve commands
mods/content    site check, site fix, and site move commands
mods/member     Wiki author (member) management
mods/infra      Cloudflare infrastructure commands (cache purge)
src/            Rust core for check/fix diagnostics, prompts, and Cloudflare API calls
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
lemma site build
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
| `lemma site build` | Incremental build, unminified |
| `lemma site build -s` / `--soft` | Soft full rebuild using caches |
| `lemma site build -h` / `--hard` | Clear incremental caches, restore compiled pages |
| `lemma site build -c` / `--cold` | Remove `dist/` and incremental caches, restore complete site |
| `lemma site build -p` / `--publish` / `--polish` | Cold restore/build with minified publishable HTML |
| `lemma site serve` | Serve the built site |
| `lemma site serve -w` / `--watch` | Watch content and rebuild automatically |
| `lemma site deploy [-j\|--jobs <n>]` | Upload `dist/` to object storage (incremental, deletes removed files) |
| `lemma site check <mode> [path]` | Check links, code, diagrams, indices, syntax, skill compliance, DOIs, or external URLs |
| `lemma site fix <mode> [path]` | Fix links, code, diagrams, indices, or syntax |
| `lemma site move <+N\|-N> [-f\|--from <n>] [-t\|--to <n>]` | Shift numbered wiki filenames up (`+N`) or down (`-N`) |
| `lemma member new\|ls\|get\|set\|rm` | Manage wiki authors (`name` and `url`) |
| `lemma infra cache purge [-d\|--domain <domain>] [-z\|--zone <id>] [-u\|--url <url>] [-n\|--dry-run]` | Purge the Cloudflare cache for the site domain |
| `lemma help [command]` | Show help |

Check modes: `links`, `code`, `diagram`, `index`, `syntax`, `skill`, `terms`, `idea`, `doi`, `urls`, `all`.

`lemma site check doi` validates DOI links in `block.ref` blocks through the DOI Handle API (`doi.org`), including DOIs embedded in publisher URLs. Results are cached in `.cache/doi.tsv` for 24 hours by default; set `LEMMA_DOI_CACHE_TTL` to change the TTL or pass `--offline` (or set `LEMMA_DOI_OFFLINE=1`) to use cached results only.

`lemma site check urls` checks external HTTP(S) links in `block.ref` blocks (using the DOI API for `doi.org` links). Results are cached in `.cache/urls.tsv` for 24 hours by default (`LEMMA_URL_CACHE_TTL`); `--offline` or `LEMMA_URL_OFFLINE=1` uses cached results only. Blocked responses (HTTP 401/403/406/429/451) are reported separately and do not fail the check.
Fix modes: `links`, `code`, `diagram`, `index`, `syntax`, `all`.

`lemma site check index` verifies every glossary `index.wiki`: its globals, root directives, and the exact intro text before `# índice`, which must read `Aqui você encontra definições ligadas ao conceito de/do/da <conceito>`, with the appropriate contraction and where `<conceito>` is the page name.

`lemma site check diagram` verifies diagram structure and also reports expressions in `idea:`/`details:` that look diagrammable but whose definition has no diagram.

`lemma site check terms` also flags expression-only items under universal quantifiers in `idea:`; these should be stated in natural language with links to the terms involved. It builds an index of every defined term and requires each referenciable term appearing in `idea:` to be linked; function words, code spans, emphasis, and Markdown links are ignored.

`lemma site check idea` enforces the stricter vocabulary rule in `:: idea:`, `:: given:` and `:: with:`, including text after code blocks: only function words may appear without a link. It ignores links, code spans, emphasis, and Markdown links, and reports every remaining content word. It also checks link semantics: a definition may not link to itself (the glossary must be a DAG), and a link's label must name the target concept (exact concept names take precedence; plural/gender/verb inflections and shortened forms are accepted, and synonym terms count as aliases). It is a dedicated mode because the existing corpus still contains a backlog of definitions to migrate.

In `skill` mode, conditional lists after `se:`/`então:` must use enumerated items (`1.`, `2.`, ...) even for a single item, occurrences of the feminine noun `entidade` must agree with feminine articles/determiners (`toda entidade`, `uma entidade`, `a entidade`), and expression citations introduced by `isto é,` must read `isto é, vale a [expressão](#expressao-N)` with the link on `expressão`. Expression links preceded by the bare article `a` after a noun/adjective are also flagged when the contraction `na [expressão]` (or `à [expressão]`) is required.

## Move Options

`lemma site move` shifts the numeric prefix of `NN.name` wiki files:

```bash
lemma site move +1                     # add 1 to every numbered file
lemma site move -1 -f 3                # subtract 1 from numbers 3 and above
lemma site move +5 -f 2 -t 10          # add 5 to numbers 2..10
```

`-t/--to` defaults to the last number, and `-f/--from` defaults to the first
number (so the command applies to all numbered files). Files are moved from
the highest number down when increasing and from the lowest up when
decreasing, so batches never overwrite each other.

## Serve Options

```bash
lemma site serve [-w|--watch] [-p|--port <port>] [-o|--open] [--no-open] [-j|--jobs <n>]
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

## Deploy Environment

`lemma site deploy` requires:

```bash
export MGC_OS_ACCESS_ID="..."
export MGC_OS_ACCESS_SECRET="..."
```

Optional overrides: `MGC_BUCKET`, `MGC_DEST_DIR`, `MGC_REGION`.

`-j/--jobs <n>` sets how many files are uploaded concurrently (default: the
CPU count). `WIKI_DEPLOY_JOBS` takes precedence over the flag when set.
`lemma` recompiles `wiki`'s Rust builder when its sources are newer than the
installed binary, so the flag takes effect after a wiki update.

## Cloudflare Cache Purge

`lemma infra cache purge` clears the Cloudflare edge cache for the site's
domain (default `lemmagrp.com`, or the project's `WIKI_DOMAIN`).

```bash
export CLOUDFLARE_API_TOKEN="..."   # token with the Cache Purge permission
lemma infra cache purge
```

Without options the whole zone is purged. To purge selected URLs instead:

```bash
lemma infra cache purge \
  -u https://lemmagrp.com/index.html \
  -u https://lemmagrp.com/defs.html
```

Other options:

```bash
lemma infra cache purge --dry-run          # show the plan without calling Cloudflare
lemma infra cache purge -d example.com     # target another domain
lemma infra cache purge -z <zone-id>       # skip the zone lookup
```

The zone id is resolved from the domain unless `--zone` or
`CLOUDFLARE_ZONE_ID` is set. The lookup needs the `Zone:Read` permission;
with a purge-only token, set the zone id explicitly.
`CLOUDFLARE_EMAIL` plus `CLOUDFLARE_API_KEY`
can be used instead of an API token, and `CLOUDFLARE_API_URL` overrides the
API base URL. The API call is made by the Rust core through `curl`, keeping
the credentials out of the process arguments.

# Requirements

- `bash` >= 4
- `git`
- `curl` (for `site deploy` and `infra cache purge`)
- `rustc` (used to compile the wiki builder/server and the lemma Rust core when needed)

# Migration from `.lemma`

Older lemma projects may still contain a local `.lemma` file. It is no longer required: install this tool through omni, run `lemma install` in the project, and load the tool from the project-local `.omni/tools/lemma` installation. A local `.lemma` shim can be deleted.

# See Also

- [Omni framework](https://github.com/omnishell/omni)
- [Wiki tool](https://github.com/omnishell/wiki)
