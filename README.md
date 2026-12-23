<h1 align="center">Skew Guard Graph</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache--2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/status-0.1.0%20built%20(clouds%20untested)-green?style=for-the-badge" alt="status 0.1.0 built, clouds untested">
  <img src="https://img.shields.io/badge/version-0.1.0-blue?style=for-the-badge" alt="version 0.1.0">
</p>

<p align="center"><strong>Scores the health of every feature on a graph and stops a release, or calls the owner, when statistics or transform hashes drift past a written policy.</strong></p>

---

## What is Skew Guard Graph?

> Skew Guard Graph watches the feature pipelines that feed machine learning models, scores the health of every feature on a graph, and stops a release or calls the owner when a feature's statistics or transform hash drift past a written policy.

## Status: version 0.1.0 built; local path tested, cloud adapters built but untested

Version 0.1.0 is working, tested Rust code: a library and a command-line program.

**Tested:** `cargo test` ran 55 tests with 0 failures in the default build, and 61 with `--all-features`, including a 29-fixture conformance suite, hand-written-fake boundary tests, property tests, and simulated cloud tests. `cargo build --release` and `cargo clippy` (0 warnings) are clean with and without the cloud features. Everything was tested on one machine, Linux x86_64.

**NOT BUILT:**

- Any test against a **real** cloud. The Google Cloud Platform, Amazon Web Services, and Microsoft Azure adapters are built behind optional features, but they were tested only against simulated in-memory stores. In a default build, `gs://`, `s3://`, and `abfss://` are refused with exit code 3 and the message NOT BUILT.
- The cloud secret stores (Secret Manager, Secrets Manager, Key Vault).
- The `serve` command and the REST interface.
- Thin libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.
- Secret stores other than `environment:NAME` and `file:PATH`, the WhyLogs and Evidently importers, warehouse history stores, and the interval timer.
- A security review, a release, or a published crate.

The threshold values in the fixtures are starting points, not validated findings. See the [Completion](docs/6_Completion_v3.txt) for the full honest status.

### Compatibility matrix

| Platform | Location form | Cargo feature | Adapter | Tested against |
|---|---|---|---|---|
| Open source local | plain path or `file:` | none | built | the real file system (Linux x86_64) |
| Google Cloud Platform | `gs://bucket/path` | `google_cloud` | **built** | a simulated store only; real cloud **NOT RUN** (untested) |
| Amazon Web Services | `s3://bucket/path` | `amazon_web_services` | **built** | a simulated store only; real cloud **NOT RUN** (untested) |
| Microsoft Azure | `abfss://container@account.dfs.core.windows.net/path` | `microsoft_azure` | **built** | a simulated store only; real cloud **NOT RUN** (untested) |

No cloud is claimed as supported until its tests pass against the real service.

## Build and use

```
cargo build --release
cargo test

B=target/release/skew_guard_graph
C=conformance/fixture_psi_fail
$B check --baseline $C/baseline.json --candidate $C/candidate.json \
  --policy $C/policy.json --graph $C/graph.json --current-time 2026-12-23T00:00:00Z
echo $?        # 0 pass, 1 gate failed, 2 input error, 3 storage error, 4 alert delivery failed, 5 internal fault

$B check ... --output-format text      # also json (default), sarif, dot, prometheus
$B blast_radius --graph $C/graph.json --feature income
$B simulate --graph $C/graph.json --policy $C/policy.json --inject-drift feature=income,shift=+1.0 --expect-verdict fail
$B validate_policy --policy $C/policy.json
$B schema                               # lists the 15 published JSON schemas
```

### Cloud locations (optional features)

The default build has no cloud code and no cloud libraries. Turn on the platforms you need:

```
cargo build --release --features google_cloud            # gs://bucket/path
cargo build --release --features amazon_web_services     # s3://bucket/path
cargo build --release --features microsoft_azure         # abfss://container@account.dfs.core.windows.net/path
cargo build --release --all-features                     # all three
cargo test --all-features                                # includes the simulated cloud tests
```

Then any location flag accepts the cloud form:

```
$B check --baseline gs://my-bucket/runs/baseline.json --candidate gs://my-bucket/runs/candidate.json \
  --policy gs://my-bucket/policy.json --out s3://my-bucket/reports/report.json
```

Credentials come from each platform's standard search (environment variables, credential files, or a service identity attached to the machine), and the tool never prints them. A bad or unreachable location, a missing object, denied access, missing credentials, or an object larger than 256 MiB all exit with code 3 and a message naming the location. Dotted path segments (`..`) are refused. The short form `abfss://container/path` is not accepted. A build without the matching feature still answers NOT BUILT with exit code 3.

Commands: `build_graph`, `check`, `shadow_diff`, `evaluate`, `blast_radius`, `simulate`, `dispatch`, `validate_policy`, `render`, `schema`, and `serve` (not built). Secrets are only ever references such as `environment:NAME`, and their values are never printed. A shift of plus 0.25 standard deviations gives psi 0.0638, which passes under the example limits, so the drill example uses plus 1.0.

## Change log

- **0.1.0, cloud storage adapters:** optional features `google_cloud`, `amazon_web_services`, `microsoft_azure` add `gs://`, `s3://`, and `abfss://` locations through the object_store crate, tested against simulated stores only. The default build is unchanged and byte-identical in its output.

## The documents

| Document | What it holds |
|---|---|
| [Definition](docs/1_Definition_v1.txt) | what the tool is, what it is not, and why it exists (the vision) |
| [Specification](docs/2_Specification_v1.txt) | the full product requirements |
| [Pseudocode](docs/3_Pseudocode_v1.txt) | every algorithm, written in English Readable Code |
| [Architecture](docs/4_Architecture_v1.txt) | the Rust design and the platform adapters |
| [Refinement](docs/5_Refinement_v3.txt) | the tests as run, measured results, and decisions to review |
| [Completion](docs/6_Completion_v3.txt) | the honest status report (what is built and what is NOT BUILT) |
| [Demonstration](docs/7_Demonstration_v3.txt) | which demonstration scenarios were run and what they showed |
| [Announcing paper](paper/skew_guard_graph_paper_v2.txt) | the scientific paper that announces version 0.1.0 and its optional cloud adapters, with its evidence and its limits |

## How it is built

- **Portable.** Runs on open source software with no cloud account. Optional adapters for Google Cloud Platform, Amazon Web Services, and Microsoft Azure are built but not yet tested against the real clouds, with the open source path first.
- **Reachable from any language.** One Rust core, a JSON command-line interface, JSON schemas, a REST interface, and thin official libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.
- **Independent.** This tool stands alone, with no shared library between it and the other five tools of the family.
- **Readable.** Names are whole English words, and code carries English Readable Code comments with a Purpose clause on every function, block, and line.

## The rules this repository follows

Read [CONSTITUTION.md](CONSTITUTION.md) for the full text: The Portability Commandment, The Language Reach Commandment, The English Readable Code Commandment, The Documentation-First Commandment, The Names-Not-Numbers Commandment, The Scientific Paper Commandment, The Whole-Word Commandment, and the Ratified Decisions.

## License

Apache-2.0. See [LICENSE](LICENSE).

---

<p align="center">Part of the <strong>AIU</strong> (Artificial Intelligence University) family of open standards and tools.</p>
