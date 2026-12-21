# Verified runtime transitions

Asagiri uses Verus to check selected production functions in addition to its
[IPAM search](verified-ipam.md). These are function contracts with explicit
boundaries; they do not certify the entire engine or its Docker compatibility.

## Health results

`Health::record` calls `health_transition::after_probe` to update the consecutive
failure count and health status. The contract covers every signed `i64` exit code, both starting states,
every pair of `u128` elapsed and start-period nanosecond values, and every `u32`
failure count and retry threshold. Verus proves the following properties.

- Exit code zero resets the count to zero and makes the container healthy.
- A nonzero exit code preserves both count and status while the container is
  starting and elapsed time is strictly less than the start period. A failure
  exactly at the end of the period counts.
- Every other failure increments the count, saturating at `u32::MAX`.
- A counted failure makes the container unhealthy exactly when the resulting
  count is at least the retry threshold; otherwise it preserves the status.
- Failure never decreases the count.

The contract covers the saturation, recovery and grace-period assertions from
two retired unit tests. The remaining `Health::record` test exercises status
mapping and log capacity. Before the saturation fix, an unchecked increment
could panic or wrap the count.

The proof does not cover probe scheduling, clock conversion, command execution,
container generations or OS process cancellation. Existing module tests and
the live health, lifecycle and Compose checks exercise those surrounding paths.
Native Mac VM and Windows WSL results must be recorded separately from Linux
runtime results.

## Layer transfer admission

`LayerTransfers::run` claims a digest and a capacity slot in one state lock.
Waiters own neither resource and can observe cancellation every 50 ms without
waiting for the transfer that holds the digest or capacity. Success, errors
and unwinding release both resources. The next transfer checks whether the
layer is already present before uploading it.

Verus checks the exact `layer_admission::transition` function used for both
claiming and releasing permits. For every `usize` count and limit, it proves:

- A claim succeeds exactly when the count is valid, capacity remains, the
  digest is available, and the sampled cancellation flag is false.
- A successful claim adds exactly one; release subtracts exactly one.
- Release succeeds for a valid nonzero count even when cancellation is set.
- Empty releases, over-capacity states and blocked claims return no transition.
- Every successful result stays within capacity, without arithmetic overflow.

Six broken transitions must fail verification, covering cancellation, digest
ownership, capacity, accounting, empty releases and invalid input states.
Concrete witnesses include zero capacity and maximum machine-sized counts.

The arithmetic proof does not verify Rust's mutexes, condvars, hash set or
destructors, or establish scheduler fairness. Production synchronization tests
exercise shared-digest contention, independent transfers, capacity limits,
error and panic cleanup, cancellation while waiting, and retry. Both waiting
cancellation regressions fail against the previous production locking code:
the request cannot finish until the unrelated owner is released.

Cancellation is cooperative. A flag that changes after the admission sample
is checked again by the engine before work starts; this does not interrupt an
already executing filesystem or transport operation. Layer durability, guest
retirement, stale process completion and native VM/WSL behavior retain their
separate runtime qualification requirements.

## HTTP framing numbers

`http_number::parse_number` parses the decimal `Content-Length` and hexadecimal
chunk sizes used by the production HTTP reader. For every byte slice and either
mode, Verus proves that it:

- Accepts nonempty sequences of decimal digits, or hexadecimal digits in hex
  mode, including leading zeroes and either letter case.
- Returns their exact mathematical value when it fits in `u64`.
- Rejects empty input, signs, spaces, other non-digits and overflowing values.
- Cannot overflow its intermediate arithmetic or index beyond the input.
- Terminates, advancing once per digit and stopping at the first invalid or
  overflowing prefix.

The contract defines a mathematical prefix value, and proves that a rejected
prefix cannot be repaired by a suffix. The executable parser uses the original
input directly, without allocating a parsed representation. Only ghost
invariants and proof blocks are inserted into the production body; removing
those insertions must recover its original bytes.

Six broken parser variants must fail proof verification: accepting empty input,
accepting an invalid digit, ignoring overflow, using decimal base for hex,
misreading uppercase letters and discarding a parsed digit. Production-module
tests compare every one- and two-byte input with the standard Rust parser plus
HTTP's digit restrictions. Verus also proves that prepending any number of
zero digits preserves the mathematical prefix value in both bases.

