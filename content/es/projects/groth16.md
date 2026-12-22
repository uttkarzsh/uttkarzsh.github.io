# groth16

código: github.com/uttkarzsh/groth16

el zk-snark groth16, de principio a fin, en unas 500 líneas de rust. sin dsl ni compilador de circuitos: escribes las matrices r1cs a mano y las sigues hasta llegar a una comprobación de emparejamiento.

    r1cs -> qap -> trusted setup -> prueba -> verificar

## la prueba

tres puntos de la curva, sea cual sea el tamaño del circuito:

    A = α + Σ a·u(τ) + rδ
    B = β + Σ a·v(τ) + sδ
    C = (Σ a·Ψ + h(τ)t(τ))/δ + sA + rB - rsδ

y una ecuación para comprobarlos:

    e(A, B) = e(α, β) · e(χ, γ) · e(C, δ)

## para qué sirve el griego

- `α β` impiden pruebas falsificadas
- `γ δ` mantienen honestas las entradas públicas
- `r s` son nuevos en cada prueba, y eso la hace de conocimiento cero

## ejecutarlo

funciona con bn254, bls12-381, bls12-377 y bw6-761. arkworks se encarga de la aritmética de cuerpos y curvas.

    $ cargo run
    witness correct yay

con un testigo incorrecto sale `wrong witness lol`
