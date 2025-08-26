# OCBTW Collection

The collection contract for OCBTW.

## Building

```bash
cargo build --target wasm32-unknown-unknown --release
```

The compiled WASM binary will be available in `target/wasm32-unknown-unknown/release/ocbtw_collection.wasm`. 

## Deployment

```bash
oyl alkane new-contract -c ./target/alkanes/wasm32-unknown-unknown/release/ocbtw_collection.wasm -data 1,0 -p oylnet
oyl regtest genBlocks -p oylnet
```

## Tracing

```bash
oyl provider alkanes --method trace -params '{"txid":"0d01d66af32ac6ff1195de42b6517ab002203091856954d0120b0768d7a3ccee", "vout":4}' -p oylnet
``` 