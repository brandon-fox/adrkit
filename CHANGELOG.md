# Changelog

## [0.1.1](https://github.com/brandon-fox/adrkeep/compare/v0.1.0...v0.1.1) (2026-12-12)


### Features

* **skills:** Gherkin issue to OpenSpec change and pending test ([#113](https://github.com/brandon-fox/adrkeep/issues/113)) ([e5fd7ad](https://github.com/brandon-fox/adrkeep/commit/e5fd7adb02a6806f8753f9bc8ea6c3eac4794e60))


### Bug Fixes

* **cli:** accept pyadr global options (-n, -q, -v, --ansi, --no-ansi) ([73b2766](https://github.com/brandon-fox/adrkeep/commit/73b27665bae66e6b9a42236bebbbfb25c1e88410))
* **cli:** accept pyadr global options (-n, -q, -v, --ansi, --no-ansi) ([62bf3cd](https://github.com/brandon-fox/adrkeep/commit/62bf3cd69f674d3896716770a48324b002a79d2c))
* **cli:** parse global options after helper title words ([ca5d256](https://github.com/brandon-fox/adrkeep/commit/ca5d25693af92b56ee90bf6182b165f44f974752))
* **core:** let --records-dir override an unsafe stored records_dir; refuse dangling symlinks ([52d3efa](https://github.com/brandon-fox/adrkeep/commit/52d3efa5a17c0410d3ffc13ca19552055f76096f))
* **core:** refuse records_dir outside the repository root ([8af798b](https://github.com/brandon-fox/adrkeep/commit/8af798bfe54f2adf320442f2be7e5ce971c02a13))
* **core:** refuse records_dir outside the repository root ([30b0e58](https://github.com/brandon-fox/adrkeep/commit/30b0e58e60fc919f7d5fb27cc90dcb95938adadf)), closes [#72](https://github.com/brandon-fox/adrkeep/issues/72)
* **core:** reject dangling records_dir symlinks; validate after CLI overrides ([f8c8616](https://github.com/brandon-fox/adrkeep/commit/f8c86166b323eed3075b28cda085419e9357a78f))
* **core:** stop sync and v1 writes from losing ADR content; accept XXXX ([c3fb632](https://github.com/brandon-fox/adrkeep/commit/c3fb632714a2256c2a59379cff8ca68ce420d527)), closes [#51](https://github.com/brandon-fox/adrkeep/issues/51) [#52](https://github.com/brandon-fox/adrkeep/issues/52) [#53](https://github.com/brandon-fox/adrkeep/issues/53)
* **docs:** keep the Mermaid lineage graph in the regenerated ADR index ([5f3de4f](https://github.com/brandon-fox/adrkeep/commit/5f3de4fcb944d04965aed5a6b5331645206cb70a))
* **docs:** make README links absolute so they resolve on PyPI ([3e410a9](https://github.com/brandon-fox/adrkeep/commit/3e410a923780fe4ee0b2768959a9e30c8476270c))
* **docs:** make README links absolute so they resolve on PyPI ([8dd776d](https://github.com/brandon-fox/adrkeep/commit/8dd776d482788b4ad2a46aad8f9add1f5107ad74))
* remove lint suppressions and fix the findings instead ([f82d085](https://github.com/brandon-fox/adrkeep/commit/f82d0853876b77803a74415444427d9f76c2ee2d))
* remove lint suppressions and fix the findings instead ([acc5721](https://github.com/brandon-fox/adrkeep/commit/acc57219032023c4d2c76604c1fbfb3a9dba9192))
* **scripts:** check only the repo README; wheel_smoke imports the check for METADATA ([46657e4](https://github.com/brandon-fox/adrkeep/commit/46657e462931d69a715198a94a3111a26f7f0521))
* **scripts:** close code fences per CommonMark so nested examples are not scanned ([671baf9](https://github.com/brandon-fox/adrkeep/commit/671baf9d9dcda9d8afc8813d7bb9a16121f98e1c))
* stop sync and v1 writes losing ADR content, accept XXXX, gate PyPI publish ([e14158b](https://github.com/brandon-fox/adrkeep/commit/e14158baa0a41af065a156256957d6cdfe9b2a67))

## [0.1.0](https://github.com/brandon-fox/adrkeep/compare/v0.1.0...v0.1.0) (2026-12-12)


### Features

* **m0:** initialize SDD/BDD/TDD foundation, Rust multi-bin CLI, and zero-dep maturin wheel ([a512ee5](https://github.com/brandon-fox/adrkeep/commit/a512ee536b162ce05fe322ea8f1f66b310cfacaf))
* **m0:** SDD/BDD/TDD foundation, Rust multi-bin CLI, and zero-dep maturin wheel ([b4e3fb7](https://github.com/brandon-fox/adrkeep/commit/b4e3fb707a7f925896b873af511d48672f3717a8))
* **m1:** dual Format v1/v2 parser, format-preserving atomic writer, and ADR003 ([190b254](https://github.com/brandon-fox/adrkeep/commit/190b254e8db87f8203bc62bea45b1b23a4ae7fab))
* **m1:** implement dual Format v1/v2 parser, format-preserving atomic writer, and ADR003 ([71a1fe6](https://github.com/brandon-fox/adrkeep/commit/71a1fe68ac93f80788f8b870e8a93a5a305418b5))
* **m2:** implement lifecycle state machine, DAG supersede, index renderer, and pyadr/git-adr shims ([3368cfd](https://github.com/brandon-fox/adrkeep/commit/3368cfd9aafdd06e4f65a698f504e31e0e185f05))
* **m2:** lifecycle state machine, DAG supersede, and pyadr/git-adr shims ([5762285](https://github.com/brandon-fox/adrkeep/commit/576228531c8bb4bf3edd3dba4ea70c1d4510d4c6))
* **m3:** 3-tier sandboxed minijinja templates, ADR001-ADR011 audit engine, and SARIF/GitHub reporters ([0adccdc](https://github.com/brandon-fox/adrkeep/commit/0adccdc06fe408f4969613e4416515bdb093bcd1))
* **m3:** implement 3-tier sandboxed minijinja templates, ADR001-ADR011 audit engine, and SARIF/GitHub reporters ([3dd44ac](https://github.com/brandon-fox/adrkeep/commit/3dd44ac289b768cd1c353dc940d9f05cf846c9fa))
* **m4:** implement scoped adr context, full stdio MCP, and init --agents bootstrapper ([3ac1cce](https://github.com/brandon-fox/adrkeep/commit/3ac1cceb82a1c3aec7fc3551dcb5166635bea153))
* **m4:** scoped adr context, full stdio MCP server, and init --agents bootstrapper ([aa775a3](https://github.com/brandon-fox/adrkeep/commit/aa775a365594ffa713195ccc65ab64f75e5ce4fd))
* **release:** add changelog fragments, release gates REL001-REL010, cut tooling and release pipeline ([1db1c17](https://github.com/brandon-fox/adrkeep/commit/1db1c1768c6191ebca5edcb35f1aaafd4c9cb50b))
* **release:** changelog, release gates, cut tooling and release pipeline ([a1f6098](https://github.com/brandon-fox/adrkeep/commit/a1f6098f6a34431e7bc931f2dcdb8711255796b3))
* rename project to adrkeep, drop bare adr binary, and harden CLI/MCP security ([b61461b](https://github.com/brandon-fox/adrkeep/commit/b61461b0992f30e033bb5e5ffd2f7270e7a3fcbd))
* rename project to adrkeep, drop bare adr binary, and harden CLI/MCP security ([c0c5c51](https://github.com/brandon-fox/adrkeep/commit/c0c5c51741ad47b6f215e5de2a3bc56f2f35a7cf))
* **sdd:** adopt OpenSpec living specifications, agent skills, and ADR-0005 ([d11bd3f](https://github.com/brandon-fox/adrkeep/commit/d11bd3f907e9668af60202f2041b895c53f9d7da))
* **sdd:** adopt OpenSpec SDD framework, living capability specs, and ADR-0005 ([8e8611e](https://github.com/brandon-fox/adrkeep/commit/8e8611e83a7b96a8eba9be2b15909a93816d8682))


### Bug Fixes

* **ci,core:** resolve SonarCloud workflow security findings and eliminate code duplication ([a2ce043](https://github.com/brandon-fox/adrkeep/commit/a2ce043e711d90c50c224b51b94e1a454fc83296))
* **core:** compare canonical paths in sync so symlinked repo roots don't lose swapped files ([c5c3652](https://github.com/brandon-fox/adrkeep/commit/c5c3652eb6360a16352db29a162bdb67da4d235e))
* **core:** stop sync and v1/v2 writers from destroying ADR content ([fce1ac6](https://github.com/brandon-fox/adrkeep/commit/fce1ac68cdb78f70c13a1f6f34e1bde5acf7b12c))
* **core:** stop sync and v1/v2 writers from destroying ADR content ([0e80e37](https://github.com/brandon-fox/adrkeep/commit/0e80e37db4be112671bac878682863bb712addf8)), closes [#6](https://github.com/brandon-fox/adrkeep/issues/6)
* **core:** transliterate after NFKD so decomposed letters are mapped ([981fce8](https://github.com/brandon-fox/adrkeep/commit/981fce88d41ed9015671398c0aeb6390b920dda6))
* **core:** transliterate capital sharp S in slugs ([e9d148a](https://github.com/brandon-fox/adrkeep/commit/e9d148a76806e08bd897f77ea344fe835a89a667))
* **core:** transliterate dotless i in slugs ([851a28c](https://github.com/brandon-fox/adrkeep/commit/851a28cea2effe1e435c2acca153c3dc294173e1))
* **core:** transliterate non-decomposing Latin letters in slugs like pyadr ([10f3a5b](https://github.com/brandon-fox/adrkeep/commit/10f3a5b9ac94abad887818a734a1457800f5962b))
* **core:** transliterate ß, ø, ł, æ, œ, đ, þ in slugs like pyadr ([9c00a5d](https://github.com/brandon-fox/adrkeep/commit/9c00a5d8835c583a717d9d0dfb6560baf3e6700c)), closes [#7](https://github.com/brandon-fox/adrkeep/issues/7)
* **deps:** replace unmaintained chrono with jiff ([df10e18](https://github.com/brandon-fox/adrkeep/commit/df10e18af705cf172eaa2c389216a8d2f420a7bb))
* **deps:** replace unmaintained chrono with jiff, version path deps, ignore dev-only humantime advisory ([bd7402b](https://github.com/brandon-fox/adrkeep/commit/bd7402be13e799cec4f4341bad67ee58e807d0c5))
* **env:** enforce HTTPS redirects on curl and use bash [[ ]] tests ([0f4e8ad](https://github.com/brandon-fox/adrkeep/commit/0f4e8adfe959dff07dc835b4c282b7ff90ba6cb0))
* **release:** address PR 34 review findings still present on main ([b6de844](https://github.com/brandon-fox/adrkeep/commit/b6de84441f5fd14cc8e9c52a4b679440de586088))
* **release:** address PR 34 review findings still present on main ([cd4910f](https://github.com/brandon-fox/adrkeep/commit/cd4910f2a036b8b473fdc7dd6e76df8d463139a9))
* **release:** restore local path for the reusable release-verify workflow ([4e6b85b](https://github.com/brandon-fox/adrkeep/commit/4e6b85b9d31aadbc9d4e6c70fed44f3867f5872b))
