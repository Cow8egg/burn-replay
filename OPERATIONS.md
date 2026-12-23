# Operator guide

## Replay a local export

```sh
cargo run --locked -- --help
cargo run --locked -- replay fixtures/demo.csv fixtures/policy.json --html
```

Use `demo --html` for the labeled day. The `replay` command omits synthetic labels.
Omit `--html` for JSON. Exit 0 means success. Exit 2 indicates bad arguments,
invalid input or an I/O failure. Check the exit status before accepting any
redirected output. Use a fresh destination because shell redirection truncates
existing files even on failure. Never redirect into an input file. Separate
runs share no state. Discard partial redirects after an interruption.

CSV v1 uses UTF-8 fields separated by commas without CSV quoting.
The header is exact. Each row represents counts for the minute **ending** at
that UTC timestamp. Supply only completed intervals. The tool never checks the
wall clock. Blank lines are ignored.

```csv
version,service,utc_minute,total,failed
1,checkout,2026-01-01T00:01Z,10000,0
1,search,2026-01-01T00:01Z,1200,3
```

* Use 1–96 non-control bytes per nonblank service name, without commas.
  Names are case-sensitive. Sort strictly by minute within each service.
  Use unsigned 64-bit counts with failed at most total.
* Limit input to 16 MiB, 200,000 rows and 64 services. Input and compressed
  decision histories are held in memory. Long gaps take one interval each.
  Each active rolling sum stores at most one window of counts.
* The optional JSON policy is limited to 4 KiB. Copy [this example](fixtures/policy.json).
  Use integer `slo_ppm` from 1 to 999999, positive `burn_milli` up to 4294967295
  (14400 means 14.4×) and 1 ≤ short_minutes ≤ long_minutes ≤ 43200.
  Both policies share the configured fast long window. The order of
  `last.windows` is fast long, fast short, slow long, slow short.
  Thirty days informs the preset thresholds. No monthly budget is accumulated.

## Isolated container demo

Build with Docker. Only the build needs registry and crate access.
The runtime contains one non-root executable with embedded synthetic data.

```sh
docker build -t burn-replay:local .
docker run --rm --network none burn-replay:local
```

In a disposable local kind cluster, load that tag before creating a Job.
The example requires POSIX shell, kind and kubectl. Set LAB to the name of
your disposable cluster and KUBECONFIG to its dedicated configuration file.
Confirm the context identifies that cluster before proceeding.

```sh
kind load docker-image burn-replay:local --name "${LAB:?}"
job=$(kubectl --kubeconfig "${KUBECONFIG:?}" --context "kind-$LAB" create -f k8s/job.yaml -o name) &&
kubectl --kubeconfig "$KUBECONFIG" --context "kind-$LAB" wait --for=condition=complete "$job" --timeout=90s &&
kubectl --kubeconfig "$KUBECONFIG" --context "kind-$LAB" logs "$job"
```

The Job emits the same JSON, never pulls an image, mounts no API token and
expires ten minutes after completion. For early cleanup delete only the returned
Job name in the same context. Remove the local demo tag with
`docker image rm burn-replay:local` after testing.

## Boundaries and troubleshooting

The caller selects files and destinations. The CLI has the caller's read access,
follows file links and makes no outbound calls, retries or persistent writes.
Reports include service names and incident times. Keep real reports and console
logs private. The supplied Job logs synthetic data only. Only cluster users with
Job creation rights should deploy it. Loading a local image trusts its builder.

* **Invalid record** — check the reported data index, then check UTC formatting,
  counters and ordering. Convert cumulative counters to interval counts first.
* **Unexpected unknown** — check for missing buckets and total traffic over each
  window. Supply earlier history if the export starts during an incident.
* **ImageNeverPull** — load the matching tag into all nodes of the selected lab.
  Inspect Job events for resource or admission failures before creating a new Job.
* **Build fails offline** — fetch the lockfile dependencies with `cargo fetch --locked`
  on a connected machine using that Cargo home.
