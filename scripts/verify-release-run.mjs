import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const repo = "smartscity/polarbear-vocab";
const uiName = "UI Visual Gate";

function runDetails(id) {
  assert.match(id, /^\d+$/);
  const fields = "workflowName,workflowDatabaseId,headSha,headBranch,displayTitle,event,conclusion,jobs";
  return JSON.parse(execFileSync("gh", ["run", "view", id, "--repo", repo, "--json", fields]));
}

export function verifyRuns(tag, sha, build, recovery) {
  assert.equal(build.workflowName, "Release Gates");
  assert.equal(build.headSha, sha);
  assert.equal(build.headBranch, tag);
  assert.equal(build.event, "push");
  const jobs = new Map(build.jobs.map(job => [job.name, job.conclusion]));
  assert.equal(jobs.size, 3);
  assert.equal(jobs.get("Release Gate"), "success");
  assert.equal(jobs.get("macOS Universal"), "success");
  if (jobs.get(uiName) === "success") {
    assert.equal(build.conclusion, "success");
    return;
  }
  // A failed test must be fixed. Only an unstarted, cancelled job can be replaced.
  assert.equal(jobs.get(uiName), "cancelled");
  assert.equal(build.jobs.find(job => job.name === uiName).steps?.length ?? 0, 0);
  assert.ok(recovery, "Provide UI_RECOVERY_RUN for a cancelled runner allocation");
  assert.equal(recovery.workflowDatabaseId, build.workflowDatabaseId);
  assert.equal(recovery.event, "workflow_dispatch");
  assert.equal(recovery.headBranch, "main");
  assert.equal(recovery.displayTitle, `UI verification for ${sha}`);
  assert.equal(recovery.conclusion, "success");
  const ui = recovery.jobs.find(job => job.name === uiName);
  assert.equal(ui?.conclusion, "success");
  for (const name of ["Verify the exact release commit", "Screenshot and accessibility gates"]) {
    assert.equal(ui.steps.find(step => step.name === name)?.conclusion, "success");
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , tag, dir] = process.argv;
  assert.match(tag, /^v\d+\.\d+\.\d+$/);
  const sha = readFileSync(join(dir, "commit.txt"), "utf8").trim();
  assert.match(sha, /^[a-f0-9]{40}$/);
  assert.equal(execFileSync("git", ["rev-parse", `${tag}^{commit}`], { encoding: "utf8" }).trim(), sha);
  const build = runDetails(readFileSync(join(dir, "run.txt"), "utf8").trim());
  const recovery = process.env.UI_RECOVERY_RUN;
  verifyRuns(tag, sha, build, recovery && runDetails(recovery));
  console.log(`Verified release gates for ${tag} at ${sha}.`);
}
