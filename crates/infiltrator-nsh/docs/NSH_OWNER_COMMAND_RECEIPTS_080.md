# NSH command receipts: a missing reply does not authorize replay

> 层级：L3

Applies to the NSH desktop tracked-command receiver and the NSH Android product-command client. This is **not** an Android device or VPN run.

A command may finish modifying a profile or history before the UI receives its result. There are three different observations:

- No Core identity / another locally proven pre-admission failure: the command was not submitted.
- A real owner terminal, including a refusal: keep its original request ID and exact retry policy. Normal surface dispatch still maps a confirmed refusal to its existing error presentation.
- Missing terminal after handoff: a closed receiver, a damaged Android reply or an Android `Unavailable` envelope is **unconfirmed**. The envelope can itself contain a retryable failure, but is not proof that the original write was rejected. Do not offer to repeat the write on that basis.

## Evidence and rerun

The baseline was `f904bf7b1e7c56139637bcea304f521bfaba27d9`; product repair: [6edb40e1](https://github.com/zhugenanbei181/music-frog/commit/6edb40e13bf4166c392f33489a9092ba38e62810).
On Linux in a private network namespace, one fixed six-case harness ran the actual pre/post host reply projections, the compiled Android JSON decoder and a real disconnected Rust channel. Five of six checks failed before the repair, all six passed after; the positive typed-output control passed on both. Three new focused tests of the shared adapter also passed. No UI, process controller, real file, Binder service or external address participated.

To repeat the green boundary from this checkout with cached dependencies:

```sh
cargo run --locked --offline -p infiltrator-android --example nsh_host_command_receipts
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --lib -E 'test(host_reply::tests::)' --build-jobs 1 --test-threads 1 --no-tests fail
```

The example compiles the production Android decoder and the same result projection used by both adapters; it exercises three absent-result cases, each host's true request **86** refusal, and a typed positive result on both. The complete checked-in example was separately compiled and run with the locked cached dependency artifacts (Rust 1.100.1), SHA-256 `e96da4da9315283ee37b9e57bd49a2884e69910099af28f98cf6f8fa05538cc5`. Builds may differ across machines. No Android APK, OS binding, real Core process, or Windows/macOS runtime result is implied.
