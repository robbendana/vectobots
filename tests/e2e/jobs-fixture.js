// A project with jobs for the checks on the project page, the job page and Today. Plain Node, uses the shared helpers.
// A Bot can change a job only while it runs a message from the owner or from its project, so each Bot is given its commands as an
// owner message with !sh lines (the fake Claude runs them with $BOTCTL), and we wait for its reply.
module.exports = (H) => {
  const q = (x) => JSON.stringify(x);

  // Runs the commands as that Bot, in one owner message, and waits for its reply (not an echo of an earlier note).
  async function asBot(bot, projectName, ...cmds) {
    const text = cmds.map((c) => { const [word, ...rest] = c.split(" "); return `!sh "$BOTCTL" room ${word} ${q(projectName)} ${rest.join(" ")}`; }).join("\n");
    const sent = await H.sendViaApi(bot.id, text);
    const last = sent.id ?? 0;
    const reply = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > last && m.role === "bot" && !/^Echo: /.test(m.text)), { timeout: 30000, what: `a reply from ${bot.name}` });
    // A command the server refused says "Error: <its words>": a refused setup must stop the check there, never pass without what it needed.
    const refused = /^Error\b.*$/m.exec(reply.text);
    if (refused) throw new Error(`${bot.name}'s command was refused by the server (${cmds.map((c) => c.split(" ").slice(0, 2).join(" ")).join("; ")}): ${refused[0].slice(0, 300)}`);
    return reply.text;
  }

  // A project with the two starter Bots. Returns what the checks need; close() ends the project.
  async function newProject(label, { budgetUsd = 3 } = {}) {
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    const name = `${label} ${Date.now() % 100000}`;
    const made = await H.api("POST", "/api/rooms", { name, goal: `Check ${label.toLowerCase()} end to end`, members: [anchor.id, doit.id], lead: anchor.id, budgetUsd });
    if (!made.ok) throw new Error(`Creating the project failed: ${made.status} ${JSON.stringify(made.body)}`);
    const id = made.body.id;
    await H.waitFor(async () => (await H.messages(anchor.id)).some((m) => m.role === "room" && m.text.includes(name)), { what: "the kickoff note to reach the lead" });
    await H.sleep(1200); // let the kickoff run finish: a Bot changes a job only while it runs a message
    const jobs = async () => (await H.api("GET", `/api/jobs?project=${id}`)).body.jobs;
    return { id, name, anchor, doit, jobs, close: () => H.api("PATCH", `/api/rooms/${id}`, { status: "done" }) };
  }

  // One working job owned by Do-it-all with a note and a file result, made the way the Bots make them.
  async function workingJob(p, title = "Write the invite") {
    await asBot(p.anchor, p.name, `piece add ${q(title)} --owner Do-it-all`);
    await asBot(p.doit, p.name, "piece set 1 --state working", `note --to Anchor --type proposal --piece 1 --text ${q("Send it Thursday.")} --file docs/invite.md`);
    const job = (await p.jobs()).find((j) => j.title === title);
    if (!job || job.status !== "working") throw new Error(`The job should be working: ${JSON.stringify(job)}`);
    return job;
  }

  // Answers every card the starter Bots still hold (a check can end with a card open), so the next checks start clean.
  async function clearCards() {
    for (const name of ["Anchor", "Do-it-all", "Scout", "Muse"]) {
      const b = await H.botByName(name);
      if (!b) continue;
      for (const m of (await H.messages(b.id)).filter((x) => x.question && Array.isArray(x.question.options) && x.question.picked == null && !x.question.expired)) {
        await H.api("POST", `/api/bots/${b.id}/messages`, { text: m.question.options[0], answer: { messageId: m.id, option: 0 } });
      }
    }
    await H.sleep(1500);
  }

  return { q, asBot, newProject, workingJob, clearCards };
};
