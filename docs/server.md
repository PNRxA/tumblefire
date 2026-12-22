# Running a server

Players connect to it with a websocket on one TCP port. Take a build from the
[releases page](https://github.com/PNRxA/tumblefire/releases), or use the container image, or
build it yourself:

```sh
./tumblefire-server --port 7777
# or
docker run -d --restart unless-stopped -p 7777:7777 ghcr.io/pnrxa/tumblefire-server
# or, from the source
cargo run --release -p tumblefire-server -- --port 7777
docker build -t tumblefire-server . && docker run --rm -p 7777:7777 tumblefire-server
```

Then open the port in the firewall (and forward it, behind a home router), and tell everybody to
enter `ws://<your address>:7777` as the server in the game's settings. Clients and server should
be of the same version; a server turns away clients with a different protocol.

The image is for x86_64. On other machines, build it there.

| Flag | Environment | Default | |
|---|---|---|---|
| `--port` | `TUMBLEFIRE_PORT` | 7777 | |
| `--host`, `--bind` | `TUMBLEFIRE_HOST` | 0.0.0.0 | address to listen on |
| `--bot-fill` | `TUMBLEFIRE_BOT_FILL` | 3 | bots top new rooms up to this many players (0-7) |
| `--points-to-win` | `TUMBLEFIRE_POINTS_TO_WIN` | 5 | round wins that win a match (1-50) |
| `--max-rooms` | `TUMBLEFIRE_MAX_ROOMS` | 200 | |
| `--max-connections` | `TUMBLEFIRE_MAX_CONNECTIONS` | 2000 | |
| | `RUST_LOG` | `tumblefire_server=info` | log filter |

A room outlives its last player by up to 90 seconds, paused, so that people who lost their
connection find it again. Until then it counts towards `--max-rooms`.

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

Players then enter `wss://play.example.com`, without a port.

Headless test players: see [development.md](development.md#checks).
