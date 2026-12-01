import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";

const source = readFileSync(new URL("../src/lib/task-status.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020 } });
const { taskStatus } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);

const state = {
  progress: { current: 2, completed: 0 },
  outputs: [], running: true, stopped: false, conversionError: "", paused: false,
};

test("validating a later input never marks unconverted files completed", () => {
  assert.equal(taskStatus(0, "mp4", state), "Queued");
  assert.equal(taskStatus(1, "mp4", state), "Converting");
  const failed = { ...state, running: false, conversionError: "Missing second input" };
  assert.equal(taskStatus(0, "mp4", failed), "Queued");
  assert.equal(taskStatus(1, "mp4", failed), "Failed");
});

test("completed files stay completed during pause, stop, and failure", () => {
  for (const patch of [{ paused: true }, { running: false, stopped: true }, { running: false, conversionError: "Invalid media" }]) {
    const next = { ...state, ...patch, progress: { current: 2, completed: 1 } };
    assert.equal(taskStatus(0, "mp4", next), "Completed");
    assert.equal(taskStatus(1, "mp4", next), patch.paused ? "Paused" : patch.stopped ? "Stopped" : "Failed");
    assert.equal(taskStatus(2, "mp4", next), "Queued");
  }
});

test("final output paths are authoritative when the last progress event is delayed", () => {
  const finished = { ...state, running: false, outputs: ["one.mp4", "two.mp4"] };
  assert.equal(taskStatus(0, "mp4", finished), "Completed");
  assert.equal(taskStatus(1, "mp4", finished), "Completed");
  assert.equal(taskStatus(2, "mp4", finished), "Queued");
});

test("unstarted tasks and files without a format have accurate states", () => {
  assert.equal(taskStatus(0, "mp4", { ...state, progress: null }), "Queued");
  assert.equal(taskStatus(0, "", { ...state, progress: null }), "Choose format");
  assert.equal(taskStatus(1, "mp4", { ...state, running: false }), "Queued");
});

test("parallel tasks use their own status, regardless of completion order", () => {
  const parallel = { ...state, progress: { current: 3, completed: 1, tasks: [{ status: "running" }, { status: "completed" }, { status: "running" }, { status: "failed" }, { status: "queued" }] }, outputs: ["second.mp4"] };
  assert.equal(taskStatus(0, "mp4", parallel), "Converting");
  assert.equal(taskStatus(1, "mp4", parallel), "Completed");
  assert.equal(taskStatus(2, "mp4", parallel), "Converting");
  assert.equal(taskStatus(3, "mp4", parallel), "Failed");
  assert.equal(taskStatus(4, "mp4", parallel), "Queued");
  assert.equal(taskStatus(0, "mp4", { ...parallel, paused: true }), "Paused");
});
