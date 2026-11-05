# qoi-rust-verified

A safe Rust translation of the [QOI](https://github.com/phoboslab/qoi) reference implementation `qoi.h`.
`src/lib.rs` is the translation whose `qoi_read` and `qoi_write` are verified against the C implementation.
`src/main.rs` ports the reference `qoiconv.c` tool.

```sh
cargo build --release
target/release/qoiconv input.png output.qoi
target/release/qoiconv input.qoi output.png
```
