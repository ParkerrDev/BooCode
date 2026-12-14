# Core domain rules in Kern

The pure rules of P3 Code (no I/O): thread links, model names, citations,
send grace, drafts, branches and the model catalog. Each piece is a Kern task
that reads framed cases on standard input and writes framed results, so one
build checks hundreds of cases.

## Pieces

| Piece | Rust source | Check | Cases |
| --- | --- | --- | --- |
| `pull_label.kn` | `src/thread_link.rs` `pull_label` | `kern/core/check` | 654 |

A piece counts as ported when `check` passes every frozen case, including
malformed UTF-8, empty and oversized inputs.

## Reference cases

`examples/kern_core_reference` (a Rust example in this repository) freezes
the reference. For each piece it writes `reference/NAME.in`, `NAME.out` and
`NAME.jsonl` (the same pairs, readable). Regenerate only when the Rust rule
changes on purpose:

```sh
cargo run --example kern_core_reference -- kern/core/reference
```

Framing: a case is a fixed number of fields, each a little-endian u32 length
and its bytes. A result is one field whose first byte is a tag: `=` a value,
`-` none, `!` a field that is not UTF-8. Rust rejects such a field at the
`&str` boundary before the rule runs, so the Kern piece must reject it too.

## Text in Kern: findings

First experiment: `pull_label` written as task code over byte buffers. It
passed all 654 cases on its first build, and two mutants (a narrowed digit
range, a missing surrogate check) each fail the check.

- Task code over byte buffers is enough for the rule itself: `rfindbyte`,
  byte loops, `put` and `copybytes` cover it in 25 lines.
- About 70 of its 100 lines are not the rule: reading the stream, framing and
  UTF-8 validation. Every piece repeats them because Kern has no way to share
  code between files.
- Procedures take only numbers, so text helpers name their buffer directly.
  One input arena plus slices (offset, length) works for read-only text.
- `is(b,n,"literal")` compares only at offset 0. Rules that compare a slice
  in the middle of a buffer with a literal (aliases, prefixes) need a copy
  first.

## Kern gaps

| Gap | Status |
| --- | --- |
| No UTF-8 validation primitive; each program carries a hand-written decoder | open |
| No code sharing between Kern files | open |
| Literal comparison only at offset 0 | open |
