# proto/ — Protobuf schemas of the Horizon protocol (gRPC)

Schemas of the Horizon lobby/admin protocol (PLAN v6.0): `.proto` is the single
source of truth of the contract, from which the server (Rust) and the clients
(C++/any language) are generated. The design decisions and the mapping to the
old WebSocket JSON protocol are described in
[`max-brh-docs/protocol-grpc.md`](../../max-brh-docs/protocol-grpc.md).

## Files

| File | Package | Contents |
|---|---|---|
| `types.proto` | `horizon.v1` | Common types: `GameInfo`, `GameStatus`, `AdminSession`, `SessionStatusInfo`, `Ticket`, `TicketKind`, `Error` |
| `horizon.proto` | `horizon.v1` | `Horizon` service: `Hello`, `ListGames`, `CreateGame`, `JoinGame`, `AdminListSessions`, `AdminSessionStatus`, `AdminSessionStop`, `AdminSessionRestart`, `AdminSessionStart`, `Ping` |

There is no dependency on `google/protobuf/*.proto` — code generation works
with a bare `protoc` without include paths to well-known types.

## Syntax check (protoc)

```sh
protoc --proto_path=proto --descriptor_set_out=/dev/null \
  proto/horizon.proto proto/types.proto
```

## Rust generation (tonic + prost)

1. In the `Cargo.toml` of the server crate:

   ```toml
   [dependencies]
   tonic = "0.12"
   prost = "0.13"
   tokio = { version = "1", features = ["rt-multi-thread", "macros"] }

   [build-dependencies]
   tonic-build = "0.12"
   ```

2. `build.rs`:

   ```rust
   fn main() -> Result<(), Box<dyn std::error::Error>> {
       tonic_build::configure()
           .build_server(true)   // server part (tonic::transport)
           .build_client(true)   // client part (for tests/tooling)
           .compile_protos(
               &["proto/horizon.proto", "proto/types.proto"],
               &["proto"],
           )?;
       Ok(())
   }
   ```

   The generated code lands in `OUT_DIR`; include it with
   `tonic::include_proto!("horizon.v1")` (package `horizon.v1` → module
   `horizon::v1`). `tonic-build` can download/invoke `protoc` on its own, but
   installing it explicitly is recommended: `choco install protoc` /
   `apt install protobuf-compiler` or `cargo install protobuf-bin-vendored`
   (via the `PROTOC` env — your own protoc).

3. Optional fields (`optional string ...`) require protoc ≥ 3.15 (Ubuntu 24.04
   ships 3.21.x) and tonic/prost ≥ 0.9/0.11.

## C++ generation (grpc++)

```sh
# messages
protoc -I proto --cpp_out=gen \
  proto/horizon.proto proto/types.proto

# service (needs the grpc_cpp_plugin plugin from the grpc package)
protoc -I proto --grpc_out=gen --plugin=protoc-gen-grpc="$(which grpc_cpp_plugin)" \
  proto/horizon.proto proto/types.proto
```

CMake consumer (vcpkg/system gRPC):

```cmake
find_package(Protobuf CONFIG REQUIRED)
find_package(gRPC CONFIG REQUIRED)
protobuf_generate(TARGET my_client PROTO_DIRS proto)
target_link_libraries(my_client PRIVATE gRPC::grpc++ protobuf::libprotobuf)
```

Generated classes: `horizon::v1::Horizon::Stub` (client),
`horizon::v1::Horizon::Service` (server).

## Alternative: buf

```sh
buf lint proto   # style checks
buf generate     # generation per buf.gen.yaml (remote/protoc-gen-prost,
                 # protoc-gen-cpp, protoc-gen-grpc-cpp plugins)
```

## Conventions

- The `horizon.v1` package is the contract version. Breaking changes ⇒ a new
  `horizon.v2` package + a parallel service; the old one stays for the
  transition period.
- Field names repeat the JSON keys of the WS protocol (see the mapping table in
  `max-brh-docs/protocol-grpc.md`); field numbers are fixed forever.
- JSON `u16` → `uint32` (protobuf has no 16-bit integers), `i64` → `int64`,
  UUID → `string` (lowercase, with hyphens).
- Errors: standard gRPC statuses + `horizon.v1.Error` only where the WS
  protocol returns `error` inline (`ok:false` in admin replies).
