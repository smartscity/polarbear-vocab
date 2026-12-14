import assert from "node:assert/strict";
import test from "node:test";
import { verifyRuns } from "./verify-release-run.mjs";

const sha = "a".repeat(40);
const tag = "v1.2.3";
const build = {
  workflowName: "Release Gates", workflowDatabaseId: 1, headSha: sha, headBranch: tag,
  event: "push", conclusion: "failure",
  jobs: [
    { name: "Release Gate", conclusion: "success" },
    { name: "macOS Universal", conclusion: "success" },
    { name: "UI Visual Gate", conclusion: "cancelled", steps: [] },
  ],
};
const recovery = {
  workflowDatabaseId: 1, event: "workflow_dispatch", headBranch: "main",
  displayTitle: `UI verification for ${sha}`, conclusion: "success",
  jobs: [{
    name: "UI Visual Gate", conclusion: "success",
    steps: ["Verify the exact release commit", "Screenshot and accessibility gates"]
      .map(name => ({ name, conclusion: "success" })),
  }],
};

test("accepts the original successful tag run", () => {
  const complete = structuredClone(build);
  complete.conclusion = complete.jobs[2].conclusion = "success";
  verifyRuns(tag, sha, complete);
});

test("accepts an independent UI run only for the exact cancelled candidate", () => {
  verifyRuns(tag, sha, build, recovery);
  assert.throws(() => verifyRuns(tag, sha, build));
  assert.throws(() => verifyRuns(tag, sha, build, { ...recovery, displayTitle: "wrong commit" }));
  assert.throws(() => verifyRuns(tag, sha, build, { ...recovery, workflowDatabaseId: 2 }));
  assert.throws(() => verifyRuns(tag, sha, build, { ...recovery, jobs: [] }));
  assert.throws(() => verifyRuns(tag, "b".repeat(40), build, recovery));
});

test("never substitutes a failed or partially executed job", () => {
  for (const index of [0, 1, 2]) {
    const failed = structuredClone(build);
    failed.jobs[index].conclusion = "failure";
    assert.throws(() => verifyRuns(tag, sha, failed, recovery));
  }
  const interrupted = structuredClone(build);
  interrupted.jobs[2].steps.push({ name: "Checkout", conclusion: "success" });
  assert.throws(() => verifyRuns(tag, sha, interrupted, recovery));
});
