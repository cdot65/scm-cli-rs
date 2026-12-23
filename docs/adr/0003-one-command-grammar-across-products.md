# One command grammar across all products

prisma-airs-cli grew one product at a time, so the same idea was spelled differently: AIRS named items by ID while strata accepted names, `--limit` meant one page in AIRS and a total in strata, and files moved through `backup`/`load`, `backup`/`restore` or `bulk-create`. scm-cli uses one grammar everywhere: `scm <domain> <area> <resource> <verb>`, the item named by name or ID as the first argument, `update` for changing some fields and `replace` for a whole definition, `export`/`import` for files, `--limit` as a total, and common flags defined once; a test walks the whole command tree to keep it that way. We accepted breaking every prisma-airs-cli wording, AIRS included, to get it.

## Consequences

- An old wording that is gone stops with an error that names its new form.
- `scm` is not kept compatible with prisma-airs-cli. Some old flags are valid here and mean something else, such as `--limit`. They get no error and no warning, because the grammar comes first. The migration page lists them.
- prisma-airs-cli stays maintained for a couple of major releases so people can move at their own pace.
