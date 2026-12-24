# The contract the courier module is built from

`courier/` is a copy of the Courier API contract of `waysdrop-api-spec`: the OpenAPI file, the webhook schemas and the webhook examples. `courier/SOURCE.json` says which commit.

- `src/courier/contract.rs` is made from it by `generate.rs`. Never edit that file by hand.
- `tests/courier_contract.rs` calls every operation against the copy, and fails when `contract.rs` is out of date.

When the contract changes, one command copies it from a checkout of the spec and writes `contract.rs`. The second argument is the branch or commit to take (left out: what is checked out):

```bash
cargo run --manifest-path contract/Cargo.toml -- ../waysdrop-api-spec origin/v2
cargo run --manifest-path contract/Cargo.toml    # only write contract.rs
```

Then run the courier tests. A schema shape the generator does not know, or a new enum or object without a name, is an error that says what to add.

Nothing in this folder is in the published crate, and it needs no dependency.
