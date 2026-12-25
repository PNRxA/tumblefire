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
be of the same version. By address, others work as well if they speak the same protocol, as 0.2.0 to
0.4.0 do; a server turns away the rest. With a code, the game must not be older than that:
[see below](#versions).

The same image is on two registries, with a tag per version (`0.2.0`) and `latest` for the newest
that is not a prerelease:

```sh
docker pull ghcr.io/pnrxa/tumblefire-server
docker pull DOCKERHUB_NAMESPACE/tumblefire-server   # replace with the project's Docker Hub account
```

It is for x86_64 (`linux/amd64`) only. On other machines, build it there. It logs to stdout, runs as
any user (`--user`), and writes nothing, so it needs no volume and works with `--read-only`. (There
is one exception, for [joining with a code](#joining-with-a-code).)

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
| `--lilypad-server` | `LILYPAD_SERVER` | off | see [joining with a code](#joining-with-a-code) |
| `--lilypad-identity` | `LILYPAD_IDENTITY` | none | file that keeps the code the same |
| | `RUST_LOG` | `tumblefire_server=info` | log filter |

A room outlives its last player by up to 90 seconds, paused, so that people who lost their
connection find it again. When there are `--max-rooms`, the ones without people make way for new
ones.

The flags are only what rooms start with: whoever has been in a room longest is its host and can
change its settings (mode, teams, bots, maps, whether it is public, ...).

## Joining with a code

Instead of forwarding a port, the server can go online by way of a
[lilypad server](https://github.com/PNRxA/lilypad). Somebody has to run one, and gives you its
address, which looks like `lily.example.net:5459/KEY`:

```sh
./tumblefire-server --lilypad-server lily.example.net:5459/KEY --lilypad-identity lilypad.key
# or
docker run -d --restart unless-stopped -p 7777:7777 -e LILYPAD_SERVER=lily.example.net:5459/KEY \
  -e LILYPAD_IDENTITY=/data/lilypad.key -v tumblefire:/data ghcr.io/pnrxa/tumblefire-server
```

The log then says `people can join with the code 7K3M-QX9D`. Whoever enters that in the game gets to
the same rooms as those who connect to the port, which goes on working as before. If the lilypad
server cannot be reached, the log says so and the server keeps trying; meanwhile, and also if the
address is wrong, only the code does not work.

The lilypad server had better be 0.2.0 or newer. Older ones work as well, but do not tell players that
their game is too old, and set no limit to how often somebody can enter a right code (see below). If
people also host games of their own with it, it has to be 0.1.5 at least: whoever hides their IP
address while hosting gets no code from an older one.

`--lilypad-identity` names a file with a secret key. It is made if there is none, and as long as the
server has it, its code stays the same. Keep a copy, and show it to nobody: whoever has it can pose as
your server. Without the option the code is another one after every start.

If the lilypad server gets another key, its address changes. One that has both keys,
`lily.example.net:5459/KEY,NEWKEY`, works before and after. The code may be another one then, unless
your server has been online with that lilypad server since that was updated to 0.2.0. The log says
which it is.

**Every server needs a file of its own.** Two that run with the same file show the same code, and
guests reach only one of them. This also happens with two containers that share a volume: give each a
volume, or another name for the file.

### Versions

Players whose game is older than 0.4.0 cannot join a server from 0.4.0 on **with a code**. They are
told to update. By address they can, and newer games can join older servers either way, down to 0.2.0.
So update in this order:

1. the lilypad server,
2. the players' games,
3. then this server.

### What to know about it

- The code is for everybody you give it to, and cannot be changed without a new file.
- People who come with it count as one address per computer for all [limits](#limits), never as
  local. `X-Forwarded-For` is not believed from them, whatever `--trust-proxy` says.
- If one of them is removed from a room, nobody new can join *that room* with the code for ten
  minutes: entering the code again is all it takes to look like somebody else. Those who are in the
  room can come back to it as usual. But the code also lets in somebody who came by the port and was
  removed; see [what a removal does](#removing-people).
- For the same reason, the limits on rooms, wrong room codes and maps start anew for somebody who
  enters the code again. So that nobody finds private rooms by trying, there is one more on wrong room
  codes, for all who come with the code together: 60, and then 12 per minute. When it is used up,
  everybody still has a single wrong one every ten minutes. So nobody can keep out those who know
  their room's code. The price is that entering the server's code again still gives another try.
  The lilypad server limits that, from 0.2.0 on: 30 times, and then once every two seconds per address.
- They connect directly to your server where possible, so they and the server learn each other's IP
  addresses, including those in the local network. Whoever switches on *Hide my IP address (slower)*
  when joining keeps theirs from the server, and may still see the server's. That is the only way
  here: the server has no option to hide everybody, as a host in the game has. The lilypad server sees
  everybody's address in any case, and carries what cannot go directly. That is encrypted, but whoever
  runs the lilypad server could in principle still read or change the game, as it is what brings both
  sides together.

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
  above, such as `TUMBLEFIRE_BOT_FILL`. Leave out the others, as an empty value is not a default
  (except for the two of Lilypad).

It has no web page, and needs a path only for [joining with a code](#joining-with-a-code): container
path `/data`, host path `/mnt/user/appdata/tumblefire-server`, together with `LILYPAD_SERVER`,
`LILYPAD_IDENTITY` = `/data/lilypad.key`, and `--user 99:100` under **Extra Parameters** so that it
may write there. In the template, all that is there but the address. The code is in the log of the
container. A second container needs another path on the host.

**To play**, everybody opens **Settings** in the game and types `ws://SERVER-IP:7777` into
**Server**, with Unraid's address and the host port. `SERVER-IP` alone means the same for port 7777.

**Over the internet**, either

- set the address of a lilypad server, and give people the code from the log. No port has to be
  forwarded; or
- forward the TCP port in the router to Unraid. Players enter `ws://<your public address>:7777`; or
- use a reverse proxy with a certificate, such as SWAG or Nginx Proxy Manager. Point it at
  `http://SERVER-IP:7777` with websockets allowed (see [TLS](#tls)), set `TUMBLEFIRE_TRUST_PROXY` to
  `true` (see [limits](#limits)), and do not forward port 7777 itself. Players enter
  `wss://play.example.com`.

**Updates**: *Check for Updates* on the Docker page follows the `latest` tag, so it offers each new
release, but no prereleases. Updating ends running matches. Players should update first, and have to
if they join [with a code](#versions); to stay on one version, put its tag into the repository, such as
`:0.2.0`.

## Limits

To keep one person from using up everything, each address can

- have 64 connections (`--max-connections-per-address`). Every player is one, so that is 16 machines
  with four players each. As many again may be in the middle of connecting; beyond that, the one
  that has said nothing for longest makes way for the next.
- open about 6 rooms per minute, after the first 12.
- try about 12 wrong room codes per minute. (For those who come with a code, there is
  [one more limit](#what-to-know-about-it).)
- bring about 12 new custom maps per minute, after the first 48. Each has to be tried out, which
  happens for one map per address at a time, and for two on the whole server.

When there are `--max-connections`, those that are still in the middle of connecting make way as
well, first those from the address that has most of them. So only finished connections can fill the
server, whether or not there is a proxy.

Addresses of the same machine and of private networks are exempt, since they may stand for many
people. That includes a proxy in front of the server, so tell the server to believe what the proxy
says about where people come from: `--trust-proxy`. Do that only if everybody has to go through the
proxy, and if it sets `X-Forwarded-For` (Caddy does; the nginx example below, too).

SIGINT and SIGTERM shut it down cleanly: players are told, then the process exits with 0. There is
no persistent state, except for the file of `--lilypad-identity`.

## Removing people

Whoever is removed from a room, by its host or by a vote, loses their place in it and cannot come
back for ten minutes, even if they had left before that was decided. As they could claim to be
somebody new, nobody new can join that room from the same address meanwhile, or with the code if
that is how they had come. The others are not affected: who is in the room stays, and who loses the
connection can return to their place as usual, for 90 seconds.

That stops most people, but it is not a lock. There are no accounts, so the server knows people only
by their address and by the place they had. Somebody who takes the trouble can be back at once as
somebody new:

- through another network, such as a phone's;
- with the code, on a server that has [one](#joining-with-a-code), if they came by the port before;
  or by the port, if they came with the code. The server cannot tell that it is them, and keeping out
  everybody who comes the other way would hit all those who have done nothing;
- from an address of the same machine or a private network, as those are never kept out.

They can also play in other rooms of the server. If somebody keeps coming back, open a private room
and give its code only to those who should be there.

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
