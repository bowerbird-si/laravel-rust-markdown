# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case in `cases/` through
graham-campbell/markdown and writes the results to `fixtures/`. The Rust tests compare the package's
output with those fixtures.

```text
conformance/
├── cases/       inputs, one case per call or scenario, each with a stable id
├── php/         the Composer project that pins graham-campbell/markdown v16.1.0
├── fixtures/    PHP's output, generated and committed, with provenance
└── generate.sh  the regeneration command named in parity.toml
```

Regenerate in the pinned image (`[environment] image` in `parity.toml`), then compare:

```sh
scripts/kit parity regenerate
scripts/kit parity check     # fails if the committed fixtures differ from what PHP generates
```

Never edit a fixture by hand. The php-parity skill describes cases, diffs and differences from PHP.

The core Rust tests compare the format and configuration groups by case ID. The Laravel integration test
uses the plain and Blade view fixtures and records the PHP-template divergence.
The BookStack consumer case reproduces the v26.09.3 converter's renderer settings
using League's public API. The lock file selects one League version for all cases.
