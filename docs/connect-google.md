# Connect Google (Gmail, Calendar, Drive, Docs, Sheets, Slides)

About 15 minutes, once per Google Cloud project. Every Google account you add later (Work,
Personal...) uses the same app key and signs in with one click.

You need: the VectoBots server's address (e.g., `https://<your-server>.<your-tailnet>.ts.net`)
and the Google account that owns the Cloud project.

## 1. The Google Cloud project (once)

If you already have a project with a Web client (your own Google Cloud project and Web client), check each item and fix what's missing. Otherwise create them.

1. **Developer Preview.** Google's Workspace MCP servers are in preview. Join the
   [Google Workspace Developer Preview Program](https://developers.google.com/workspace/preview)
   with the account that owns the project. Without it, sign-in works but every tool call is refused.
2. **APIs.** Turn on Gmail, Drive, Docs, Sheets, Slides and Calendar:
   [enable the APIs](https://console.cloud.google.com/flows/enableapi?apiid=gmail.googleapis.com,drive.googleapis.com,docs.googleapis.com,sheets.googleapis.com,slides.googleapis.com,calendar-json.googleapis.com,people.googleapis.com)
3. **MCP services.** Turn on their MCP services too:
   [enable the MCP services](https://console.cloud.google.com/flows/enableapi?apiid=gmailmcp.googleapis.com,drivemcp.googleapis.com,docsmcp.googleapis.com,sheetsmcp.googleapis.com,slidesmcp.googleapis.com,calendarmcp.googleapis.com)
4. **Branding** (Google Auth Platform > Branding): app name, your support email, and under
   Authorized domains add `<your-tailnet>.ts.net` (your server's domain). Publishing asks for a home
   page and a privacy policy link: use your server's address for both, or your website's pages.
5. **Audience.** A Workspace account (like yourcompany.com) that only signs in its own people:
   **Internal** (no review, no expiry). To also sign in @gmail.com accounts: **External**, then
   **Publish app**. Google calls it unverified; that's fine for your own use. Never leave it in
   "Testing": sign-ins there stop working after 7 days.
6. **Data Access** > Add or remove scopes > Manually add, then Update and Save:
   ```
   https://www.googleapis.com/auth/gmail.readonly
   https://www.googleapis.com/auth/gmail.compose
   https://www.googleapis.com/auth/gmail.modify
   https://www.googleapis.com/auth/calendar.calendarlist.readonly
   https://www.googleapis.com/auth/calendar.events.freebusy
   https://www.googleapis.com/auth/calendar.events.readonly
   https://www.googleapis.com/auth/drive.readonly
   https://www.googleapis.com/auth/drive.file
   https://www.googleapis.com/auth/documents.readonly
   https://www.googleapis.com/auth/documents
   https://www.googleapis.com/auth/spreadsheets.readonly
   https://www.googleapis.com/auth/spreadsheets
   https://www.googleapis.com/auth/presentations.readonly
   https://www.googleapis.com/auth/presentations
   ```
7. **Client** (Google Auth Platform > Clients): a **Web application** client with
   - Authorized redirect URI: `https://<your-server>.<your-tailnet>.ts.net/oauth/callback` (your address + `/oauth/callback`)
   - **Use this client for an AI-powered agent** ticked. Google refuses agent calls without it.
     If an existing client can't take it, create a new client.
8. **Secret.** On the client, press **Add secret**. Copy the client ID and the new secret.

## 2. In VectoBots (2 minutes)

1. Open **Apps** (the plug button at the foot of the left column; on a phone, the menu under your picture).
2. Press **Google** (under More apps). In "One-time setup", paste the Client ID and the Client
   secret, press **Save**. The secret is stored encrypted on your server; it is never shown again.
3. Type which account it is (Work, Personal), keep Gmail, Calendar and Drive ticked (add Docs,
   Sheets, Slides if you want them) and press **Connect**.
4. Google opens. Pick the account. On "Google hasn't verified this app": Advanced > Go to the app.
   Tick every box Google offers (an unticked service stays "Not signed in"), then Continue.
5. You're back in VectoBots: the tile reads **Google · Work** with its services lit.
   Tap it to choose how far each Bot may go: Off, Read, Draft or Change.

Another account: Google under More apps again, a new label, Connect. Same app key.

## If something fails

| What you see | Fix |
| --- | --- |
| "redirect_uri_mismatch" | The client's redirect URI must be exactly your address + `/oauth/callback`. |
| "access_denied" or "org_internal" | The app is Internal but you signed in with an outside account: make it External and publish. |
| Signed in, but a Bot's calls fail with 403 | Developer Preview, the MCP services (step 3) or the AI-powered agent box (step 7). |
| Asked to sign in again after 7 days | The app is still in Testing: Audience > Publish app, then Sign in again. |

## A task to give your Bot (the console part)

Sign in to Google Cloud on the Bot's computer yourself first (Take control, sign in, hand it back).
Then send your Bot this, on Opus:

> Check and finish the Google Cloud setup for VectoBots's Google sign-in, in project
> `<your-gcp-project-id>` (Google Auth Platform and APIs & Services). Do every step; change only what is
> missing; report each step as "already right" or "fixed".
> 1. APIs enabled: gmail, drive, docs, sheets, slides, calendar-json, people (all `.googleapis.com`).
> 2. MCP services enabled: gmailmcp, drivemcp, docsmcp, sheetsmcp, slidesmcp, calendarmcp (`.googleapis.com`).
> 3. Branding: authorized domain `<your-tailnet>.ts.net`; home page and privacy policy links set
>    (use `https://<your-server>.<your-tailnet>.ts.net` if there is nothing else).
> 4. Audience: External and "In production" (published). If it says Testing, press Publish app.
> 5. Data Access: these 14 scopes are listed (add the missing ones, Update, Save): gmail.readonly,
>    gmail.compose, gmail.modify, calendar.calendarlist.readonly, calendar.events.freebusy, calendar.events.readonly,
>    drive.readonly, drive.file, documents.readonly, documents, spreadsheets.readonly, spreadsheets,
>    presentations.readonly, presentations (each `https://www.googleapis.com/auth/...`).
> 6. Clients > the Web client: redirect URI `https://<your-server>.<your-tailnet>.ts.net/oauth/callback`
>    present, and "Use this client for an AI-powered agent" ticked (Save). If the box can't be
>    ticked, create a new Web client with both and tell me its client ID.
> 7. Do NOT create, copy, read out or type any client secret. Stop there and tell me it's ready.
> If a page asks for something not listed here, describe it to me and wait.

Then do step 8 (Add secret) and part 2 yourself: the secret goes from Google straight into
VectoBots, never through a chat.
