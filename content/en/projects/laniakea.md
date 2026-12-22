# laniakea

code: github.com/uttkarzsh/laniakea

on-device zero-knowledge proving for ios. groth16 proofs over bn254 for circom circuits, made entirely on the iphone: the witness and the proof are both computed locally, no server, so private inputs never leave the phone. the prover is rust, and swift gets it as a package, `LaniakeaKit`.

    build time, desktop    .zkey -> export_artifact -> .artifact
    on the phone           inputs + circuit .wasm -> wasmi witness -> groth16 prover -> proof

## using it

    let circuit = try Circuit(name: "my_circuit")
    let prover = try await Prover(circuit: circuit)
    let proof = try await prover.prove(["age": .integer(25), "threshold": .integer(18)])

    let verifier = try Verifier(verificationKeyAt: keyURL)
    let valid = try await verifier.verify(proof)

add it in xcode from the repo url. the app bundles its own circuit's `.artifact` and `.wasm`.

## how

- the witness comes from running the circuit's wasm in wasmi, an interpreter, since ios allows no jit
- the proving key becomes a versioned `.artifact` once, on a desktop, so the phone only reads bytes
- rust to swift through uniffi, shipped as a prebuilt xcframework: no rust or cargo on the app side
- proofs come out in snarkjs's format, so `snarkjs groth16 verify` accepts them
- arkworks does the curve and groth16 itself

## status

early and unaudited. the latest is the pre-release `0.1.0-rc.2`, the first that verifies on the device too.

- [x] proving and verifying on ios simulators and on an iphone 16
- [x] a swiftui example app, examples/ios-consumer
- [x] a sha-256 circuit, 31,330 constraints, proved on the phone: github.com/uttkarzsh/ios-sha-app

ios 15 or later, arm64 only. mit licensed.
