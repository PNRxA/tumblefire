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
| `--points-to-win` | `TUMBLEFIRE_POINTS_TO_WIN` | 5 | round wins that win a match (1-15) |
| `--max-rooms` | `TUMBLEFIRE_MAX_ROOMS` | 200 | |
| `--max-connections` | `TUMBLEFIRE_MAX_CONNECTIONS` | 2000 | |
| `--max-connections-per-address` | `TUMBLEFIRE_MAX_CONNECTIONS_PER_ADDRESS` | 64 | see [below](#limits) |
| `--trust-proxy` | `TUMBLEFIRE_TRUST_PROXY` | off | take addresses from `X-Forwarded-For`, see [below](#limits) |
| | `RUST_LOG` | `tumblefire_server=info` | log filter |

A room outlives its last player by up to 90 seconds, paused, so that people who lost their
connection find it again. When there are `--max-rooms`, the ones without people make way for new
ones.

The flags are only what rooms start with: whoever has been in a room longest is its host and can
change its settings (mode, teams, bots, maps, whether it is public, ...).

## Limits

To keep one person from using up everything, each address can have 64 connections, open about 6
rooms per minute, and try about 12 wrong room codes per minute. People who are voted out of a room
cannot come back to it from their address for ten minutes.

Addresses of the same machine and of private networks are exempt, since they may stand for many
people. That includes a proxy in front of the server, so tell the server to believe what the proxy
says about where people come from: `--trust-proxy`. Do that only if everybody has to go through the
proxy, and if it sets `X-Forwarded-For` (Caddy does; the nginx example below, too).

SIGINT and SIGTERM shut it down cleanly: players are told, then the process exits with 0. There is
no persistent state.

## TLS

The server speaks plain `ws://` only. For `wss://`, bind it to 127.0.0.1 and put a proxy in front
that terminates TLS and forwards websocket upgrades. With [Caddy](https://caddyserver.com), which
also takes care of the certificate, this is the whole configuration
(add `--trust-proxy` to the server's flags, see [limits](#limits)):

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
	proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
	proxy_read_timeout 1h;
}
```

Players then enter `wss://play.example.com`, without a port.

Headless test players: see [development.md](development.md#checks).
