# tiny_http 0.12.0, with one correction

This is the web server library that EasyATE uses, from <https://github.com/tiny-http/tiny-http>. It's the work of its
contributors, under the MIT license or the Apache license 2.0, whichever you like better.

One condition is different from the published version, in [`src/util/task_pool.rs`](src/util/task_pool.rs). There, a new
connection was sometimes left to a thread that already had another one to take care of. A browser opens several connections at
once and keeps them open, so now and then a part of the page didn't load. The test `every_connection_gets_an_answer` in
EasyATE's `src/server.rs` shows it with the published version.

Once a version with a correction of its own is out, this folder and the `[patch.crates-io]` lines in EasyATE's `Cargo.toml`
can go.
