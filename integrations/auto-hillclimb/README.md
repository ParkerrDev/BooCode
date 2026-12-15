# Auto Hillclimb in BooCode

This folder holds the Auto Hillclimb source at upstream revision
`1da494de0621c10528195fbbfa1a4795b098dad3`, under its own [license](LICENSE).
BooCode keeps it as a reference and for its recorded example. Nothing here
runs when you use the app.

The feature itself is native Rust in [`src/experiments`](../../src/experiments.rs).
It adapts the race strategy: a control and two proposed instructions are scored
on the same search cases, and a proposal is kept only when it beats the control
by more than the measured noise and holds on the final cases.

## Use

In the desktop, open **Actions**, then **Experiments**. From a terminal:

| Command | Behavior |
| --- | --- |
| `boocode experiments list` | Show saved runs and applied revisions. |
| `boocode experiments run [1..3]` | Run one to three rounds against the local model. Each round allows 10 more requests on top of the first 10. |
| `boocode experiments replay ID` | Recompute the decision of a saved run without calling a model. |
| `boocode experiments hermes` | Replay the recorded [Hermes example](examples/hermes_preflight_1) offline. |
| `boocode experiments apply ID DIGEST --approve` | Install the reviewed guidance. A stale digest, an unconfirmed proposal or a changed record is refused. |
| `boocode experiments undo VERSION --approve` | Roll back the current applied revision. Its history stays. |
| `boocode experiments license` | Print the upstream license and revision. |

`hillclimb` is accepted in place of `experiments`.

## Limits

The only target today is the naming guidance for Organize threads. Runs use
the local model on port 8082 and stop at the request limit. A run never
changes guidance by itself.
