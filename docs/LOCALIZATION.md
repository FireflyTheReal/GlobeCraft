# Localization / Localização

GlobeCraft embeds [English](../crates/globecraft-core/locales/en.ftl),
[Brazilian Portuguese](../crates/globecraft-core/locales/pt-BR.ftl),
[Spanish](../crates/globecraft-core/locales/es.ftl),
[French](../crates/globecraft-core/locales/fr.ftl),
[Japanese](../crates/globecraft-core/locales/ja.ftl) (all 2026-12-23) and
[German](../crates/globecraft-core/locales/de.ftl) (2026-12-22, all four waiting for a native
speaker's review) Fluent catalogs. The map's names of countries, states and places
follow the language too (`MapLabel`), and so do roads, airports and places of interest
(`map_names`) as far as the published map data has the names.
Editing them requires rebuilding; no translation files need to be installed next
to the executable. **Settings → Language** defaults to **System Locale** and
resolves the OS locale at startup and when the selection changes. Portuguese
locales use Brazilian Portuguese, German ones German, Spanish ones Spanish, French ones French, Japanese ones Japanese; unsupported or unknown locales use English.
The System option includes the resolved language, for example **System locale
(English)** or **System locale (Português (Brasil))**, even when an explicit
override is active. Unsupported or unknown locales show **System locale
(English — fallback)**. These whole labels are localized in both catalogs.
The existing `lang.txt` file stores `system`, `en`, `pt-BR`, `de`, `es`, `fr` or `ja`. Existing `en` and
`pt-BR` values remain explicit overrides, while missing/unknown preferences select
System Locale. Persist the preference, never the system choice's resolved language,
so a later OS language change is respected on the next launch. Resolution belongs
to core; OS detection stays in the desktop and file I/O stays in data.

French sets a no-break space (U+00A0) before `: ; ? ! %` and inside « ». Japanese has no plural: a
selector on a count needs only `*[other]`, or `[1]` for one exactly (`[one]` never
matches). Its letters come from an installed font (`apps/globecraft/src/app/fonts.rs`).

Name keys after the feature and message role: `settings-title`,
`search-input-placeholder`, `wayback-fallback-help`. A key stays the same when
wording changes. Keep names concise; avoid sentence slugs, duplicated feature
names and truncated prose. Share a key when its meaning and usage are the same,
rather than merely because two labels currently have identical text.

Add the same semantic ID and named variables to every file:

```ftl
# en.ftl
search-navigation-status = Going to { $destination }

# pt-BR.ftl
search-navigation-status = Indo para { $destination }

# de.ftl (and es, fr, ja)
search-navigation-status = Auf dem Weg nach { $destination }
```

Rust calls the language API in core:

```rust
let label = lang.text("layers-section-title");
let status = lang.format("search-navigation-status", &[("destination", name.as_str().into())]);
```

Use `text` for parameterless labels and `format` for whole messages. Keep
punctuation and word order in Fluent rather than joining translated fragments.
Static labels are cached after first use; the shared concurrent bundles can also
be used by background KML imports. There is no runtime file I/O.

Pass preformatted coordinates as strings to preserve decimal precision. Use
numeric counts and Fluent select expressions for singular/plural messages rather
than parenthesized endings such as `result(s)`. Search and KML import messages
cover zero, one and multiple items; tests retain ungrouped counts. Fluent isolation is disabled for the current English/Portuguese
catalogs to retain output. Review bidirectional text handling before
introducing an RTL language.

Missing or unresolvable translations fall back to English. If neither locale can
resolve the message, the ID is displayed. Embedded syntax/duplicate-key mistakes
fail initialization; automated tests catch these before release. Catalog parity
is required even though runtime fallback exists. Native language names and
provider-supplied geographic names remain metadata. Application-owned diagnostic
logs and error messages use English. Error statuses explicitly select `Lang::En`,
regardless of the UI language; normal labels and success messages use the selected
locale. External source-error details are passed through unchanged.

Run `cargo test -p globecraft-core --locked`. Tests verify syntax, matching IDs
and variables, resolution, fallback, application/data references and exact
original labels and dynamic-message output. Regression fixtures are explained in
[their README](../crates/globecraft-core/tests/fixtures/README.md). Do not update
expected output just to make a regression check pass. Also switch languages
in the desktop app and inspect settings, help, search, file status and provider
attribution when those areas change.
