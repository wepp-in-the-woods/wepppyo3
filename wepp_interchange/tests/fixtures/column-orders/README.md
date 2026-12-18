# Mixed column orders

Synthetic, two rows, no model inputs. Built with Rust 1.92.0 from
[generate.rs](generate.rs). Parquet 60.2.0 reports three type-defined
orders followed by IEEE_754_TOTAL_ORDER. The fourth column contains
1.25 and a null. SHA-256 of the retained file is
`f0e19fb4e28ec697fbbf6eba724a42c6959173e8c03f59848b80065dedb9a33a`.

From this directory, regenerate in scratch with the following commands.

```bash
d=$(mktemp -d)
cargo new --bin --edition 2021 --name column-orders "$d/writer"
cp generate.rs "$d/writer/src/main.rs"
printf 'parquet = "=60.2.0"\narrow-array = "=60.2.0"\n' >> "$d/writer/Cargo.toml"
(cd "$d/writer" && cargo run)
cmp mixed.parquet "$d/writer/mixed.parquet"
```
