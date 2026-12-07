# Slack

Talk to your Bots from Slack, on your phone too, and answer approvals there.

## What you get

- DM the Slack app. Start with a Bot's name to pick it ("Do-it-all: find three venues"). Otherwise it goes to the Bot that last wrote to you in Slack, or Anchor, the primary Bot. Send `bots` for the list.
- While you talk to a Bot from Slack, or while it runs a routine, its replies come to Slack. Write to it in the web app and its replies stay there again.
- Every approval comes to Slack with **Approve** / **Deny** buttons. Hand-offs come with **Done**. Once answered, the Slack message updates.
- Login forms come only as a link to the app. Passwords are never typed into Slack.
- Only you are listened to (`SLACK_OWNER`). Messages and button presses from anyone else are ignored.
- No public address is needed. The server opens an outgoing connection to Slack (Socket Mode).

## Setup

1. Create the app at https://api.slack.com/apps: "Create New App" > "From a manifest" > your workspace > paste `deploy/slack-app-manifest.yaml`. Install it to the workspace.
2. Copy two tokens. Neither goes in a file or chat:
   - **Bot token** (`xoxb-...`): OAuth & Permissions.
   - **App token** (`xapp-...`): Basic Information > App-Level Tokens > Generate, with the `connections:write` scope.
3. Find your Slack user id: your profile > ⋮ > Copy member ID.
4. On the server, store the tokens encrypted (each prompt waits for you to paste; nothing is shown):
   ```sh
   read -rs T && printf '%s' "$T" | sudo systemd-creds encrypt --name=slack_bot_token - /etc/credstore.encrypted/superbot-slack-bot.cred; unset T
   read -rs T && printf '%s' "$T" | sudo systemd-creds encrypt --name=slack_app_token - /etc/credstore.encrypted/superbot-slack-app.cred; unset T
   ```
5. `sudo systemctl edit --full botd`: uncomment the two Slack credential lines. In the drop-in (`sudo systemctl edit botd`) add `Environment=SLACK_OWNER=<your member id>` and `Environment=APP_URL=https://<machine>.<tailnet>.ts.net`.
6. `sudo systemctl restart botd`. The log says `Slack: on.` and then `Slack: connected.`

Bots never get the Slack tokens, and the approval rules block them from looking for them.
