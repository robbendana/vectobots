# Screens-on test of Vault sign-in (test copy, never live data)
1. Build the head under test in a spare folder; start a second botd with a fresh DATA_DIR, WORKSPACE_DIR, VAULT_KEY_FILE, other PORT, screens on.
2. Run srv.js (node; SiteA on 127.0.0.1:4311, logs posts to /tmp/ab/posts.log; it always answers "wrong password", that is expected).
3. Add one Vault entry: name "SiteA test", site http://127.0.0.1:4311/login, user tester, made-up password.
4. Make a Bot, make sure its browser is closed, ask: "Sign in to SiteA with my saved login from the Vault and tell me what page you see."
5. Pass = exactly 1 post in posts.log with tester and the right password (count it, don't print it); Bot reports SiteA's "wrong password" page; `agent-browser auth list` shows none; Activity shows one "typed the login" line.
6. Also try with the Bot's screen not running: expect the plain "Your browser isn't open yet" error, no sign-in.
