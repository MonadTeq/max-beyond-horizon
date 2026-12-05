# Documentation style

One professional style for all project documents. Applies to all project
documentation (`docs/`, the root `README.md`, `CHANGELOG.md` and the
README files of crates/tools).

## Principles

1. **Professional terminology.** Use the terms fixed in [glossary.md](glossary.md)
   (BRH, `game-client/` (the client directory), `maxgame` (the client binary),
   "game build", "console client build", "native MSVC
   build", "headless" — server context only). Do not introduce synonyms.
2. **No slang or colloquialisms.** Exclude: "under the hood", "don't sweat
   it", "as is", "on the fly", "out of scope by fiat" and the like.
3. **No jokes and no emotional coloring.** A neutral, non-judgmental tone; no
   exclamations, no irony, no diminutives.
4. **No emoji.** The status markers `✅`/`⚠️`/`⭐`/`❌` etc. are replaced with
   text: "done", "—", "ready", "note". Arrows and boxes in ASCII diagrams
   (`→`, `┌─┐`, `│`) stay.
5. **Precision and completeness.** Preserve unchanged: paths, commands, code
   blocks, links, test-case numbers, hashes, sizes, file/function names,
   versions. A stylistic edit must not change the technical meaning.

## Techniques

- Passive/impersonal constructions instead of personal ones: "the build runs"
  instead of "we build".
- Verbs in the infinitive or the indicative: "to check", "builds".
- Headings — nouns: "Windows build", "Artifact checks".
- Uniform spelling: `M.A.X. : Beyond Rust Horizon`, `game-client/` (the directory),
  `maxgame` (the binary), `M.A.X. Port`,
  `Horizon`, `ENet`, `gRPC`, `lockstep`, `golden`.

## What not to touch

- Code blocks, commands, paths, URLs.
- Glossary terms and entity names (BRH, max_core, max_net etc.).
- Technical facts: TC numbers, hashes, sizes, versions, C++ function names.
- Historical CHANGELOG entries (it is a chronicle of facts — no retroactive
  rewriting; only new entries are styled).
