# groth16

code: github.com/uttkarzsh/groth16

the groth16 zk-snark, end to end, in about 500 lines of rust. no dsl and no circuit compiler: you write the r1cs matrices by hand and follow them all the way down to a pairing check.

    r1cs -> qap -> trusted setup -> proof -> verify

## the proof

three curve points, whatever the size of the circuit:

    A = α + Σ a·u(τ) + rδ
    B = β + Σ a·v(τ) + sδ
    C = (Σ a·Ψ + h(τ)t(τ))/δ + sA + rB - rsδ

and one equation to check them:

    e(A, B) = e(α, β) · e(χ, γ) · e(C, δ)

## what the greek is for

- `α β` stop forged proofs
- `γ δ` keep the public inputs honest
- `r s` are fresh for every proof, which is what makes it zero knowledge

## running it

works on bn254, bls12-381, bls12-377 and bw6-761. arkworks does the field and curve arithmetic.

    $ cargo run
    witness correct yay

a bad witness gets you `wrong witness lol`
