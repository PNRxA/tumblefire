# Running a server

```sh
cargo run --release -p tumblefire-server -- --port 7777
# or
docker build -t tumblefire-server . && docker run --rm -p 7777:7777 tumblefire-server
```

| Flag | Environment | Default | |
|---|---|---|---|
| `--port` | `TUMBLEFIRE_PORT` | 7777 | |
| `--host`, `--bind` | `TUMBLEFIRE_HOST` | 0.0.0.0 | address to listen on |
| `--bot-fill` | `TUMBLEFIRE_BOT_FILL` | 3 | bots top new rooms up to this many players (0-7) |
| `--points-to-win` | `TUMBLEFIRE_POINTS_TO_WIN` | 5 | round wins that win a match (1-50) |
| `--max-rooms` | `TUMBLEFIRE_MAX_ROOMS` | 200 | |
| `--max-connections` | `TUMBLEFIRE_MAX_CONNECTIONS` | 2000 | |
| | `RUST_LOG` | `tumblefire_server=info` | log filter |

SIGINT and SIGTERM shut it down cleanly: players are told, then the process exits with 0. There is
no persistent state.

## TLS

The server speaks plain `ws://` only. For `wss://`, bind it to 127.0.0.1 and put a proxy in front
that terminates TLS and forwards websocket upgrades. With [Caddy](https://caddyserver.com), which
also takes care of the certificate, this is the whole configuration:

```
play.example.com {
	reverse_proxy 127.0.0.1:7777
}
```

nginx needs the upgrade headers and a patient timeout:

```
location / {
	proxy_pass http://127.0.0.1:7777;
	proxy_http_version 1.1;
	proxy_set_header Upgrade $http_upgrade;
	proxy_set_header Connection "upgrade";
	proxy_read_timeout 1h;
}
```

## Trying it out

```sh
# Two headless players for a minute, optionally in a certain room.
cargo run -p tumblefire-server --example bot -- ws://127.0.0.1:7777 60 2 [CODE]
# Bots against bots at full speed, with statistics: 4 bots, 30 simulated minutes, seed 1.
cargo run --release -p tumblefire-core --example botlab -- 4 30 1
```