This function proof does not establish header tokenization, connection closure,
stream cancellation, memory bounds in the surrounding HTTP reader or the
Windows named-pipe bridge. Existing production HTTP tests cover ambiguous
framing, truncation, bounded chunk lines and trailers, streamed archives and
subsequent requests. Platform and live API results still have to qualify the
complete engine.

## Source binding and negative controls

Each contract is one declaration, `proofs/<name>.json`, beside its Verus
template `proofs/<name>.rs`; `scripts/ci/verify-runtime.py` finds them by a
sorted glob, and [the contract table](verified-contracts.md) is generated from
them. A contract binds one or more production functions. For each, the runner
inserts the executable body directly from its source file at the template's
`/* EXECUTABLE_BODY */` marker (`/* EXECUTABLE_BODY:<marker> */` when there are
several). There is no separately maintained executable implementation.

The verified function must occupy its source file: only module documentation,
plain `const` items and `#[derive(...)]` enum or struct definitions may precede
it, and nothing may follow it. Those items are inserted at the template's
`/* EXECUTABLE_ITEMS */` marker with every byte unchanged except a leading
visibility qualifier, which a single-file proof crate cannot express, so the
prover sees the constants and types that are compiled. Attributes inside items,
`cfg`, `include*!`, `env!` and source-location macros are refused because they
could compile differently in the engine and the proof. The marker must be the
entire body of the one template function whose signature equals the production
signature, ignoring the named return value. Loop and ghost annotations must
identify one location each; removing them must recover the original bytes.

The runner refuses `assume(`, `admit(`, `assume_new`, `external_body`,
`external_fn_specification`, `assume_specification`, `#[verifier::external*]`,
`#[verifier::exec_allows_no_decreases_clause]` and `#[verifier::truncate]` in
templates, annotations and bound production text unless the contract lists each
under `trusted` with a reason; the result records those entries. Verification
uses the Rust, Verus and solver versions and archive SHA-256 pinned in
`scripts/ci/verus.json`, with `--no-cheating`.

Every contract needs at least two mutants and a `fn main()` that calls each bound
function with concrete arguments and asserts a result; `minimum_verified` must
count every bound function plus that witness. Each mutant changes one production
expression and must fail the prover with one of the contract's expected proof
diagnostics. Compilation failure, solver timeouts or resource exhaustion do not
satisfy a negative control. The runner clears environment overrides for Verus's
libraries and solvers. Cleanup failures are recorded without replacing an
earlier proof failure.

A contract's `retired_tests` names the unit tests whose every assertion follows
from its `ensures` clauses. The runner checks that each one is gone from its
source file and that its file and inline test module still exist.

Rust, Verus, the solver and Verus's standard-library specifications are trusted
components. The caller's Boolean inputs are not claims about real elapsed time
or whether the probe command actually succeeded.

## Reproduce

```sh
rustup toolchain install 1.99.1 --profile minimal --no-self-update
python3 scripts/ci/verify-runtime.py --cache /tmp/asagiri-verus --output /tmp/asagiri-runtime-proof
```

Use a new output directory for each run. `--only name[,name]` verifies a subset
during local work and is refused when `CI` or `GITHUB_ACTIONS` is set; `--jobs N`
runs prover calls in parallel (default: the CPU count, at most four) without
changing the order of the result. `--shard K/N` verifies every Nth contract in
name order starting at the Kth, so N shards together run each contract exactly
once. `--list` prints the contracts and `--write-index` refreshes
`docs/verified-contracts.md`, which every run checks.

The Linux platform workflow runs every contract and all negative controls in
four parallel `Runtime proofs` jobs, one shard each, and the required
`Linux build and proofs` check fails unless all of them and the build pass.
Each shard preserves the generated sources, proof output, source, template and
contract hashes, tested revision and tool identities in its
`runtime-proof-X64-<shard>` artifact with 90-day requested retention (record
schema `asagiri.runtime-proof.v2`; the record of a shard names it in `shard`). A dirty worktree is identified in the local result
rather than attributed to its unchanged HEAD. The runner fingerprints the
production files, contract declarations, proof templates, annotations, the
files that held retired tests, the contract table, toolchain pin and runner
scripts before reading inputs, after reading them and after verification. A
second edit to an already dirty file therefore fails the run even when its Git
status entry stays the same.
