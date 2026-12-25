# Listening on another port

The port comes from `PORT`. It is **read once at the start**, and *never again* while the server runs. ~~The old flag~~ is gone, and [the guide](https://example.com/ports) says so. More at https://example.com/a/rather/long/address.

## What changed

1. Read `PORT` in `src/server.ts`, where the server starts and where every other part of the program looks for it
2. Hand it on
   - to the tests, which pass a port of their own
     - even the slow ones
   - to the deploy script

     ```sh
     # only when it is set
     PORT="${PORT:-3000}" npm start
     ```
3. Say so in the README

- [x] Server
- [ ] Deploy script

### In code

```rust
// The person can choose the port, and three thousand is the default when nothing is set at all.
fn port() -> Result<u16, std::num::ParseIntError> { std::env::var("PORT").as_deref().unwrap_or("3000").parse() }

	let indented = "with a tab";
```

```diff
@@ -1,2 +1,2 @@
-npm start
+PORT="${PORT:-3000}" npm start
 exit 0
```

> One place decides the port, everything else follows it. That is all there is to know about this change.
>
> - and a list in it

| Where | Before | After | Why |
|:---|:---:|---:|---|
| server | 3000 | `PORT` or 3000 | A person asked for it, and it costs nothing to have it there |
| 日本語 | 3000 | any | 👩‍💻 wide words |

---

Done.
