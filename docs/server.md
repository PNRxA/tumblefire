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

The same image is on two registries, with a tag per version (`0.2.0`) and `latest` for the newest
that is not a prerelease:

```sh
docker pull ghcr.io/pnrxa/tumblefire-server
docker pull DOCKERHUB_NAMESPACE/tumblefire-server   # replace with the project's Docker Hub account
```

It is for x86_64 (`linux/amd64`) only. On other machines, build it there. It logs to stdout, runs as
any user (`--user`), and writes nothing, so it needs no volume and works with `--read-only`.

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

## Running on Unraid

There is a [template](../unraid/tumblefire-server.xml). In Unraid's terminal, with the project's
Docker Hub account in place of `someuser`:

```sh
cd /boot/config/plugins/dockerMan/templates-user
wget -O my-tumblefire-server.xml https://raw.githubusercontent.com/PNRxA/tumblefire/main/unraid/tumblefire-server.xml
sed -i s/DOCKERHUB_NAMESPACE/someuser/ my-tumblefire-server.xml
```

Then **Docker > Add Container**, select `tumblefire-server` under **Template**, and **Apply**.

Without the template, fill in the same page by hand:

- **Repository**: `someuser/tumblefire-server`, or `ghcr.io/pnrxa/tumblefire-server`
- **Network Type**: `Bridge`
- **Add another Path, Port, Variable... > Port**: container port `7777`, host port `7777` or any
  other that is free, TCP
- the same with **Variable**, for whatever you want to change: a name from the *Environment* column
  above, such as `TUMBLEFIRE_BOT_FILL`. Leave out the others, as an empty value is not a default.

It needs no paths and has no web page.

**To play**, everybody opens **Settings** in the game and types `ws://SERVER-IP:7777` into
**Server**, with Unraid's address and the host port. `SERVER-IP` alone means the same for port 7777.

**Over the internet**, either

- forward the TCP port in the router to Unraid. Players enter `ws://<your public address>:7777`; or
- use a reverse proxy with a certificate, such as SWAG or Nginx Proxy Manager. Point it at
  `http://SERVER-IP:7777` with websockets allowed (see [TLS](#tls)), set `TUMBLEFIRE_TRUST_PROXY` to
  `true` (see [limits](#limits)), and do not forward port 7777 itself. Players enter
  `wss://play.example.com`.

**Updates**: *Check for Updates* on the Docker page follows the `latest` tag, so it offers each new
release, but no prereleases. Updating ends running matches. Players need the matching version of the
game; to stay on one, put its tag into the repository, such as `:0.2.0`.

## Limits

To keep one person from using up everything, each address can

- have 64 connections (`--max-connections-per-address`). Every player is one, so that is 16 machines
  with four players each. As many again may be in the middle of connecting; beyond that, the one
  that has said nothing for longest makes way for the next.
- open about 6 rooms per minute, after the first 12.
- try about 12 wrong room codes per minute.
- bring about 12 new custom maps per minute, after the first 48. Each has to be tried out, which
  happens for one map per address at a time, and for two on the whole server.

When there are `--max-connections`, those that are still in the middle of connecting make way as
well, first those from the address that has most of them. So only finished connections can fill the
server, whether or not there is a proxy.

Whoever is removed from a room, by its host or by a vote, cannot come back for ten minutes. As they
could claim to be somebody new, nobody new can join that room from the same address meanwhile. The
others who live there are not affected: who is in the room stays, and who loses the connection can
return to their place as usual, for 90 seconds.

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
