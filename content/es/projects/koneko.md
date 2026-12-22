# koneko

código: github.com/uttkarzsh/koneko

una pasarela pequeña y rápida para tráfico de llm. las apps la llaman con la api estándar de openai. comprueba la clave, aplica límites de uso, envía la petición a un modelo, devuelve la respuesta en streaming y registra el consumo.

## qué hace

- `/v1/chat/completions` compatible con openai, con o sin streaming, y `/v1/models`
- límites de peticiones y tokens por minuto en lua sobre redis
- alias de modelos (`smart`, `fast`) con conmutación antes del primer token
- un flujo de consumo sobre redis streams, hacia postgres y elasticsearch
- métricas de prometheus: latencia, tiempo hasta el primer token, tokens, 429s

## decisiones

- reservar y luego ajustar. un script lua comprueba ambos límites y reserva el peor caso de forma atómica, así que dos peticiones no pueden llevarse los últimos tokens. el recuento real devuelve la diferencia después.
- el lua se comprueba contra un token bucket en python puro: el mismo tráfico aleatorio pasa por los dos y deben coincidir en cada petición. encontró dos bugs de coma flotante.
- conmutación solo antes del primer token. después el cliente ya tiene texto, así que los errores van dentro del stream y nada se reintenta.
- consumo al menos una vez, escrituras idempotentes. `request_id` es la clave primaria, así que un evento repetido no cambia nada.
- si redis cae, sigue funcionando: la autenticación usa postgres y los límites se saltan, en vez de tumbar la api.

## números

un worker de python en un m2, contra un modelo simulado que responde al instante:

    usuarios  pet/s   p50       p99
    1         748     1.2 ms    2.9 ms
    10        1,070   8.8 ms    15.8 ms
    200       1,005   189 ms    456 ms

unas 1,000 peticiones por segundo por worker. a partir de ahí es cola, así que añade contenedores.

fastapi, asyncpg con sql a mano, redis, elasticsearch, ollama, k6.
