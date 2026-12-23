<h1 align="center">Skew Guard Graph</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache--2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/status-0.1.0%20built%20(clouds%20emulator%20tested%20only)-green?style=for-the-badge" alt="status 0.1.0 built, clouds emulator tested only">
  <img src="https://img.shields.io/badge/version-0.1.0-blue?style=for-the-badge" alt="version 0.1.0">
</p>

<p align="center"><strong>Scores the health of every feature on a graph and stops a release, or calls the owner, when statistics or transform hashes drift past a written policy.</strong></p>

---

## What is Skew Guard Graph?

> Skew Guard Graph watches the feature pipelines that feed machine learning models, scores the health of every feature on a graph, and stops a release or calls the owner when a feature's statistics or transform hash drift past a written policy.

## Status: version 0.1.0 built; local path tested, cloud adapters built and emulator tested, real clouds untested

Version 0.1.0 is working, tested Rust code: a library and a command-line program.

**Tested:** `cargo test` ran 55 tests with 0 failures in the default build, and 78 with `--all-features` (16 of those are emulator tests that run only with `EMULATOR_TESTS=1`), including a 29-fixture conformance suite, hand-written-fake boundary tests, property tests, simulated cloud tests, and tests against three free open source storage emulators. `cargo build --release` and `cargo clippy` (0 warnings) are clean with and without the cloud features. Everything was tested on one machine, Linux x86_64.

**NOT BUILT:**

- Any test against a **real** cloud. The Google Cloud Platform, Amazon Web Services, and Microsoft Azure adapters are built behind optional features, but they were tested only against simulated in-memory stores and free local emulators. In a default build, `gs://`, `s3://`, and `abfss://` are refused with exit code 3 and the message NOT BUILT.
- The cloud secret stores (Secret Manager, Secrets Manager, Key Vault).
- The `serve` command and the REST interface.
- Thin libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.
- Secret stores other than `environment:NAME` and `file:PATH`, the WhyLogs and Evidently importers, warehouse history stores, and the interval timer.
- A security review, a release, or a published crate.

The threshold values in the fixtures are starting points, not validated findings. See the [Completion](docs/6_Completion_v4.txt) for the full honest status.

### Compatibility matrix

| Platform | Location form | Cargo feature | Adapter | Tested against |
|---|---|---|---|---|
| Open source local | plain path or `file:` | none | built | the real file system (Linux x86_64) |
| Google Cloud Platform | `gs://bucket/path` | `google_cloud` | **built** | simulated store and the fake-gcs-server 1.56.1 emulator (read, header, list, size limit, `check`; the emulator refuses the adapter write); real cloud **NOT RUN** (untested) |
| Amazon Web Services | `s3://bucket/path` | `amazon_web_services` | **built** | simulated store and the moto 5.2.7 emulator (write, read, exists, list, size limit, `check`); real cloud **NOT RUN** (untested) |
| Microsoft Azure | `abfss://container@account.dfs.core.windows.net/path` | `microsoft_azure` | **built** | simulated store and the Azurite 3.38.0 emulator, blob endpoint only (write, read, exists, list, size limit, `check`); real cloud **NOT RUN** (untested) |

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

### Emulator tests (free, open source, no cloud account)

The emulator tests run the real adapters against storage look-alikes on your own computer. They skip with a printed note unless `EMULATOR_TESTS=1`, so a plain `cargo test` never touches a network.

| Platform | Emulator | Version tested | Licence (from its LICENSE file) | Where to get it | Address used |
|---|---|---|---|---|---|
| Amazon S3 | moto | 5.2.7 | Apache-2.0 | https://github.com/getmoto/moto (pip install "moto[server]") | http://127.0.0.1:5001 |
| Google Cloud Storage | fake-gcs-server | 1.56.1 | BSD, two conditions | https://github.com/fsouza/fake-gcs-server | http://127.0.0.1:4443 |
| Azure Blob | Azurite | 3.38.0 | MIT | https://github.com/Azure/Azurite (npm install azurite) | http://127.0.0.1:10000 |

