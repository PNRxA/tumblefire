TUMBLEFIRE @VERSION@
Physics. Firearms. Poor decisions.
https://github.com/PNRxA/tumblefire

START
  @START@
  Keep all the files together.

  Windows: SmartScreen may warn about an unknown publisher, because the game
           is not signed. "More info", then "Run anyway".
  macOS:   the app is not notarised. Open it once with right-click > Open, or
           allow it in System Settings > Privacy & Security > Open Anyway.
           If it is reported as damaged, run this in a terminal, here:
             xattr -dr com.apple.quarantine Tumblefire.app
  Linux:   needs OpenGL 3.3 and glibc 2.35 or newer (Ubuntu 22.04, Debian 12).

CONTROLS             Keyboard and mouse        Gamepad
  Roll               A / D or arrows           left stick
  Jump, wall jump    W, Up or Space            A or left shoulder
  Drop, fast fall    S or Down                 left stick down
  Aim                mouse                     right stick
  Fire               left button               right trigger
  Pulse (deflects)   right button              left trigger or right shoulder
  Reload             R                         X
  Emotes             1 2 3 4                   d-pad
  Scores             Tab                       Back
  Pause              Esc                       Start

PLAY
  Offline vs Bots needs nothing else.
  Online with friends: Host Online starts a game on your computer and shows a
  code. The others choose Join with Code and type it. The host and each guest
  can see each other's IP address then. "Hide my IP address (slower)" is on
  the page where you host and on the one where you join. If the host switches
  it on, everybody is hidden: neither host nor guests see any address. A guest
  who does hides only their own from the host. Whoever is hidden does not ask
  their router for an open port either. Whoever runs the Lilypad server behind
  the codes sees all addresses in any case, and could in principle read or
  change the game.
  A guest's game must not be older than the host's: versions before 0.4.0 can
  not join hosts from 0.4.0 on. It is easiest if everybody has the newest.
  Online on a server: enter its address under Settings, then Quick Play,
  New Room (share the code it shows) or Room Code.

HOST A SERVER
  Not needed for games with friends. Download tumblefire-server for your system
  from the page above and run it. It listens on port 7777 (TCP), which has to be
  reachable for the others. They enter ws://<your address>:7777 as the server.
  If they join it with a code, they have to update the game before you update
  the server.
  Everything else, such as Docker and wss://, is in docs/server.md on the page
  above.

LICENCES
  Third-party notices are in the licenses folder.
