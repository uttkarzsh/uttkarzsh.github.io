# koneko

code: github.com/uttkarzsh/koneko

a small, fast gateway for llm traffic. apps call it with the standard openai api. it checks the api key, applies rate limits, routes the request to a model, streams the answer back and records usage.

## what it does

- openai-compatible `/v1/chat/completions`, streaming or not, and `/v1/models`
- requests- and tokens-per-minute limits in redis lua
- model aliases (`smart`, `fast`) with failover before the first token
- a usage pipeline on redis streams, into postgres and elasticsearch
- prometheus metrics: latency, time to first token, tokens, 429s

## decisions

- reserve, then settle. one lua script checks both limits and reserves the worst case atomically, so two requests can't both take the last tokens. the real count refunds the difference afterwards.
- the lua is checked against a plain-python token bucket: the same random traffic goes through both, and they must agree on every request. it caught two float bugs.
- failover only before the first token. after that the client already has text, so errors go inside the stream and nothing is retried.
- at-least-once usage, idempotent writes. `request_id` is the primary key, so a replayed event changes nothing.
- fail open on redis. if it's down, auth falls back to postgres and limits are skipped, rather than the api going down.

## numbers

one python worker on an m2, against a mock model that answers instantly:

    users   req/s   p50       p99
    1       748     1.2 ms    2.9 ms
    10      1,070   8.8 ms    15.8 ms
    200     1,005   189 ms    456 ms

about 1,000 requests a second per worker. past that it's queueing, so add containers.

fastapi, asyncpg with raw sql, redis, elasticsearch, ollama, k6.
