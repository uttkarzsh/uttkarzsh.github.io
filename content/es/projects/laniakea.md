# laniakea

código: github.com/uttkarzsh/laniakea

pruebas de conocimiento cero en el propio dispositivo, para ios. pruebas groth16 sobre bn254 para circuitos circom, hechas enteras en el iphone: el testigo y la prueba se calculan en local, sin servidor, así que las entradas privadas nunca salen del teléfono. el probador está en rust, y swift lo recibe como paquete, `LaniakeaKit`.

    al compilar, escritorio   .zkey -> export_artifact -> .artifact
    en el teléfono            entradas + .wasm del circuito -> testigo en wasmi -> probador groth16 -> prueba

## cómo se usa

    let circuit = try Circuit(name: "my_circuit")
    let prover = try await Prover(circuit: circuit)
    let proof = try await prover.prove(["age": .integer(25), "threshold": .integer(18)])

    let verifier = try Verifier(verificationKeyAt: keyURL)
    let valid = try await verifier.verify(proof)

se añade en xcode con la url del repo. la app lleva el `.artifact` y el `.wasm` de su propio circuito.

## cómo funciona

- el testigo sale de ejecutar el wasm del circuito en wasmi, un intérprete, porque ios no permite jit
- la clave de prueba se convierte una vez, en el escritorio, en un `.artifact` versionado, así que el teléfono solo lee bytes
- de rust a swift con uniffi, como un xcframework ya compilado: nada de rust ni cargo en la app
- las pruebas salen en el formato de snarkjs, así que `snarkjs groth16 verify` las acepta
- arkworks se encarga de la curva y del propio groth16

## estado

temprano y sin auditar. la última es la pre-release `0.1.0-rc.2`, la primera que también verifica en el dispositivo.

- [x] prueba y verifica en simuladores de ios y en un iphone 16
- [x] una app de ejemplo en swiftui, examples/ios-consumer
- [x] un circuito sha-256, 31.330 restricciones, probado en el teléfono: github.com/uttkarzsh/ios-sha-app

ios 15 o posterior, solo arm64. licencia mit.