```
moto_server -H 127.0.0.1 -p 5001
fake-gcs-server -scheme http -host 127.0.0.1 -port 4443
azurite-blob --blobHost 127.0.0.1 --blobPort 10000
EMULATOR_TESTS=1 cargo test --all-features --test emulator_storage
```

The tests set these standard settings themselves (after removing any real `AWS_`, `GOOGLE_`, `AZURE_` and `AZURITE_` variables): for Amazon `AWS_ENDPOINT_URL_S3`, `AWS_ALLOW_HTTP`, `AWS_REGION` and dummy keys; for Google `STORAGE_EMULATOR_HOST=127.0.0.1:4443` (new in this change, no credential is used); for Azure `AZURE_STORAGE_USE_EMULATOR=true` with the public development account `devstoreaccount1`. Each test makes its own bucket or container whose name starts with `skew-guard-graph` and deletes it afterwards.

Emulator limits, recorded honestly: fake-gcs-server does not implement the XML put request the Google adapter sends, so the Google adapter write cannot be exercised there (objects are seeded through its JSON interface, and one test records the refusal); Azurite offers only the blob endpoint, so the Azure dfs endpoint is untested; an emulator passing says nothing about the real service.

Commands: `build_graph`, `check`, `shadow_diff`, `evaluate`, `blast_radius`, `simulate`, `dispatch`, `validate_policy`, `render`, `schema`, and `serve` (not built). Secrets are only ever references such as `environment:NAME`, and their values are never printed. A shift of plus 0.25 standard deviations gives psi 0.0638, which passes under the example limits, so the drill example uses plus 1.0.

## Change log

- **0.1.0, emulator tests:** 16 integration tests (`tests/emulator_storage.rs`) run the three cloud adapters against moto, fake-gcs-server, and Azurite when `EMULATOR_TESTS=1`; the Google adapter now honours the standard `STORAGE_EMULATOR_HOST` setting. Real clouds remain untested.
- **0.1.0, cloud storage adapters:** optional features `google_cloud`, `amazon_web_services`, `microsoft_azure` add `gs://`, `s3://`, and `abfss://` locations through the object_store crate, tested against simulated stores only. The default build is unchanged and byte-identical in its output.

## The documents

| Document | What it holds |
|---|---|
| [Definition](docs/1_Definition_v1.txt) | what the tool is, what it is not, and why it exists (the vision) |
| [Specification](docs/2_Specification_v1.txt) | the full product requirements |
| [Pseudocode](docs/3_Pseudocode_v1.txt) | every algorithm, written in English Readable Code |
| [Architecture](docs/4_Architecture_v1.txt) | the Rust design and the platform adapters |
| [Refinement](docs/5_Refinement_v4.txt) | the tests as run, measured results, and decisions to review |
| [Completion](docs/6_Completion_v4.txt) | the honest status report (what is built and what is NOT BUILT) |
| [Demonstration](docs/7_Demonstration_v4.txt) | which demonstration scenarios were run and what they showed |
| [Announcing paper](paper/skew_guard_graph_paper_v3.txt) | the scientific paper that announces version 0.1.0 and its optional cloud adapters, with its evidence and its limits |

## How it is built

- **Portable.** Runs on open source software with no cloud account. Optional adapters for Google Cloud Platform, Amazon Web Services, and Microsoft Azure are built and emulator tested but not yet tested against the real clouds, with the open source path first.
- **Reachable from any language.** One Rust core, a JSON command-line interface, JSON schemas, a REST interface, and thin official libraries for Python, Java, JavaScript or TypeScript, Go, and C Sharp.
- **Independent.** This tool stands alone, with no shared library between it and the other five tools of the family.
- **Readable.** Names are whole English words, and code carries English Readable Code comments with a Purpose clause on every function, block, and line.

## The rules this repository follows

Read [CONSTITUTION.md](CONSTITUTION.md) for the full text: The Portability Commandment, The Language Reach Commandment, The English Readable Code Commandment, The Documentation-First Commandment, The Names-Not-Numbers Commandment, The Scientific Paper Commandment, The Whole-Word Commandment, and the Ratified Decisions.

## License

Apache-2.0. See [LICENSE](LICENSE).

---

<p align="center">Part of the <strong>AIU</strong> (Artificial Intelligence University) family of open standards and tools.</p>
