# Conformance

League 5.2.4 is the oracle. The Composer lock and the PHP image digest are recorded in
[`parity.toml`](../parity.toml). Run `scripts/kit parity regenerate` to update fixtures
and `scripts/kit parity check` to check reproducibility. Never edit the generated JSON.

- `upstream.json` preserves the input strings and options from League's MIT-licensed
  `HtmlConverterTest` conversion cases. The expected output is recorded from the pinned
  PHP runtime, not copied from PHPUnit's expectations.
- `api.json` exercises canonical serialization, raw HTML, node positions, registration,
  and option coercion and merging.
- `edge.json` adds explicit parser, state-lifetime, and extension examples. The BookStack
  conversion uses the six MIT-licensed files under `php/bookstack/` from v26.09.3
  (commit `bf680915b6dbaf93eee5234ec72dc33bc5abafbf`).
- `pathological.json` represents League's nine pathological cases, plus a long ordered
  list. For these larger inputs the fixture records the SHA-256 of the entire result.

The Rust harness compares each result with the oracle or checks both outcomes of a
documented divergence.
