# About

`lemma` is the [lemma group](https://lemmagrp.com) CLI, used to build/deploy the website and to manage internal settings.  It is built as a tool for the [omni](https://github.com/omnishell/omni).

# Install

The basic dependencies to install `lemma` are:
1. `bash`
2. `git`
3. `curl`

You can install `lemma` directly with `curl` or `wget`, as follows

- with `curl`:
```bash
source <(curl -fsSL https://raw.githubusercontent.com/lemmagrp/cli/main/install)
```

The installation creates `$HOME/.lemma/` directory, which is used by the `lemma` CLI.

# Init

After installing, you should _initialize_ your `lemma` workspace. To do so, execute

```bash
lemma init <dir>
```

The above:
1. uses `$LEMMA` as the workspace when it is already set; otherwise creates `<dir>/lemma` and sets `$LEMMA=<dir>/lemma`;
2. clones `lemmagrp/website` into `$LEMMA/website` (or reuses the existing website repository);
3. installs `omni` and `wiki` under `$HOME/.lemma/omni`;
4. configures the website in `$HOME/.lemma/omni/omnirc`.

# Update

Update the installation with:

```bash
lemma update cli    # update the CLI under $HOME/.lemma/cli
lemma update wiki   # update omni and wiki under $HOME/.lemma/omni
lemma update all    # update everything
```

# Website

To handle the website you should use commands `lemma site <command>`.

| Command | Description |
| --- | --- |
| `lemma site build` | Incremental build, unminified |
| `lemma site build -s` / `--soft` | Soft full rebuild using caches |
| `lemma site build -h` / `--hard` | Clear incremental caches, restore compiled pages |
| `lemma site build -c` / `--cold` | Remove `dist/` and incremental caches, restore complete site |
| `lemma site build -p` / `--publish` / `--polish` | Cold restore/build with minified publishable HTML |
| `lemma site serve` | Serve the built site |
| `lemma site serve -w` / `--watch` | Watch content and rebuild automatically |
| `lemma site deploy [-j\|--jobs <n>]` | Upload `dist/` to object storage (incremental, deletes removed files) |
| `lemma site check <mode> [path]` | Check links, code, diagrams, indices, syntax, skill compliance, research pages, DOIs, or external URLs |
| `lemma site fix <mode> [path]` | Fix links, code, diagrams, indices, or syntax |
| `lemma site move <+N\|-N> [-f\|--from <n>] [-t\|--to <n>]` | Shift numbered wiki filenames up (`+N`) or down (`-N`) |

For details we refer to the lemma [website](https://github.com/lemmagrp/website) documentation.

# Cloning

Additional `lemmagrp` repositories can be cloned into `$LEMMA`:

```bash
lemma clone cli
lemma clone infra
lemma clone papers
```

# Members

`lemma member` manages the project's `wiki author` registry. The registered `name` and `url` are used by `author:` page frontmatter and by inline `{{ author id=<id> }}` links.

```bash
lemma member ls
lemma member get <id>
lemma member new <id> -n|--name "<Full Name>" [-u|--url "<https://...>"]
lemma member set <id> [-n|--name "<Full Name>"] [-u|--url "<https://...>"]
lemma member rm <id>
```

`get` shows a single member; `new` requires `--name` when creating a member; `set` keeps any field that is not supplied. Both update an existing ID, and `rm` removes it. Changes are stored in `$HOME/.lemma/omni/omnirc` and preserved across updates.

# Infra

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

# See Also

- [Omni framework](https://github.com/omnishell/omni)
- [Wiki tool](https://github.com/omnishell/wiki)
