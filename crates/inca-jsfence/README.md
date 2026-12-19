<!--
Copyright (c) 2026 tom96da
SPDX-License-Identifier: MIT OR Apache-2.0
-->
# inca-jsfence

`ScopedCell`, a cell for state that a script can reach while it runs. It is borrowed only inside a
scope, and no JS handle can enter or leave that scope. The argument of a scope is `Send`, so no
value tied to its thread can enter it.
