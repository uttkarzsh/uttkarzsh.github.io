# plonk

código: github.com/uttkarzsh/plonk

plonk en unas 850 líneas de rust, de bajo nivel a propósito para que se pueda leer junto a la sección 8.3 del paper, eprint.iacr.org/2019/953. la secuela de groth16.md, con mucha más aritmética.

## el probador, en cinco rondas

- ronda 1: compromisos de los polinomios de cables a, b y c
- ronda 2: compromiso de z, el polinomio de permutación de las restricciones de copia
- ronda 3: compromiso del cociente t, partido en tres trozos
- ronda 4: evaluar todo en un reto ζ
- ronda 5: las pruebas de apertura, en ζ y en ζω

los retos salen de fiat-shamir sobre blake2, así que el probador nunca espera a un verificador.

## ejecutarlo

los polinomios selectores y de permutación van en `constants.rs`, el testigo en `witness.rs` y la curva en `types.rs`. funciona con las mismas cuatro curvas que groth16.

    $ cargo run
    witness correct yay
