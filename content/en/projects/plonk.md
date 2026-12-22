# plonk

code: github.com/uttkarzsh/plonk

plonk in about 850 rust lines, kept low-level on purpose so you can read it side by side with section 8.3 of the paper, eprint.iacr.org/2019/953. the sequel to groth16.md, with a lot more arithmetic.

## the prover, in five rounds

- round 1: commit to the wire polynomials a, b and c
- round 2: commit to z, the permutation polynomial behind the copy constraints
- round 3: commit to the quotient t, split into three pieces
- round 4: evaluate everything at a challenge ζ
- round 5: the opening proofs, at ζ and at ζω

the challenges come from fiat-shamir over blake2, so the prover never waits on a verifier.

## running it

the selector and permutation polynomials go in `constants.rs`, the witness in `witness.rs` and the curve in `types.rs`. it runs on the same four curves as groth16.

    $ cargo run
    witness correct yay
