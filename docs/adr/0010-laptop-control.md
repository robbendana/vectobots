# 0010: Laptop control through a helper that dials out

Bots run on the server, so seeing and using the user's laptop needs a small helper there.

- **Decision:** our own Rust helper (`laptop-helper/`), not an existing computer-use tool. It dials out to the server and asks for work, so the laptop opens no port. It looks like one `botctl laptop` command set, so every harness and sign-in works.
- **Why not an existing tool:** none has per-Bot switches, approval cards, a Stop that revokes approvals, protected windows or a log that fits this app.
- **Gate:** the server (`POST /api/laptop/do`), not a harness hook, so it holds for every Bot.
- **Safety:** off by default per Bot; a card for the first action of a session; a banner while in control; Stop (banner, Ctrl+Alt+End, Settings); protected windows; every action in Activity.
- **Known limit:** screen text can try to steer a Bot. The protected list, the card and Stop are the defence. Not a wall between Bots (one shared token).
