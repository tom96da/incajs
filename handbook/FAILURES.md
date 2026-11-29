<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Failures

When the framework refuses something, when it carries on with a default,
and where each is reported.

## Refuse, or fall back

| The app | What happens |
| --- | --- |
| said nothing | the documented default, in silence |
| said something unusable | a failure, named |
| shipped a source map the host cannot read | the frames keep the generated positions, in silence |
| ran where the cached host binary is missing, truncated or not executable | the CLI unpacks it again and prints the directory |
| ran where the user cache can't take the host binary | the CLI unpacks it into `node_modules/.inca/host` of the app and prints the directory |

For example, a `width` nobody set falls through to the app's `html` element
and then to 800 × 600.

`inca dev` with a bundler that has no HMR reloads the whole app on every edit and prints one
warning.

An integration can refuse input the engine cannot run yet. The build then
fails and names the file.

## Where a failure is reported

| Raised by | Carried as |
| --- | --- |
| `@incajs/cli` | an `IncaError` with an `ERR_INCA_*` code, printed by `printFault` |
| the host's `--print-config` | `ERR_INCA_CONFIG_INVALID`, and the command exits 1 |
| `inca-host`, answering a protocol message | a JSON-RPC error (see [PROTOCOL.md](./PROTOCOL.md#failure-handling)) |
| `inca-host`, otherwise | its stderr |
| a script that runs past the memory or the stack limit of the engine | an `appError` notification under `--dev`, the run log and stderr in a packaged app; a stop during the first load fails the start with exit 1 and a `startup` entry |
| a panic in `inca-host` under `--dev` | a `-32603` error and the panic on stderr. `inca dev` prints the stderr text and drops the `-32603` line |
| a panic in `inca-host` of a packaged app | the run log in the log directory of the app, and stderr |
| an error the running app raised, in a packaged app | the run log of the app and stderr |
| an error the running app raised and the host caught | an `appError` notification, see [PROTOCOL.md](./PROTOCOL.md#messages) |
| a listener that throws | an error the running app raised; the other listeners still run. A host event reports it after its walk. A `dispatchEvent()` or `click()` from script reports it at the next report point: the host walk, timer turn, frame drain or load that ran the script |
| a timer handler that throws | an error the running app raised; a listener error it caused is reported after the timer turn |
| the `__inca_released__` hook that throws | an error the running app raised, reported after the call and its jobs; the frame goes on. A throw from a script that aborts a signal, from the timer of `AbortSignal.timeout()` or from the collection of a signal is filed in `JsState::failures` and reported at the next report point |
| a failed job or an unhandled promise rejection | an error the running app raised, reported before the listener errors of the same drain |
| a config or entry failure before the first build | `build failed`, then a retry on the next edit |
| `inca-host` exiting before `ready`, which includes a first bundle that throws or rejects | `ERR_INCA_HOST_EXITED_EARLY`, after `inca dev` prints the cause |
| `inca-host` exiting after `ready` with a non-zero code or a signal other than SIGINT/SIGTERM | `ERR_INCA_HOST_CRASHED`, after `inca dev` prints `host exited` |

## Guarantees

`inca-host` does not panic on a failure an app's author can cause.
